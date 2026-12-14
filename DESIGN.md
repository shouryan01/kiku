# Kiku design

Kiku runs in the menu bar on macOS and the system tray on Windows. Keep focus in the app where the user is typing.

## Identity

Use the pink chrysanthemum with 聴 for the app icon, Settings, and README. The menu bar uses a transparent 44-pixel version at 22 points. Keep the flower in color on both light and dark backgrounds. Preserve its center when adding a badge.

## Settings

One click opens a native popover attached to the menu bar flower. Show **Kiku** with no subtitle. Place a labeled light beside the name and Retry Last Dictation at the right. Use green for ready, yellow for recording or processing, and red for errors or retry. Keep the model dropdowns visible. Collapse the sound menus and four audio controls under Advanced by default. Keep the header fixed when resizing. Clicking the flower beside Kiku shows the full-size logo over a dimmed screen. Click or press Escape to dismiss it and keep editing. Save dropdowns and checkboxes immediately. Save a replacement API key when editing ends. Escape or clicking outside dismisses the popover. Display errors above the footer.

## Dictation

- Hold the activation key to dictate. Release it to finish.
- Start microphone capture on key-down. Keep those first samples in memory while waiting for a 250 ms hold. Discard short taps without uploading audio, playing cues, or interrupting playback. Keep the microphone off while idle.
- Paste at the active cursor. Restore the previous clipboard contents.
- Resume media only if Kiku paused it.

## Status and recovery

Show the nonactivating, click-through pill near the bottom of the active screen. Use the pink waveform on dark plum. Show the elapsed time while listening and “Transcribing…” during processing. Hide it in all other states. Pill visibility and recording sounds change immediately. Default to quiet Purr and Frog cues when entering and leaving recording. Preview the selected sound even if automatic cues are muted. Allow independent silence or a local audio file for either cue. Keep cues independent of pill visibility.

Pair each badge color with a text label in the menu so users can tell states apart without relying on color.

| State | Badge | Meaning |
| --- | --- | --- |
| Idle | None | Ready to dictate. |
| Recording | Red dot | The microphone is capturing speech. |
| Processing | Amber ring | Kiku is preparing the transcript. |
| Error | Pink cross | The session failed. |
| Retry available | Blue dot | Kiku can retry the last failed transcription. |

Enable Retry only while Kiku holds the failed audio in memory. Starting a new session clears that audio.
