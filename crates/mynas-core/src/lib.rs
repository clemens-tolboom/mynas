//! Shared backup functionality for mynas.

#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod ffi;

pub mod config;
pub mod plan;
pub mod sources;

use serde_json::Value;
use std::ffi::CString;
use std::fmt;

/// Version of this library, independent of the calling application.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Upstream release selected for the native build.
pub const LIBRCLONE_PIN: &str = include_str!("../librclone.version").trim_ascii();

/// One process-wide librclone session. Drop it after the last RPC.
pub struct Rclone(ffi::Session);

#[derive(Debug)]
pub enum Error {
    AlreadyInitialized,
    InvalidMethod,
    Rpc {
        method: String,
        status: i32,
    },
    MissingOutput {
        method: String,
        status: i32,
    },
    InvalidJson {
        method: String,
        status: i32,
        source: serde_json::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInitialized => write!(f, "librclone was already initialized"),
            Self::InvalidMethod => write!(f, "RPC method contains a null byte"),
            Self::Rpc { method, status } => write!(f, "{method} failed (status {status})"),
            Self::MissingOutput { method, status } => {
                write!(f, "{method} returned no output (status {status})")
            }
            Self::InvalidJson { method, status, .. } => {
                write!(f, "{method} returned invalid JSON (status {status})")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidJson { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl Rclone {
    /// Only the first session can be created, even after it has been dropped.
    pub fn initialize() -> Result<Self, Error> {
        ffi::Session::initialize()
            .map(Self)
            .ok_or(Error::AlreadyInitialized)
    }

    /// Call a synchronous rclone method with JSON parameters.
    pub fn rpc(&mut self, method: &str, params: &Value) -> Result<Value, Error> {
        let name = CString::new(method).map_err(|_| Error::InvalidMethod)?;
        // JSON escapes embedded NULs, including those in object keys.
        let input = CString::new(params.to_string()).expect("JSON contains no literal NUL");
        let (status, output) = self.0.call(&name, &input);
        decode(method, status, output)
    }
}

fn decode(method: &str, status: i32, output: Option<Vec<u8>>) -> Result<Value, Error> {
    if status != 200 {
        return Err(Error::Rpc {
            method: method.into(),
            status,
        });
    }
    let bytes = output.ok_or_else(|| Error::MissingOutput {
        method: method.into(),
        status,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| Error::InvalidJson {
        method: method.into(),
        status,
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_takes_precedence_over_the_response_body() {
        let error = decode("operations/list", 500, Some(b"secret".to_vec())).unwrap_err();
        assert_eq!(error.to_string(), "operations/list failed (status 500)");
        assert!(matches!(
            decode("test", 404, None),
            Err(Error::Rpc { status: 404, .. })
        ));
    }

    #[test]
    fn missing_and_malformed_outputs_are_distinct() {
        assert!(matches!(
            decode("test", 200, None),
            Err(Error::MissingOutput { .. })
        ));
        assert!(matches!(
            decode("test", 200, Some(vec![0xff])),
            Err(Error::InvalidJson { .. })
        ));
    }
}
