# Kiku tasks

## Response time vs. Wispr Flow

The first three live pairs put Kiku at 690 ms and Wispr Flow at 536 ms median from release to paste. The separate cloud experiment attributed about 94% of elapsed time to transcription and cleanup. The fast path reached 416 ms to ready text in a separate experiment. Measure it through paste before claiming a win. See [benchmark details](BENCHMARKS.md).

- [ ] Record per-stage elapsed times for capture finalization, encoding, transcription, cleanup, and paste. Keep audio, credentials, and transcript text out of timing logs. Measure key-down to first sample separately.
- [ ] Reduce second requests. Compare the existing fast path with local punctuation and vocabulary fixes for short commands. Keep full cleanup for ambiguous edits and false starts.
- [ ] Compare a shared HTTP client for transcription and cleanup with the current separate clients. Measure connection reuse, cold starts, and warm requests while keeping models and audio fixed.
- [ ] Profile encoding and upload size by clip length. Compare WAV and FLAC while keeping recognition settings constant. Check whether lower encoding time offsets larger uploads.


- [ ] Run a live comparison of default cleanup, fast cleanup, and Wispr Flow. Measure key release to first paste with the same audio and target app. Start with the [baseline](BENCHMARKS.md).
- [ ] Collect at least 30 paired trials per clip length across multiple sessions. Separate cold starts from warm runs. Compare median and p95 latency, failed pastes, and transcription accuracy.
- [ ] Aim for a short-sentence median below 500 ms and beat Wispr Flow at both median and p95 without losing accuracy. Report losses and timeouts alongside wins.
- [ ] Check fast cleanup against fillers, false starts, names, numbers, and longer speech before considering it as a default.
- [ ] Profile longer sessions. Test moving more audio processing into capture. Keep the microphone callback responsive and preserve silence detection.

## Programming vocabulary

- [ ] Add an editable vocabulary with preferred spelling and optional spoken aliases, such as “whisper flow” → “Wispr Flow”, “type script” → “TypeScript”, and “git hub” → “GitHub”. Allow users to disable ambiguous aliases.
- [ ] Compare plain transcription with a short [Groq Whisper prompt](https://console.groq.com/docs/speech-to-text) containing selected terms in context. Keep private project terms local unless the user opts into sending them.
- [ ] Apply exact, whole-phrase aliases locally after both fast and full cleanup, including the raw fallback. Prefer the longest match. Preserve capitalization and punctuation in identifiers such as `useState`, `Cargo.toml`, and `C++`.
- [ ] Score exact spelling, false replacements in ordinary speech, and release-to-paste latency on the same clips. Include “whisper quietly” and “go home” as negative examples.

## Reliability

- [ ] Manually verify repeated dictations after replacing the macOS keyboard-layout lookup with the physical V key. Check paste on alternate keyboard layouts.
- [ ] Restore non-text clipboard content and handle an initially empty clipboard.
- [ ] Verify a five-minute live recording through to paste, including the last sentence.
- [ ] Validate Windows capture, hotkey, paste, media control, tray, and release packaging on Windows.

## Done

- [x] Start microphone capture on key-down and discard short taps locally. The user confirmed the first-word fix with immediate speech.
- [x] Add one-click settings, live status, retry, model menus, autosave, and collapsible audio controls.
- [x] Add selectable recording sounds and previews. Default to Purr and Frog.
- [x] Fall back to the original transcript when cleanup returns empty or unrelated text.

- [x] Anchor the macOS settings popover to the menu bar flower and simplify the header to Kiku.
- [x] Record idle resources, UI response, cloud timings, and the first paired live dictation test in [BENCHMARKS.md](BENCHMARKS.md).
- [x] Apply the chrysanthemum to the README, macOS app, Settings, and status icon.
- [x] Add a floating timer and a setting to hide it.
- [x] Preserve the last second of five-minute synthetic captures at 16, 44.1, and 48 kHz.
- [x] Add opt-in fast cleanup and compare its output with full cleanup on a synthetic sentence.
