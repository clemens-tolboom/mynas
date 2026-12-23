//! Mirrors the C declarations generated from librclone/librclone.go.
//! Link at build time so the Go runtime stays loaded until process exit.

use std::ffi::{CStr, c_char, c_int};
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct RcloneRPCResult {
    output: *mut c_char,
    status: c_int,
}

unsafe extern "C" {
    fn RcloneInitialize();
    fn RcloneFinalize();
    fn RcloneRPC(method: *mut c_char, input: *mut c_char) -> RcloneRPCResult;
    fn RcloneFreeString(output: *mut c_char);
}

pub(super) struct Session(());

impl Session {
    pub(super) fn initialize() -> Option<Self> {
        static STARTED: AtomicBool = AtomicBool::new(false);
        if STARTED.swap(true, Ordering::Relaxed) {
            return None;
        }
        // SAFETY: Only one caller can obtain a session for this process.
        unsafe { RcloneInitialize() };
        Some(Self(()))
    }

    pub(super) fn call(&mut self, method: &CStr, input: &CStr) -> (i32, Option<Vec<u8>>) {
        // SAFETY: Both strings outlive the call. The pinned Go wrapper uses
        // C.GoString to copy them and neither mutates nor retains the pointers.
        let result = unsafe { RcloneRPC(method.as_ptr().cast_mut(), input.as_ptr().cast_mut()) };
        if result.output.is_null() {
            return (result.status, None);
        }
        // SAFETY: A non-null result is a fresh NUL-terminated C.CString.
        // Copy it and release it exactly once before interpreting any status.
        let bytes = unsafe {
            let bytes = CStr::from_ptr(result.output).to_bytes().to_vec();
            RcloneFreeString(result.output);
            bytes
        };
        (result.status, Some(bytes))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: The unique session cannot be dropped during a borrowed call.
        unsafe { RcloneFinalize() };
    }
}
