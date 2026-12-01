use std::ffi::{CStr, CString};
use trit_scan_ffi::{trit_scan_free_string, trit_scan_run, trit_scan_version};

fn call(world: &str, config: *const std::os::raw::c_char) -> serde_json::Value {
    let world = CString::new(world).expect("world");
    let ptr = unsafe { trit_scan_run(world.as_ptr(), config) };
    assert!(!ptr.is_null());
    let text = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .expect("utf8")
        .to_owned();
    unsafe { trit_scan_free_string(ptr) };
    serde_json::from_str(&text).expect("json")
}

#[test]
fn version_is_non_empty() {
    let ptr = trit_scan_version();
    assert!(!ptr.is_null());
    let text = unsafe { CStr::from_ptr(ptr) }.to_str().expect("utf8");
    assert!(!text.is_empty());
}

#[test]
fn run_returns_report_and_error() {
    let world = r#"{
      "adapter":"ffi",
      "tick":0,
      "colliders":[],
      "trajectories":[]
    }"#;
    let report = call(world, std::ptr::null());
    assert_eq!(report["verdict"], "Pass");

    let error = call("{not json", std::ptr::null());
    assert!(error.get("error").is_some());
}
