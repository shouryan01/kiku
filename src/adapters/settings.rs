use super::activation_key::ActivationKey;
use super::sounds::{self, Feedback, Picker};
use super::tray::TrayCommand;
use crate::ports::SessionState;
use crate::{config::KikuConfig, ports::KikuError};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSBackingStoreType, NSButton, NSColor, NSControl,
    NSEvent, NSEventType, NSFloatingWindowLevel, NSFont, NSImage, NSImageView, NSPanel,
    NSPopUpButton, NSPopover, NSPopoverBehavior, NSSecureTextField, NSTextField,
    NSTextFieldBezelStyle, NSView, NSViewController, NSWindowStyleMask,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSRectEdge, NSSize, NSString};
use std::{cell::Cell, rc::Rc};
use std::{io::Write, path::Path};
use toml_edit::{DocumentMut, value};

fn save(path: &Path, cfg: &KikuConfig, replacement: &str) -> Result<(), String> {
    if cfg.stt_model.trim().is_empty() || cfg.post_process_model.trim().is_empty() {
        return Err("Enter both model names.".into());
    }
    let parent = path.parent().ok_or("Missing settings folder.")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut doc = if path.exists() {
        std::fs::read_to_string(path)
            .map_err(|e| e.to_string())?
            .parse::<DocumentMut>()
            .map_err(|_| "Invalid configuration file.")?
    } else {
        DocumentMut::new()
    };
    if !replacement.trim().is_empty() {
        doc["groq_api_key"] = value(replacement.trim());
    }
    doc["fast_cleanup"] = value(cfg.fast_cleanup);
    doc["start_sound"] = value(&cfg.start_sound);
    doc["stop_sound"] = value(&cfg.stop_sound);
    doc["sound_effects"] = value(cfg.sound_effects);
    doc["show_pill"] = value(cfg.show_pill);
    doc["activation_key"] = value(&cfg.activation_key);
    doc["stt_model"] = value(cfg.stt_model.trim());
    doc["post_process_model"] = value(cfg.post_process_model.trim());
    let audio = &cfg.audio_pipeline;
    let table = &mut doc["audio_pipeline"];
    table["resample_16khz_mono"] = value(audio.resample_16khz_mono);
    table["noise_suppression"] = value(audio.noise_suppression);
    table["vad_trim"] = value(audio.vad_trim);
    table["compress_opus_or_flac"] = value(audio.compress_opus_or_flac);
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    tmp.write_all(doc.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

type Callback = Box<dyn Fn(&NSControl)>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KikuSettingsAction"]
    #[ivars = Callback]
    struct ButtonAction;

    impl ButtonAction {
        #[unsafe(method(perform:))]
        fn perform(&self, sender: &NSControl) {
            (self.ivars())(sender);
        }
    }
);

pub struct Settings {
    popover: Retained<NSPopover>,
    preview: Retained<NSPanel>,
    // NSButton has a non-retaining target. Keep it alive until dismissal.
    _actions: Vec<Retained<ButtonAction>>,
    feedback: Rc<Cell<Option<Feedback>>>,
    commit_key: Box<dyn Fn()>,
    status: Retained<NSTextField>,
    dot: Retained<NSTextField>,
    retry: Retained<NSButton>,
    command: Rc<Cell<Option<TrayCommand>>>,
}

impl Drop for Settings {
    fn drop(&mut self) {
        (self.commit_key)();
        self.preview.orderOut(None);
    }
}

impl Settings {
    pub fn handle_preview(&self, event: &NSEvent) -> bool {
        if !self.preview.isVisible() {
            return false;
        }
        match event.r#type() {
            NSEventType::LeftMouseDown | NSEventType::RightMouseDown => (),
            NSEventType::KeyDown if event.keyCode() == 53 => (),
            NSEventType::KeyDown => return true,
            _ => return false,
        }
        self.preview.orderOut(None);
        self.popover.setBehavior(NSPopoverBehavior::Transient);
        true
    }

    pub fn take_feedback(&self) -> Option<Feedback> {
        self.feedback.take()
    }

    pub fn take_command(&self) -> Option<TrayCommand> {
        self.command.take()
    }
    pub fn update(&self, state: SessionState) {
        let (label, color) = match state {
            SessionState::Idle => ("Ready", NSColor::systemGreenColor()),
            SessionState::Recording => ("Recording", NSColor::systemYellowColor()),
            SessionState::Processing => ("Processing", NSColor::systemYellowColor()),
            SessionState::RetryAvailable => ("Retry available", NSColor::systemRedColor()),
            SessionState::Error => ("Error", NSColor::systemRedColor()),
        };
        self.dot.setTextColor(Some(&color));
        self.status.setStringValue(&NSString::from_str(label));
        self.retry
            .setEnabled(matches!(state, SessionState::RetryAvailable));
    }

    pub fn is_shown(&self) -> bool {
        self.popover.isShown()
    }
}

