//! Shared backup functionality for mynas.

#![deny(unsafe_code)]

#[cfg(feature = "librclone")]
#[allow(unsafe_code)]
mod ffi;

#[cfg(feature = "librclone")]
mod backup;
#[cfg(feature = "librclone")]
mod rclone;
#[cfg(feature = "librclone")]
pub mod run;
#[cfg(feature = "librclone")]
pub use rclone::{Error, Rclone};

pub mod config;
pub mod doctor;
pub mod event;
pub mod installation;
mod logging;
pub mod plan;
pub mod release;
pub mod retention;
pub mod schedule;
pub mod sources;
pub mod summary;

/// Version of this library, independent of the calling application.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Upstream release selected for the native build.
pub const LIBRCLONE_PIN: &str = include_str!("../librclone.version").trim_ascii();

#[cfg(all(test, feature = "librclone"))]
mod librclone_tests;
