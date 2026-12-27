//! The four functions of TDLib's JSON interface that Stenogram uses.
//! Signatures: `td/telegram/td_json_client.h` in TDLib.

use std::ffi::{CStr, CString, c_char, c_double, c_int};
use std::time::Duration;

use super::Transport;

unsafe extern "C" {
    fn td_create_client_id() -> c_int;
    fn td_send(client_id: c_int, request: *const c_char);
    fn td_receive(timeout: c_double) -> *const c_char;
    fn td_execute(request: *const c_char) -> *const c_char;
}

/// The process-wide TDLib instance. Create it once: `td_receive` must never be
/// called from two threads, and Stenogram only ever uses it from one.
pub struct TdJson {
    client_id: c_int,
    // Raw pointers are neither Send nor Sync, which keeps this on one thread.
    _single_thread: std::marker::PhantomData<*const ()>,
}

impl TdJson {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // TDLib logs can contain message text and phone numbers, so there are none.
        for request in [
            c"{\"@type\":\"setLogStream\",\"log_stream\":{\"@type\":\"logStreamEmpty\"}}",
            c"{\"@type\":\"setLogVerbosityLevel\",\"new_verbosity_level\":0}",
        ] {
            // SAFETY: the request is a valid NUL-terminated string. The answer is ignored.
            unsafe { td_execute(request.as_ptr()) };
        }
        // SAFETY: no preconditions.
        let client_id = unsafe { td_create_client_id() };
        Self { client_id, _single_thread: std::marker::PhantomData }
    }
}

impl Transport for TdJson {
    fn send(&mut self, request: &str) {
        let request = CString::new(request).expect("serde_json escapes NUL");
        // SAFETY: a live client id and a valid NUL-terminated string, which TDLib copies.
        unsafe { td_send(self.client_id, request.as_ptr()) };
    }

    fn receive(&mut self, timeout: Duration) -> Option<String> {
        // SAFETY: only this thread calls td_receive (see TdJson). The pointer is valid
        // until the next call, and the text is copied before that.
        unsafe {
            let event = td_receive(timeout.as_secs_f64());
            (!event.is_null()).then(|| CStr::from_ptr(event).to_string_lossy().into_owned())
        }
    }
}
