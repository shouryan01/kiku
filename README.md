<p align="center">
  <img src="./assets/kiku-logo.png" alt="Kiku app icon, a pink chrysanthemum with the character 聴" width="152" height="152">
</p>
<h1 align="center">Kiku</h1>
<p align="center"><strong>Hold a key. Say it. Release to paste.</strong></p>
<p align="center">
  <a href="#get-started-on-macos">Get started</a> ·
  <a href="#make-it-yours">Settings</a> ·
  <a href="BENCHMARKS.md">Benchmarks</a> ·
  <a href="TASKS.md">Roadmap</a>
</p>

Kiku is a small Rust dictation app that lives in your menu bar. Hold **Right Option** while you speak. Kiku pauses supported music, cleans up your speech, and pastes the result wherever your cursor is. It resumes playback only if it paused it.

<p align="center">
  <img src="assets/listening.png" width="164" alt="Pink waveform and elapsed recording time">
  &nbsp;&nbsp;
  <img src="assets/transcribing.png" width="164" alt="The floating pill switches to Transcribing">
</p>

## Get started on macOS

You’ll need [Rust](https://rustup.rs/) with Cargo and a [Groq API key](https://console.groq.com/keys).

1. Clone the repository and create your local configuration.

   ```sh
   git clone https://github.com/shouryan01/kiku.git
   cd kiku
   cargo run -- init-config
   cargo run -- config-path
   ```

2. In the file at the printed path, set `groq_api_key` above the first TOML section. Keep it private. For terminal launches, you can instead set `GROQ_API_KEY` in your shell. An environment key takes precedence.
3. Run `cargo run --release -- run`. Grant **Input Monitoring**, **Accessibility**, and **Microphone** access to the app or terminal you launch from. Restart after changing permissions.
4. Focus a text field, hold **Right Option**, and start speaking as you press it. Release to paste. Kiku starts opening the microphone on key-down. The waveform and start sound confirm a 250 ms hold. Shorter taps discard the audio locally without uploading it or pausing playback.

To build a Finder app with the chrysanthemum icon, run `cargo build --release` and then `scripts/package-macos.sh`. Open `target/release/Kiku.app`. The local build is ad hoc signed. Use the config file for a Finder launch.

## Make it yours

Click the <img src="assets/kiku-tray.png" alt="Kiku chrysanthemum" width="22" height="22"> in the menu bar once to open settings. The light beside **Kiku** is green when ready, yellow while recording or processing, and red when something goes wrong. The label tells you which state Kiku is in.

| Preference | What it changes |
| --- | --- |
| Hold to dictate | Choose a modifier key or F13–F20. |
| Show floating status pill | Hide the timer without hiding the menu bar icon. |
| Play recording sounds | By default, Purr plays when recording starts and Frog plays when it stops. On by default. |
| Fast cleanup for short sentences | Opt in to skipping the second cloud request for simple, already punctuated sentences. This can miss subtle corrections. |
| Advanced → Start sound / Stop sound | Select a macOS sound, **None**, or **Choose audio file…** for each cue. Selections preview even when recording sounds are off. Keep custom files in place because Kiku stores their paths. |
| Advanced → Audio controls | Toggle resampling, noise reduction, silence trimming, and compression. |
| Transcription and text cleanup | Choose a Groq model from each dropdown or replace your key. A blank key field preserves the saved key. |

Changes save automatically. Finish editing the API key by pressing Return or leaving the field. Sound and pill preferences apply immediately. Restart Kiku for other changes. On Windows, the default key is **Right Alt** and preferences live in `%APPDATA%\kiku\config.toml`. The native settings window and pill are macOS features. Windows still needs a full live validation pass.

## What happens to your speech

Kiku keeps microphone audio in memory. At the default 16 kHz mono setting, five minutes of capture use 9.6 MB of PCM storage. When silence detection finds no speech, Kiku stops locally.

After you release the key, Kiku sends the audio to Groq Whisper (`whisper-large-v3-turbo`). By default, it then sends the transcript to GPT-OSS 20B (`openai/gpt-oss-20b`) for punctuation and filler removal. If cleanup fails, returns an empty reply, or introduces too many unfamiliar words, Kiku pastes the original transcript. Kiku restores previous clipboard text after pasting. Non-text clipboard formats can be lost.

If transcription fails, look for the blue badge and choose **Retry Last Dictation** before recording again. The retry buffer lives in memory and disappears when Kiku quits.

## How fast is it?

On one M1 Pro Mac, Kiku used **14.5 MiB** of idle memory. Wispr Flow was quicker to paste the same short sentence, with a median of **536 ms** versus **690 ms** for Kiku in default mode. Each app matched the sentence three times. [Read the trial data, limits, and follow-up experiments](BENCHMARKS.md).

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

To exercise both cloud calls with a synthetic audio file, run `cargo run --release -- smoke path/to/sample.wav`. This prints the transcript instead of pasting it. See [design decisions](DESIGN.md) and [pending work](TASKS.md).
