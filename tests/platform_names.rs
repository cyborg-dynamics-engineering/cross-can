//! Both spellings must refer to exactly the same type, with a warning only on the old name.
#![deny(unfulfilled_lint_expectations)]

#[cfg(target_os = "macos")]
#[test]
fn mac_alias() {
    #[expect(deprecated)]
    let _: fn(crosscan::mac_can::MacCan) -> crosscan::CyderCanMac = std::convert::identity;
}

#[cfg(windows)]
#[test]
fn windows_alias() {
    #[expect(deprecated)]
    let _: fn(crosscan::win_can::WindowsCan) -> crosscan::CyderCanWindows = std::convert::identity;
}

#[cfg(target_os = "linux")]
#[test]
fn linux_alias() {
    #[expect(deprecated)]
    let _: fn(crosscan::lin_can::LinuxCan) -> crosscan::CyderCanLinux = std::convert::identity;
}
