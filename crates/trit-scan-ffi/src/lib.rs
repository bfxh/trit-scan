//! C ABI: JSON world + optional JSON config in, JSON report out.
//!
//! The returned string is owned by the caller and must be released with
//! [`trit_scan_free_string`]. All panics are caught at the ABI boundary.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};
use trit_scan_core::{ScanConfig, WorldSnapshot, scan};

static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");

#[unsafe(no_mangle)]
pub extern "C" fn trit_scan_version() -> *const c_char {
    VERSION.as_ptr() as *const c_char
}

/// # Safety
/// `world_json` must be a valid NUL-terminated UTF-8 C string. `config_json`
/// may be NULL. The returned pointer must be freed with
/// `trit_scan_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn trit_scan_run(
    world_json: *const c_char,
    config_json: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if world_json.is_null() {
            return error_json("world_json is null");
        }
        // SAFETY: the caller guarantees a NUL-terminated C string.
        let world_text = match unsafe { CStr::from_ptr(world_json) }.to_str() {
            Ok(text) => text,
            Err(error) => return error_json(format!("world_json is not UTF-8: {error}")),
        };
        let world: WorldSnapshot = match serde_json::from_str(world_text) {
            Ok(world) => world,
            Err(error) => return error_json(format!("world JSON parse error: {error}")),
        };

        let config = if config_json.is_null() {
            ScanConfig::default()
        } else {
            // SAFETY: the caller guarantees a NUL-terminated C string.
            let config_text = match unsafe { CStr::from_ptr(config_json) }.to_str() {
                Ok(text) => text,
                Err(error) => return error_json(format!("config_json is not UTF-8: {error}")),
            };
            match serde_json::from_str(config_text) {
                Ok(config) => config,
                Err(error) => return error_json(format!("config JSON parse error: {error}")),
            }
        };

        let report = scan(&world, &config);
        match serde_json::to_string(&report) {
            Ok(json) => json,
            Err(error) => error_json(format!("report serialization error: {error}")),
        }
    }));

    let text = result.unwrap_or_else(|_| error_json("panic in trit_scan_run"));
    match CString::new(text) {
        Ok(value) => value.into_raw(),
        Err(_) => CString::new("{\"error\":\"NUL in report\"}")
            .expect("static JSON has no NUL")
            .into_raw(),
    }
}

/// # Safety
/// `ptr` must be a pointer returned by `trit_scan_run` that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn trit_scan_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        // SAFETY: the pointer came from CString::into_raw in this module.
        drop(unsafe { CString::from_raw(ptr) });
    }
}

fn error_json(message: impl Into<String>) -> String {
    serde_json::json!({ "error": message.into() }).to_string()
}
