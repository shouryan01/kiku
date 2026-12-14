# Kiku

Kiku is a Rust dictation app for macOS and Windows. Keep session logic in the Rust core and platform-specific behavior in thin native adapters. Avoid WebView runtimes to keep idle memory low.

## Work tracking

Track work in [TASKS.md](TASKS.md). Add agreed tasks as checkboxes. Check them off after verification.

Read [DESIGN.md](DESIGN.md) before changing the UI. Update it when visual or interaction decisions change.

## Repository skills

The project uses two skills from [shouryan01/skills](https://github.com/shouryan01/skills/tree/main/skills).

- [grill-me](.agents/skills/grill-me/SKILL.md) helps clarify a plan and challenge assumptions.
- [prototype](.agents/skills/prototype/SKILL.md) helps test a design or implementation idea.

## Verification

Run `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --all-targets` for Rust changes. Test platform-specific interactions on the affected OS and report any unverified behavior.

Keep API keys, recordings, and transcripts out of commits and logs. Use synthetic audio for cloud smoke tests.

## Git, PRs & CI Conventions

- **Commits**: Short, capitalized, present affirmative voice (e.g., `Add core dictation session`, `Update CI actions to Node 24`).
- **PRs**: Capitalize the PR title. Keep the summary simple, clear, and close to ASD-STE100 (short sentences, plain words). Do not include `Evidence` or `Merge Danger` sections.
- **GitHub Actions**: Use Node 24-compatible action versions (`actions/checkout@v7`, `actions/upload-artifact@v7`, `actions/download-artifact@v8`).
