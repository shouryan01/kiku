use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSModalResponseOK, NSOpenPanel, NSPopUpButton, NSPopover, NSPopoverBehavior, NSSound,
};
use objc2_foundation::NSString;
use std::{cell::RefCell, path::Path};

const BUILT_INS: &[&str] = &[
    "None",
    "Basso",
    "Blow",
    "Bottle",
    "Frog",
    "Funk",
    "Glass",
    "Hero",
    "Morse",
    "Ping",
    "Pop",
    "Purr",
    "Sosumi",
    "Submarine",
    "Tink",
];
const CUSTOM: &str = "Choose audio file…";

pub type Cue = Option<Retained<NSSound>>;
pub struct Feedback {
    pub visible: bool,
    pub enabled: bool,
    pub cues: [Cue; 2],
}

pub fn load(name: &str) -> Cue {
    if name == "None" {
        return None;
    }
    let path = if Path::new(name).is_absolute() {
        name.to_owned()
    } else if BUILT_INS.contains(&name) {
        format!("/System/Library/Sounds/{name}.aiff")
    } else {
        return None;
    };
    let sound = NSSound::initWithContentsOfFile_byReference(
        NSSound::alloc(),
        &NSString::from_str(&path),
        false,
    )?;
    sound.setVolume(0.22);
    Some(sound)
}

pub fn play(cues: &[Cue; 2], index: usize) {
    for sound in cues.iter().flatten() {
        sound.stop();
    }
    if let Some(sound) = &cues[index] {
        sound.setCurrentTime(0.);
        sound.play();
    }
}

pub struct Picker {
    pub menu: Retained<NSPopUpButton>,
    selection: RefCell<(String, Cue)>,
}

impl Picker {
    pub fn new(mtm: MainThreadMarker, current: &str) -> Self {
        let picker = Self {
            menu: NSPopUpButton::new(mtm),
            selection: RefCell::new((current.into(), load(current))),
        };
        picker.refresh();
        picker
    }

    pub fn selected(&self) -> (String, Cue) {
        self.selection.borrow().clone()
    }

    fn refresh(&self) {
        let current = self.selection.borrow();
        let name = current.0.as_str();
        self.menu.removeAllItems();
        for title in BUILT_INS {
            self.menu.addItemWithTitle(&NSString::from_str(title));
        }
        let label = if BUILT_INS.contains(&name) {
            name.to_owned()
        } else {
            let file = Path::new(name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(name);
            let label = format!("Custom · {file}");
            self.menu.addItemWithTitle(&NSString::from_str(&label));
            label
        };
        self.menu.addItemWithTitle(&NSString::from_str(CUSTOM));
        self.menu.selectItemWithTitle(&NSString::from_str(&label));
    }

    pub fn change(&self, popover: &NSPopover) -> Result<bool, &'static str> {
        let Some(title) = self.menu.titleOfSelectedItem() else {
            return Ok(false);
        };
        let title = title.to_string();
        let name = if title == CUSTOM {
            self.refresh();
            let panel = NSOpenPanel::openPanel(self.menu.mtm());
            panel.setMessage(Some(&NSString::from_str(
                "Choose a short audio file for this recording cue.",
            )));
            popover.setBehavior(NSPopoverBehavior::ApplicationDefined);
            let result = panel.runModal();
            popover.setBehavior(NSPopoverBehavior::Transient);
            if result != NSModalResponseOK {
                return Ok(false);
            }
            panel
                .URL()
                .and_then(|url| url.path())
                .ok_or("Could not read the file path.")?
                .to_string()
        } else if BUILT_INS.contains(&title.as_str()) {
            title
        } else {
            self.selected().0
        };
        let cue = load(&name);
        if name != "None" && cue.is_none() {
            self.refresh();
            return Err("Cannot play this file. Try a WAV or AIFF file.");
        }
        if let Some(old) = self.selection.borrow().1.as_ref() {
            old.stop();
        }
        self.selection.replace((name, cue));
        self.refresh();
        Ok(true)
    }
}
