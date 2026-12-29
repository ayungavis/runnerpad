#[must_use]
pub fn is_root() -> bool {
    user_id() == Some(0)
}

#[cfg(target_os = "linux")]
pub(crate) fn user_id() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .ok()
        .map(|process| process.uid())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn user_id() -> Option<u32> {
    None
}
