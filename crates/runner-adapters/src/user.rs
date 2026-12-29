#[must_use]
pub fn is_root() -> bool {
    user_id() == Some(0)
}

#[must_use]
pub fn linger_command() -> String {
    let user = user_id().map_or_else(|| "$(whoami)".to_owned(), |user| user.to_string());
    format!("sudo loginctl enable-linger {user}")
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
