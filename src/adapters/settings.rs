use super::activation_key::ActivationKey;
use crate::{config::KikuConfig, ports::KikuError};
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSButton, NSImage, NSPopUpButton,
    NSSecureTextField, NSTextField, NSTextFieldBezelStyle, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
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

pub fn show_settings(path: &Path) -> Result<(), KikuError> {
    let mtm = MainThreadMarker::new().expect("settings run on the tray thread");
    autoreleasepool(|_| edit(path, mtm))
}

fn edit(path: &Path, mtm: MainThreadMarker) -> Result<(), KikuError> {
    let mut cfg = KikuConfig::load_from_path(path)?;
    let current = ActivationKey::parse(&cfg.activation_key)?;
    let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    let form = NSView::new(mtm);
    form.setFrame(rect(0., 0., 370., 300.));
    let row = |title: &str, y, control: &NSView| {
        let label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
        label.setFrame(rect(0., y + 2., 120., 20.));
        control.setFrame(rect(122., y, 248., 24.));
        form.addSubview(&label);
        form.addSubview(control);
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
    row("Hold to dictate", 270., &key);
    let stt = NSTextField::new(mtm);
    stt.setStringValue(&NSString::from_str(&cfg.stt_model));
    row("Transcription", 228., &stt);
    let clean = NSTextField::new(mtm);
    clean.setStringValue(&NSString::from_str(&cfg.post_process_model));
    row("Text cleanup", 194., &clean);
    let secret = NSSecureTextField::new(mtm);
    let from_env = std::env::var("GROQ_API_KEY").is_ok_and(|s| !s.trim().is_empty());
    secret.setEnabled(!from_env);
    secret.setPlaceholderString(Some(&NSString::from_str(if from_env {
        "Using GROQ_API_KEY"
    } else {
        "Leave blank to keep current key"
    })));
    row("Groq API key", 160., &secret);
    let check = |title: &str, y, enabled: bool| {
        // SAFETY: No target or selector. Values are read when Save is pressed.
        let button = unsafe {
            NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), None, None, mtm)
        };
        button.setState(enabled.into());
        button.setFrame(rect(122., y, 248., 22.));
        form.addSubview(&button);
        button
    };
    let label = NSTextField::labelWithString(&NSString::from_str("Audio"), mtm);
    label.setFrame(rect(0., 111., 120., 20.));
    form.addSubview(&label);
    let audio = &mut cfg.audio_pipeline;
    let mono = check("Resample to 16 kHz mono", 112., audio.resample_16khz_mono);
    let noise = check("Reduce background noise", 82., audio.noise_suppression);
    let trim = check("Trim silence", 52., audio.vad_trim);
    let compress = check("Compress audio", 22., audio.compress_opus_or_flac);

    for field in [&*stt, &*clean, &*secret] {
        field.setBezelStyle(NSTextFieldBezelStyle::RoundedBezel);
    }
    let dialog = NSAlert::new(mtm);
    if let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str("waveform.circle.fill"),
        None,
    ) {
        // SAFETY: The alert receives a non-null AppKit image.
        unsafe { dialog.setIcon(Some(&image)) };
    }
    dialog.setMessageText(&NSString::from_str("Kiku Settings"));
    dialog.setInformativeText(&NSString::from_str("Restart Kiku to apply changes."));
    dialog.setAccessoryView(Some(&form));
    dialog.addButtonWithTitle(&NSString::from_str("Save"));
    dialog.addButtonWithTitle(&NSString::from_str("Cancel"));
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    while dialog.runModal() == NSAlertFirstButtonReturn {
        cfg.activation_key = key
            .titleOfSelectedItem()
            .unwrap()
            .to_string()
            .replace(' ', "");
        cfg.stt_model = stt.stringValue().to_string();
        cfg.post_process_model = clean.stringValue().to_string();
        cfg.audio_pipeline.resample_16khz_mono = mono.state() == 1;
        cfg.audio_pipeline.noise_suppression = noise.state() == 1;
        cfg.audio_pipeline.vad_trim = trim.state() == 1;
        cfg.audio_pipeline.compress_opus_or_flac = compress.state() == 1;
        match save(path, &cfg, &secret.stringValue().to_string()) {
            Ok(()) => break,
            Err(message) => dialog.setInformativeText(&NSString::from_str(&message)),
        }
    }
    Ok(())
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
