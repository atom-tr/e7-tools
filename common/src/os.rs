#[cfg_attr(windows, path = "sys/windows/os.rs")]
#[cfg_attr(target_os = "macos", path = "sys/macos/os.rs")]
mod imp;

pub use imp::*;
