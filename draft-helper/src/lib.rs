pub mod advisor;
pub mod art;
pub mod cli;
pub mod config;
pub mod gui;
pub mod heroes;
pub mod matches;
pub mod model;
pub mod vision;
pub mod watch;

pub(crate) fn http() -> e7_common::net::Http {
    e7_common::net::Http::new(concat!("e7-draft-helper/", env!("CARGO_PKG_VERSION")))
}
