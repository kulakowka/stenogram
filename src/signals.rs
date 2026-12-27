//! Ctrl-C and `kill` while a message is on its way.
//!
//! Anywhere else they simply end the program. During sending that would leave the
//! message in TDLib's queue, and it would go out at some later start.

use std::sync::atomic::{AtomicBool, Ordering};

static ARRIVED: AtomicBool = AtomicBool::new(false);
const SIGNALS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

extern "C" fn note(_: libc::c_int) {
    ARRIVED.store(true, Ordering::Relaxed);
}

/// Whether a signal has arrived since the last call.
pub fn take() -> bool {
    ARRIVED.swap(false, Ordering::Relaxed)
}

/// Holds signals back while it exists.
pub struct Deferred;

impl Deferred {
    pub fn start() -> Self {
        set(note as *const () as libc::sighandler_t);
        Self
    }
}

impl Drop for Deferred {
    fn drop(&mut self) {
        set(libc::SIG_DFL);
    }
}

fn set(handler: libc::sighandler_t) {
    for signal in SIGNALS {
        // SAFETY: the handler only stores to an atomic, which is allowed in a signal handler.
        unsafe { libc::signal(signal, handler) };
    }
}
