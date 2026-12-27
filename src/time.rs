//! Local time, by the system's own rules.

use std::mem::MaybeUninit;

fn broken_down(timestamp: i64) -> Option<libc::tm> {
    let time = libc::time_t::try_from(timestamp).ok()?;
    let mut tm = MaybeUninit::uninit();
    // SAFETY: both pointers are valid, and `tm` is read only if the call succeeded.
    unsafe {
        let result = libc::localtime_r(&time, tm.as_mut_ptr());
        (!result.is_null()).then(|| tm.assume_init())
    }
}

/// `2026-12-27 12:30`
pub fn local(timestamp: i64) -> String {
    broken_down(timestamp).map_or_else(
        || timestamp.to_string(),
        |t| {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                t.tm_year + 1900,
                t.tm_mon + 1,
                t.tm_mday,
                t.tm_hour,
                t.tm_min
            )
        },
    )
}

/// `2026-12-27T12:30:05+04:00`
pub fn iso(timestamp: i64) -> String {
    broken_down(timestamp).map_or_else(
        || timestamp.to_string(),
        |t| {
            let offset = t.tm_gmtoff / 60;
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}",
                t.tm_year + 1900,
                t.tm_mon + 1,
                t.tm_mday,
                t.tm_hour,
                t.tm_min,
                t.tm_sec,
                if offset < 0 { '-' } else { '+' },
                offset.abs() / 60,
                offset.abs() % 60
            )
        },
    )
}
