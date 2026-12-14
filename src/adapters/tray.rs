use std::path::Path;
#[cfg(not(target_os = "macos"))]
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[cfg(target_os = "macos")]
use super::settings::{Settings, show_settings};
use crate::adapters::activation_key::WorkerControl;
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

/// The transparent chrysanthemum at 2x the 22-point macOS status item size.
fn logo_pixels() -> &'static [u8] {
    static LOGO: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
        let bytes = include_bytes!("../../assets/kiku-tray.png");
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .expect("embedded Kiku logo");
        let mut pixels = vec![0; (TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4) as usize];
        let frame = reader.next_frame(&mut pixels).expect("valid tray icon");
        assert_eq!(
            (frame.width, frame.height, frame.color_type, frame.bit_depth),
            (
                TRAY_ICON_SIZE,
                TRAY_ICON_SIZE,
                png::ColorType::Rgba,
                png::BitDepth::Eight
            )
        );
        pixels
    });
    &LOGO
}

/// Keep the flower visible in every state. A dark keyline separates the badge
/// from both the petals and a light menu bar.
pub fn render_state_icon_rgba(state: SessionState) -> Vec<u8> {
    let mut pixels = logo_pixels().to_vec();
    let color = match state {
        SessionState::Idle => return pixels,
        SessionState::Recording => [255, 59, 48],
        SessionState::Processing => [255, 180, 24],
        SessionState::Error => [255, 94, 109],
        SessionState::RetryAvailable => [56, 189, 248],
    };
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (index % TRAY_ICON_SIZE as usize) as f32 - 34.5;
        let y = (index / TRAY_ICON_SIZE as usize) as f32 - 34.5;
        let radius = x.hypot(y);
        if radius > 9. {
            continue;
        }
        let shape = match state {
            SessionState::Processing => (radius - 4.5).abs() - 1.75,
            SessionState::Error => (x.abs() - y.abs()).abs().max(radius - 4.) - 1.5,
            _ => radius - 6.,
        };
        let fill = (0.5 - shape).clamp(0., 1.);
        for (channel, ink) in pixel[..3].iter_mut().zip(color) {
            *channel = (36. + (ink as f32 - 36.) * fill).round() as u8;
        }
        pixel[3] = ((9. - radius).min(1.) * 255.).round() as u8;
    }
    pixels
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
        let tray_icon = tray_icon.with_menu_on_left_click(false);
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

/// Dispatches a TrayCommand using the worker control channel and settings presenter.
/// Returns `true` when the tray loop should exit.
pub fn handle_tray_command(
    command: TrayCommand,
    control_tx: &Sender<WorkerControl>,
    open_settings: impl FnOnce() -> Result<(), KikuError>,
) -> bool {
    match command {
        TrayCommand::RetryLastDictation => {
            let _ = control_tx.send(WorkerControl::Retry);
            false
        }
        TrayCommand::OpenConfig => {
            if let Err(err) = open_settings() {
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
    #[cfg(target_os = "macos")]
    let mut pill = super::pill::Pill::new();
    #[cfg(target_os = "macos")]
    let (mut show_pill, mut sound_effects, mut cues) = {
        let cfg = KikuConfig::load_from_path(config_path)?;
        (
            cfg.show_pill,
            cfg.sound_effects,
            [&cfg.start_sound, &cfg.stop_sound].map(|name| super::sounds::load(name)),
        )
    };
    #[cfg(target_os = "macos")]
    let mut settings: Option<Settings> = None;
    let menu_rx = MenuEvent::receiver();

    loop {
        #[cfg(target_os = "macos")]
        platform::pump_os_events(settings.as_ref());
        #[cfg(not(target_os = "macos"))]
        platform::pump_os_events();
        #[cfg(target_os = "macos")]
        let panel_command = settings.as_ref().and_then(Settings::take_command);
        #[cfg(not(target_os = "macos"))]
        let panel_command: Option<TrayCommand> = None;
        #[cfg(target_os = "macos")]
        {
            use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
            pill.tick();
            for event in TrayIconEvent::receiver().try_iter() {
                if let TrayIconEvent::Click {
                    id,
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                    && &id == tray.tray_icon.id()
                    && settings.is_none()
                {
                    match show_settings(config_path, &tray.tray_icon, tray.model().state) {
                        Ok(panel) => settings = Some(panel),
                        Err(err) => eprintln!("[kiku] settings error: {err}"),
                    }
                }
            }
            if let Some(feedback) = settings.as_ref().and_then(Settings::take_feedback) {
                sound_effects = feedback.enabled;
                cues = feedback.cues;
                let visible = feedback.visible;
                if show_pill != visible {
                    show_pill = visible;
                    pill.update(tray.model().state, show_pill);
                }
            }
            if settings.as_ref().is_some_and(|panel| !panel.is_shown()) {
                settings = None;
            }
        }

        loop {
            match state_rx.try_recv() {
                Ok(state) => {
                    #[cfg(target_os = "macos")]
                    if let Some(panel) = &settings {
                        panel.update(state);
                    }
                    #[cfg(target_os = "macos")]
                    pill.update(state, show_pill);
                    #[cfg(target_os = "macos")]
                    if sound_effects {
                        let was_recording = tray.model().state == SessionState::Recording;
                        let recording = state == SessionState::Recording;
                        if recording != was_recording {
                            super::sounds::play(&cues, if recording { 0 } else { 1 });
                        }
                    }
                    if let Err(err) = tray.apply_state(state) {
                        eprintln!("[kiku] tray state update error: {err}");
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }

        let menu_commands = menu_rx
            .try_iter()
            .filter_map(|event| tray.map_menu_event(&event.id));
        for cmd in panel_command.into_iter().chain(menu_commands) {
            if handle_tray_command(cmd, control_tx, || {
                #[cfg(target_os = "macos")]
                {
                    settings = Some(show_settings(
                        config_path,
                        &tray.tray_icon,
                        tray.model().state,
                    )?);
                    Ok(())
                }
                #[cfg(not(target_os = "macos"))]
                show_settings(config_path)
            }) {
                return Ok(());
            }
        }

        #[cfg(not(target_os = "macos"))]
        std::thread::sleep(std::time::Duration::from_millis(16));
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
        if let Some(icon) = super::super::settings::logo() {
            // SAFETY: AppKit receives a valid, non-null NSImage on the main thread.
            unsafe { app.setApplicationIconImage(Some(&icon)) };
        }
    }

    pub fn pump_os_events(settings: Option<&super::Settings>) {
        // Core Foundation alone does not dispatch status button clicks to AppKit.
        autoreleasepool(|_| {
            let mtm = MainThreadMarker::new().expect("tray must run on the main thread");
            let app = NSApplication::sharedApplication(mtm);
            // Let AppKit wake immediately on input while bounding channel polling latency.
            let deadline = NSDate::dateWithTimeIntervalSinceNow(0.032);
            // SAFETY: AppKit exports this immutable run loop mode on macOS.
            let mode = unsafe { NSDefaultRunLoopMode };
            if let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&deadline),
                mode,
                true,
            ) {
                if !settings.is_some_and(|panel| panel.handle_preview(&event)) {
                    app.sendEvent(&event);
                }
            }
        });
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    pub fn init_ui_thread() {}
    pub fn pump_os_events() {}
}
