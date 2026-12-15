#[macro_use]
pub mod log;

pub mod app;
pub mod capture;
pub mod config;
pub mod credit;
pub mod debug;
pub mod gui;
pub mod input;
pub mod net;
pub mod notify;
pub mod os;
pub mod pixels;
pub mod remote;
pub mod screens;
pub mod stop;
pub mod vision;
pub mod window;

#[macro_export]
macro_rules! app_version {
    () => {
        match option_env!("APP_VERSION") {
            Some(v) => v,
            None => env!("CARGO_PKG_VERSION"),
        }
    };
}