pub fn show_settings(
    path: &Path,
    tray: &tray_icon::TrayIcon,
    state: SessionState,
) -> Result<Settings, KikuError> {
    let mtm = MainThreadMarker::new().expect("settings run on the tray thread");
    let anchor = tray
        .ns_status_item()
        .and_then(|item| item.button(mtm))
        .ok_or_else(|| KikuError::Config("menu bar button is unavailable".into()))?;
    let cfg = KikuConfig::load_from_path(path)?;
    let current = ActivationKey::parse(&cfg.activation_key)?;
    let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    let form = NSView::new(mtm);
    form.setFrame(rect(0., 0., 416., 382.));
    let fields = NSView::new(mtm);
    fields.setFrame(rect(20., 60., 376., 322.));
    // Keep the header and controls pinned to the menu bar during resizing.
    fields.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
    form.addSubview(&fields);
    let flower = NSImageView::new(mtm);
    flower.setFrame(rect(0., 265., 40., 40.));
    let data = objc2_foundation::NSData::with_bytes(include_bytes!("../../assets/kiku-tray.png"));
    use objc2::AnyThread;
    let image = NSImage::initWithData(NSImage::alloc(), &data);
    flower.setImage(image.as_deref());
    fields.addSubview(&flower);
    let title = NSTextField::labelWithString(&NSString::from_str("Kiku"), mtm);
    title.setFont(Some(&NSFont::boldSystemFontOfSize(17.)));
    title.setFrame(rect(47., 273., 46., 23.));
    fields.addSubview(&title);
    let dot = NSTextField::labelWithString(&NSString::from_str("●"), mtm);
    dot.setFrame(rect(97., 275., 16., 20.));
    fields.addSubview(&dot);
    let status = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    status.setFrame(rect(114., 275., 100., 20.));
    fields.addSubview(&status);
    let note = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    note.setFont(Some(&NSFont::systemFontOfSize(12.)));
    note.setTextColor(Some(&NSColor::systemRedColor()));
    note.setFrame(rect(20., 44., 376., 17.));
    form.addSubview(&note);
    let row = |parent: &NSView, title: &str, y, control: &NSView| {
        let label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
        label.setFrame(rect(0., y + 2., 120., 20.));
        control.setFrame(rect(122., y, 248., 24.));
        parent.addSubview(&label);
        parent.addSubview(control);
    };
    let key = NSPopUpButton::new(mtm);
    for title in [
        "Right Option",
        "Left Option",
        "Right Control",
        "Left Control",
        "Right Command",
        "Left Command",
        "Fn",
        "F13",
        "F14",
        "F15",
        "F16",
        "F17",
        "F18",
        "F19",
        "F20",
    ] {
        let item = NSString::from_str(title);
        key.addItemWithTitle(&item);
        if ActivationKey::parse(title)? == current {
            key.selectItemWithTitle(&item);
        }
    }
    row(&fields, "Hold to dictate", 222., &key);
    let model_menu = |options: &[&str], current: &str| {
        let menu = NSPopUpButton::new(mtm);
        for option in options {
            menu.addItemWithTitle(&NSString::from_str(option));
        }
        let selected = NSString::from_str(current);
        if !options.contains(&current) {
            menu.addItemWithTitle(&selected);
        }
        menu.selectItemWithTitle(&selected);
        menu
    };
    let stt = model_menu(
        &["whisper-large-v3-turbo", "whisper-large-v3"],
        &cfg.stt_model,
    );
    row(&fields, "Transcription", 188., &stt);
    let clean = model_menu(
        &["openai/gpt-oss-20b", "openai/gpt-oss-120b"],
        &cfg.post_process_model,
    );
    row(&fields, "Text cleanup", 154., &clean);
    let secret = NSSecureTextField::new(mtm);
    let from_env = std::env::var("GROQ_API_KEY").is_ok_and(|s| !s.trim().is_empty());
    secret.setEnabled(!from_env);
    secret.setPlaceholderString(Some(&NSString::from_str(if from_env {
        "Using GROQ_API_KEY"
    } else {
        "Leave blank to keep current key"
    })));
    row(&fields, "Groq API key", 120., &secret);
    let check = |parent: &NSView, title: &str, y, enabled: bool| {
        // SAFETY: No target or selector. Attach the shared change handler below.
        let button = unsafe {
            NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), None, None, mtm)
        };
        button.setState(enabled.into());
        button.setFrame(rect(122., y, 248., 22.));
        parent.addSubview(&button);
        button
    };
    let advanced = NSView::new(mtm);
    advanced.setFrame(rect(20., 60., 376., 194.));
    advanced.setHidden(true);
    form.addSubview(&advanced);
    let pickers = Rc::new([
        Picker::new(mtm, &cfg.start_sound),
        Picker::new(mtm, &cfg.stop_sound),
    ]);
    row(&advanced, "Start sound", 162., &pickers[0].menu);
    row(&advanced, "Stop sound", 128., &pickers[1].menu);
    let audio = &cfg.audio_pipeline;
    let mono = check(
        &advanced,
        "Resample to 16 kHz mono",
        94.,
        audio.resample_16khz_mono,
    );
    let noise = check(
        &advanced,
        "Reduce background noise",
        64.,
        audio.noise_suppression,
    );
    let trim = check(&advanced, "Trim silence", 34., audio.vad_trim);
    let compress = check(&advanced, "Compress audio", 4., audio.compress_opus_or_flac);
    let fast = check(
        &fields,
        "Fast cleanup for short sentences",
        80.,
        cfg.fast_cleanup,
    );
    fast.setToolTip(Some(&NSString::from_str("Skip the second Groq request when a short transcript already looks clean. This saves time but can miss corrections.")));
    let pill = check(&fields, "Show floating status pill", 50., cfg.show_pill);
    let sounds = check(&fields, "Play recording sounds", 20., cfg.sound_effects);
    if let Some(cell) = secret.cell() {
        cell.setSendsActionOnEndEditing(true);
    }
    secret.setBezelStyle(NSTextFieldBezelStyle::RoundedBezel);
    let controller = NSViewController::new(mtm);
    controller.setView(&form);
    let popover = NSPopover::new(mtm);
    popover.setContentViewController(Some(&controller));
    popover.setBehavior(NSPopoverBehavior::Transient);
    popover.setAnimates(true);
    let path = path.to_owned();
    let mut actions = Vec::new();
    let feedback = Rc::new(Cell::new(None));
    let changes = feedback.clone();
    let key_field = secret.clone();
    let controls: [&NSControl; 11] = [
        &key, &stt, &clean, &secret, &mono, &noise, &trim, &compress, &fast, &pill, &sounds,
    ];
    use objc2::Message;
    let controls = controls.map(|c| c.retain());
    let mut button = |title: &str, callback: Callback| {
        let action = ButtonAction::alloc(mtm).set_ivars(callback);
        // SAFETY: ButtonAction inherits NSObject's initializer and implements perform:.
        let action: Retained<ButtonAction> = unsafe { msg_send![super(action), init] };
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&action),
                Some(sel!(perform:)),
                mtm,
            )
        };
        actions.push(action);
        button
    };
    let selections = pickers.clone();
    let errors = note.clone();
    let persist: Rc<dyn Fn()> = Rc::new(move || {
        let (Some(selection), Some(transcription), Some(cleanup)) = (
            key.titleOfSelectedItem(),
            stt.titleOfSelectedItem(),
            clean.titleOfSelectedItem(),
        ) else {
            return;
        };
        let (start_sound, start) = selections[0].selected();
        let (stop_sound, stop) = selections[1].selected();
        let cfg = KikuConfig {
            start_sound,
            stop_sound,
            fast_cleanup: fast.state() == 1,
            sound_effects: sounds.state() == 1,
            show_pill: pill.state() == 1,
            activation_key: selection.to_string().replace(' ', ""),
            stt_model: transcription.to_string(),
            post_process_model: cleanup.to_string(),
            audio_pipeline: crate::config::AudioPipelineConfig {
                resample_16khz_mono: mono.state() == 1,
                noise_suppression: noise.state() == 1,
                vad_trim: trim.state() == 1,
                compress_opus_or_flac: compress.state() == 1,
            },
            groq_api_key: None,
        };
        match save(&path, &cfg, &secret.stringValue().to_string()) {
            Ok(()) => {
                changes.set(Some(Feedback {
                    visible: cfg.show_pill,
                    enabled: cfg.sound_effects,
                    cues: [start, stop],
                }));
                if secret.stringValue().length() > 0 {
                    secret.setStringValue(&NSString::from_str(""));
                }
                note.setStringValue(&NSString::from_str(""));
                note.setToolTip(None);
            }
            Err(message) => {
                note.setStringValue(&NSString::from_str(&message));
                note.setToolTip(Some(&NSString::from_str(&message)));
            }
        }
    });
    let preview = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        rect(0., 0., 1., 1.),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    preview.setOpaque(false);
    preview.setHasShadow(false);
    preview.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
        0.06, 0.04, 0.07, 0.65,
    )));
    let overlay = preview.clone();
    let parent = popover.clone();
    let enlarge = button(
        "",
        Box::new(move |sender| {
            let Some(window) = sender.window() else {
                return;
            };
            let Some(screen) = window.screen() else {
                return;
            };
            let Some(image) = logo() else {
                return;
            };
            let frame = screen.frame();
            let side = (frame.size.width.min(frame.size.height) * 0.62).min(540.);
            let content = NSView::new(mtm);
            content.setFrame(rect(0., 0., frame.size.width, frame.size.height));
            let artwork = NSImageView::new(mtm);
            artwork.setFrame(rect(
                (frame.size.width - side) / 2.,
                (frame.size.height - side) / 2.,
                side,
                side,
            ));
            artwork.setImage(Some(&image));
            artwork.setWantsLayer(true);
            if let Some(layer) = artwork.layer() {
                layer.setCornerRadius(side * 0.2);
                layer.setMasksToBounds(true);
            }
            content.addSubview(&artwork);
            parent.setBehavior(NSPopoverBehavior::ApplicationDefined);
            overlay.setLevel(window.level().max(NSFloatingWindowLevel) + 1);
            overlay.setFrame_display(frame, false);
            overlay.setContentView(Some(&content));
            overlay.orderFront(None);
        }),
    );
    enlarge.setBordered(false);
    enlarge.setFrame(flower.frame());
    enlarge.setToolTip(Some(&NSString::from_str("View Kiku logo")));
    fields.addSubview(&enlarge);

    let command = Rc::new(Cell::new(None));
    let dispatch = |cmd| -> Callback {
        let panel = popover.clone();
        let pending = command.clone();
        Box::new(move |_| {
            panel.close();
            if cmd == TrayCommand::RetryLastDictation {
                NSApplication::sharedApplication(mtm).hide(None);
            }
            pending.set(Some(cmd));
        })
    };
    let retry = button(
        "Retry Last Dictation",
        dispatch(TrayCommand::RetryLastDictation),
    );
    retry.setFrame(rect(214., 269., 162., 32.));
    fields.addSubview(&retry);
    let quit = button("Quit Kiku", dispatch(TrayCommand::Quit));
    quit.setFrame(rect(302., 14., 100., 32.));
    form.addSubview(&quit);
    let panel = popover.clone();
    let toggle = button(
        "▸ Advanced",
        Box::new(move |sender| {
            let expand = advanced.isHidden();
            // Resize before revealing the audio rows and hide them before shrinking.
            // An animated resize can briefly draw both groups in the same space.
            panel.setAnimates(false);
            if !expand {
                advanced.setHidden(true);
            }
            let extra = if expand {
                advanced.frame().size.height
            } else {
                0.
            };
            panel.setContentSize(NSSize::new(416., 382. + extra));
            if expand {
                advanced.setHidden(false);
            }
            panel.setAnimates(true);
            let Some(sender) = sender.downcast_ref::<NSButton>() else {
                return;
            };
            sender.setTitle(&NSString::from_str(if expand {
                "▾ Advanced"
            } else {
                "▸ Advanced"
            }));
        }),
    );
    toggle.setFrame(rect(14., 14., 120., 32.));
    form.addSubview(&toggle);
    let save_change = persist.clone();
    let action = ButtonAction::alloc(mtm).set_ivars(Box::new(move |_| save_change()));
    // SAFETY: All controls send perform: to the retained NSObject target.
    let action: Retained<ButtonAction> = unsafe { msg_send![super(action), init] };
    for control in controls {
        unsafe {
            control.setTarget(Some(&action));
            control.setAction(Some(sel!(perform:)));
        }
    }
    actions.push(action);
    for (index, picker) in pickers.iter().enumerate() {
        let choices = pickers.clone();
        let panel = popover.clone();
        let error = errors.clone();
        let save_choice = persist.clone();
        let action = ButtonAction::alloc(mtm).set_ivars(Box::new(move |_| {
            match choices[index].change(&panel) {
                Ok(true) => {
                    sounds::play(&[choices[0].selected().1, choices[1].selected().1], index);
                    save_choice();
                }
                Ok(false) => (),
                Err(message) => error.setStringValue(&NSString::from_str(message)),
            }
        }));
        // SAFETY: The retained target implements perform: for the popup control.
        let action: Retained<ButtonAction> = unsafe { msg_send![super(action), init] };
        unsafe {
            picker.menu.setTarget(Some(&action));
            picker.menu.setAction(Some(sel!(perform:)));
        }
        actions.push(action);
    }
    let commit_key = Box::new(move || {
        if key_field.stringValue().length() > 0 {
            persist();
        }
    });
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    popover.showRelativeToRect_ofView_preferredEdge(anchor.bounds(), &anchor, NSRectEdge::MinY);
    let settings = Settings {
        feedback,
        commit_key,
        preview,
        popover,
        _actions: actions,
        command,
        status,
        dot,
        retry,
    };
    settings.update(state);
    Ok(settings)
}

