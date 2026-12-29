use std::process::Command;

#[must_use]
pub fn power_settings() -> Option<String> {
    let output = Command::new("pmset").args(["-g", "custom"]).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}
