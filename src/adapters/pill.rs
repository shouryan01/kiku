//! A click-through status panel. It must never take focus from the paste target.
use crate::ports::SessionState;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFloatingWindowLevel, NSPanel, NSScreen, NSTextField, NSView,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::time::Instant;

const WIDTH: f64 = 164.;
const HEIGHT: f64 = 38.;

pub struct Pill {
    panel: Retained<NSPanel>,
    label: Retained<NSTextField>,
    started: Option<Instant>,
    seconds: u64,
}

impl Pill {
    pub fn new() -> Self {
        let mtm = MainThreadMarker::new().expect("tray thread");
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(0., 0., WIDTH, HEIGHT),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setHidesOnDeactivate(false);
        panel.setIgnoresMouseEvents(true);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setLevel(NSFloatingWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        let content = NSView::new(mtm);
        content.setFrame(rect(0., 0., WIDTH, HEIGHT));
        content.setWantsLayer(true);
        let layer = content.layer().expect("layer-backed view");
        layer.setCornerRadius(HEIGHT / 2.);
        let plum = NSColor::colorWithSRGBRed_green_blue_alpha(0.14, 0.10, 0.13, 0.96);
        layer.setBackgroundColor(Some(&plum.CGColor()));
        let pink = NSColor::colorWithSRGBRed_green_blue_alpha(1., 0.74, 0.73, 1.);
        for (i, h) in [6., 13., 20., 11., 7.].into_iter().enumerate() {
            let bar = NSView::new(mtm);
            bar.setFrame(rect(16. + i as f64 * 4., (HEIGHT - h) / 2., 2.5, h));
            bar.setWantsLayer(true);
            let layer = bar.layer().expect("layer-backed bar");
            layer.setCornerRadius(1.25);
            layer.setBackgroundColor(Some(&pink.CGColor()));
            content.addSubview(&bar);
        }
        let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        label.setFrame(rect(44., 10., 116., 18.));
        label.setTextColor(Some(&NSColor::whiteColor()));
        content.addSubview(&label);
        panel.setContentView(Some(&content));
        Self {
            panel,
            label,
            started: None,
            seconds: 0,
        }
    }

    pub fn update(&mut self, state: SessionState, visible: bool) {
        self.started = None;
        if !visible || !matches!(state, SessionState::Recording | SessionState::Processing) {
            self.panel.orderOut(None);
            return;
        }
        if state == SessionState::Recording {
            self.started = Some(Instant::now());
            self.seconds = u64::MAX;
            self.tick();
        } else {
            self.label
                .setStringValue(&NSString::from_str("Transcribing…"));
        }
        if let Some(screen) = NSScreen::mainScreen(self.panel.mtm()) {
            let frame = screen.visibleFrame();
            self.panel.setFrameOrigin(NSPoint::new(
                frame.origin.x + (frame.size.width - WIDTH) / 2.,
                frame.origin.y + 28.,
            ));
        }
        self.panel.orderFrontRegardless();
    }

    pub fn tick(&mut self) {
        if let Some(start) = self.started {
            let secs = start.elapsed().as_secs();
            if secs != self.seconds {
                self.seconds = secs;
                self.label.setStringValue(&NSString::from_str(&format!(
                    "Listening   {}:{:02}",
                    secs / 60,
                    secs % 60
                )));
            }
        }
    }
}