pub fn logo() -> Option<objc2::rc::Retained<NSImage>> {
    use objc2::AnyThread;
    let data = objc2_foundation::NSData::with_bytes(include_bytes!("../../assets/kiku-logo.png"));
    NSImage::initWithData(NSImage::alloc(), &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_round_trip_preserves_key_and_unrelated_options() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "groq_api_key = 'original'\n# keep\nother = 1\n").unwrap();
        let mut cfg = KikuConfig::load_from_path(&path).unwrap();
        cfg.fast_cleanup = true;
        cfg.show_pill = false;
        cfg.sound_effects = false;
        cfg.start_sound = "None".into();
        cfg.stop_sound = "/tmp/My Sound.wav".into();
        cfg.audio_pipeline.vad_trim = false;
        cfg.activation_key = "LeftOption".into();
        save(&path, &cfg, "").unwrap();
        assert_eq!(KikuConfig::load_from_path(&path).unwrap(), cfg);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("# keep\nother = 1")
        );
        save(&path, &cfg, "new").unwrap();
        assert_eq!(
            KikuConfig::load_from_path(&path)
                .unwrap()
                .groq_api_key
                .as_deref(),
            Some("new")
        );
    }

    #[test]
    fn invalid_model_does_not_overwrite_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "# untouched").unwrap();
        let cfg = KikuConfig {
            stt_model: " ".into(),
            ..Default::default()
        };
        assert!(save(&path, &cfg, "").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# untouched");
    }
}
