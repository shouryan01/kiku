use std::path::Path;
#[cfg(not(target_os = "macos"))]
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[cfg(target_os = "macos")]
use super::settings::show_settings;
use crate::adapters::activation_key::WorkerControl;
#[cfg(not(target_os = "macos"))]
use crate::config::KikuConfig;
use crate::ports::{KikuError, SessionState, StatusNotifier};

pub const TRAY_ICON_SIZE: u32 = 44;

/// Commands triggered from the native tray/menu bar menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    RetryLastDictation,
    OpenConfig,
    Quit,
}

/// Pure, platform-independent tray state model updated from SessionState transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayStateModel {
    pub state: SessionState,
    pub retry_enabled: bool,
}

impl Default for TrayStateModel {
    fn default() -> Self {
        Self {
            state: SessionState::Idle,
            retry_enabled: false,
        }
    }
}

impl TrayStateModel {
    pub fn apply(&mut self, state: SessionState) {
        self.state = state;
        self.retry_enabled = matches!(state, SessionState::RetryAvailable);
    }

    pub fn status_label(&self) -> &'static str {
        match self.state {
            SessionState::Idle => "Status: Idle",
            SessionState::Recording => "Status: Recording...",
            SessionState::Processing => "Status: Processing...",
            SessionState::Error => "Status: Error",
            SessionState::RetryAvailable => "Status: Retry Available",
        }
    }

    pub fn tooltip(&self) -> &'static str {
        match self.state {
            SessionState::Idle => "kiku — Idle",
            SessionState::Recording => "kiku — Recording",
            SessionState::Processing => "kiku — Processing",
            SessionState::Error => "kiku — Error",
            SessionState::RetryAvailable => "kiku — Retry Available",
        }
    }
}

/// StatusNotifier implementation that forwards SessionState updates to the tray UI thread.
pub struct TrayStatusNotifier {
    tx: Sender<SessionState>,
}

impl TrayStatusNotifier {
    pub fn new(tx: Sender<SessionState>) -> Self {
        Self { tx }
    }
}

impl StatusNotifier for TrayStatusNotifier {
    fn notify(&mut self, state: SessionState) {
        let _ = self.tx.send(state);
    }
}

