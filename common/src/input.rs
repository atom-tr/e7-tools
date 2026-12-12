#[cfg_attr(windows, path = "sys/windows/input.rs")]
#[cfg_attr(target_os = "macos", path = "sys/macos/input.rs")]
mod imp;

pub use imp::Input;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum InputMode {
    /// PostMessage to the emulator window: mouse stays free, window can be covered.
    Background,
    /// Real cursor via SendInput: window must be visible, mouse is busy.
    Foreground,
}
