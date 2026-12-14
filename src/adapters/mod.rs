pub mod activation_key;
pub mod audio_cpal;
pub mod media_controller;
pub mod text_injector;
pub mod tray;

#[cfg(target_os = "macos")]
mod settings;

#[cfg(target_os = "macos")]
mod pill;

#[cfg(target_os = "macos")]
mod sounds;