/// Render at 2x the macOS status item's 22-point image size.
pub fn render_state_icon_rgba(state: SessionState) -> Vec<u8> {
    let size = TRAY_ICON_SIZE;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let color = match state {
        SessionState::Idle => [225, 229, 235],
        SessionState::Recording => [255, 59, 48],
        SessionState::Processing => [245, 158, 11],
        SessionState::Error => [220, 38, 38],
        SessionState::RetryAvailable => [56, 189, 248],
    };

    // Signed distance in pixels. Blend the outermost pixel for smooth edges.
    let center = (size as f32 - 1.0) / 2.0;
    for row in 0..size {
        for col in 0..size {
            let x = col as f32 - center;
            let y = row as f32 - center;
            let r = x.hypot(y);
            let ring = (r - 12.0).abs() - 2.0;
            let distance = match state {
                SessionState::Idle => ring,
                SessionState::Recording => r - 12.0,
                SessionState::Processing => {
                    // A three-quarter ring with rounded ends.
                    if x > 0.0 && y < 0.0 {
                        x.hypot(y + 12.0).min((x - 12.0).hypot(y)) - 2.5
                    } else {
                        ring - 0.5
                    }
                }
                SessionState::RetryAvailable => ring.min(r - 4.0),
                SessionState::Error => {
                    let along = ((x.abs() + y.abs()) * 0.5).min(8.0);
                    (x.abs() - along).hypot(y.abs() - along) - 2.5
                }
            };
            rgba.extend_from_slice(&color);
            rgba.push(((0.5 - distance).clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    rgba
}

fn build_tray_icon(state: SessionState) -> Result<Icon, KikuError> {
    let rgba = render_state_icon_rgba(state);
    Icon::from_rgba(rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE)
        .map_err(|e| KikuError::Config(format!("failed to build tray icon: {e}")))
}

#[cfg(not(target_os = "macos"))]
fn show_settings(path: &Path) -> Result<(), KikuError> {
    KikuConfig::write_default_if_missing(path)?;

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path);
        c
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| KikuError::Config(format!("failed to open config {}: {e}", path.display())))
}

/// Native menu bar (macOS) / system tray (Windows) wrapper around `tray-icon` + `muda`.
pub struct NativeTray {
    tray_icon: TrayIcon,
    status_item: MenuItem,
    retry_item: MenuItem,
    open_config_item: MenuItem,
    quit_item: MenuItem,
    _menu: Menu,
    model: TrayStateModel,
}

impl NativeTray {
    pub fn new() -> Result<Self, KikuError> {
        platform::init_ui_thread();

        let model = TrayStateModel::default();
        let status_item = MenuItem::new(model.status_label(), false, None);
        let retry_item = MenuItem::new("Retry Last Dictation", model.retry_enabled, None);
        let open_config_item = MenuItem::new(
            if cfg!(target_os = "macos") {
                "Settings…"
            } else {
                "Open Config"
            },
            true,
            None,
        );
        let quit_item = MenuItem::new("Quit", true, None);

        let menu = Menu::new();
        menu.append_items(&[
            &status_item,
            &PredefinedMenuItem::separator(),
            &retry_item,
            &open_config_item,
            &PredefinedMenuItem::separator(),
            &quit_item,
        ])
        .map_err(|e| KikuError::Config(format!("failed to build tray menu: {e}")))?;

        let icon = build_tray_icon(model.state)?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(model.tooltip());
        #[cfg(target_os = "macos")]
        let tray_icon = tray_icon.with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let tray_icon = tray_icon.with_icon(icon);
        let tray_icon = tray_icon
            .build()
            .map_err(|e| KikuError::Config(format!("failed to create tray icon: {e}")))?;

        Ok(Self {
            tray_icon,
            status_item,
            retry_item,
            open_config_item,
            quit_item,
            _menu: menu,
            model,
        })
    }

    pub fn apply_state(&mut self, state: SessionState) -> Result<(), KikuError> {
        self.model.apply(state);
        let icon = build_tray_icon(state)?;
        #[cfg(target_os = "macos")]
        let result = if state == SessionState::Idle {
            self.tray_icon.set_icon_templated(Some(icon))
        } else {
            self.tray_icon.set_icon(Some(icon))
        };
        #[cfg(not(target_os = "macos"))]
        let result = self.tray_icon.set_icon(Some(icon));
        result.map_err(|e| KikuError::Config(format!("failed to update tray icon: {e}")))?;
        let _ = self.tray_icon.set_tooltip(Some(self.model.tooltip()));
        self.status_item.set_text(self.model.status_label());
        self.retry_item.set_enabled(self.model.retry_enabled);
        Ok(())
    }

    pub fn map_menu_event(&self, id: &MenuId) -> Option<TrayCommand> {
        if id == self.retry_item.id() {
            Some(TrayCommand::RetryLastDictation)
        } else if id == self.open_config_item.id() {
            Some(TrayCommand::OpenConfig)
        } else if id == self.quit_item.id() {
            Some(TrayCommand::Quit)
        } else {
            None
        }
    }

    pub fn model(&self) -> TrayStateModel {
        self.model
    }
}

/// Dispatches a TrayCommand using the worker control channel and config path.
/// Returns `true` when the tray loop should exit.
pub fn handle_tray_command(
    command: TrayCommand,
    control_tx: &Sender<WorkerControl>,
    config_path: &Path,
) -> bool {
    match command {
        TrayCommand::RetryLastDictation => {
            let _ = control_tx.send(WorkerControl::Retry);
            false
        }
        TrayCommand::OpenConfig => {
            if let Err(err) = show_settings(config_path) {
                eprintln!("[kiku] {err}");
            }
            false
        }
        TrayCommand::Quit => {
            let _ = control_tx.send(WorkerControl::Quit);
            true
        }
    }
}

/// Runs the native tray event loop on the main thread until Quit is selected or the worker exits.
pub fn run_tray_event_loop(
    state_rx: &Receiver<SessionState>,
    control_tx: &Sender<WorkerControl>,
    config_path: &Path,
) -> Result<(), KikuError> {
    let mut tray = NativeTray::new()?;
    // AppKit routes keyboard shortcuts in the settings form through the app menu.
    #[cfg(target_os = "macos")]
    let _app_menu = platform::install_edit_menu()?;
    let menu_rx = MenuEvent::receiver();

    loop {
        platform::pump_os_events();

        loop {
            match state_rx.try_recv() {
                Ok(state) => {
                    if let Err(err) = tray.apply_state(state) {
                        eprintln!("[kiku] tray state update error: {err}");
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }

        while let Ok(event) = menu_rx.try_recv() {
            if let Some(cmd) = tray.map_menu_event(&event.id)
                && handle_tray_command(cmd, control_tx, config_path)
            {
                return Ok(());
            }
        }

        thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };

    pub fn init_ui_thread() {}

    pub fn pump_os_events() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2::{MainThreadMarker, rc::autoreleasepool};
    use objc2_app_kit::{NSApplication, NSEventMask};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};

    pub fn install_edit_menu() -> Result<muda::Menu, super::KikuError> {
        use muda::{Menu, PredefinedMenuItem as Item, Submenu};
        let edit = Submenu::with_items(
            "Edit",
            true,
            &[
                &Item::undo(None),
                &Item::redo(None),
                &Item::separator(),
                &Item::cut(None),
                &Item::copy(None),
                &Item::paste(None),
                &Item::select_all(None),
            ],
        )
        .and_then(|edit| Menu::with_items(&[&Submenu::new("Kiku", true), &edit]))
        .map_err(|e| super::KikuError::Config(format!("failed to create edit menu: {e}")))?;
        edit.init_for_nsapp();
        Ok(edit)
    }

    pub fn init_ui_thread() {
        let mtm = MainThreadMarker::new().expect("tray must run on the main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
    }

    pub fn pump_os_events() {
        // Core Foundation alone does not dispatch status button clicks to AppKit.
        autoreleasepool(|_| {
            let mtm = MainThreadMarker::new().expect("tray must run on the main thread");
            let app = NSApplication::sharedApplication(mtm);
            let now = NSDate::distantPast();
            // SAFETY: AppKit exports this immutable run loop mode on macOS.
            let mode = unsafe { NSDefaultRunLoopMode };
            while let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&now),
                mode,
                true,
            ) {
                app.sendEvent(&event);
            }
        });
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    pub fn init_ui_thread() {}
    pub fn pump_os_events() {}
}
