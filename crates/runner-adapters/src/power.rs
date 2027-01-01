use std::process::Command;

const PROGRAM: &str = if cfg!(windows) { "powercfg" } else { "pmset" };
const ARGUMENTS: &[&str] = if cfg!(windows) {
    &["/query", "SCHEME_CURRENT", "SUB_SLEEP", "STANDBYIDLE"]
} else {
    &["-g", "custom"]
};

#[must_use]
pub fn power_settings() -> Option<String> {
    let output = Command::new(PROGRAM).args(ARGUMENTS).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}
