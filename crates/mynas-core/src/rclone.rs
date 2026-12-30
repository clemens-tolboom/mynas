use crate::ffi;
use serde_json::Value;
use std::ffi::CString;
use std::fmt;

/// One process-wide librclone session. Drop it after the last RPC.
pub struct Rclone(ffi::Session);

#[derive(Debug)]
pub enum Error {
    AlreadyInitialized,
    InvalidConfigPath,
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
            Self::InvalidConfigPath => write!(f, "RCLONE_CONFIG must be valid UTF-8"),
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
        let mut session = ffi::Session::initialize()
            .map(Self)
            .ok_or(Error::AlreadyInitialized)?;
        // librclone skips rclone's command-line flag setup. Apply the explicit
        // config before the first remote lookup, including /dev/null in tests.
        if let Some(path) = std::env::var_os("RCLONE_CONFIG") {
            let path = path.to_str().ok_or(Error::InvalidConfigPath)?;
            session.rpc("config/setpath", &serde_json::json!({"path": path}))?;
        }
        Ok(session)
    }

    pub fn version(&mut self) -> Result<String, Box<dyn std::error::Error>> {
        let info = self.rpc("core/version", &serde_json::json!({}))?;
        Ok(info["version"]
            .as_str()
            .ok_or("core/version returned no version string")?
            .to_owned())
    }

    /// Call a synchronous rclone method with JSON parameters.
    pub(crate) fn rpc(&mut self, method: &str, params: &Value) -> Result<Value, Error> {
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
