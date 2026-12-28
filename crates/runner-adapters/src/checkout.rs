use std::process::Command;

use runner::RepoName;

#[must_use]
pub fn current_repo() -> Option<RepoName> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    RepoName::from_remote(String::from_utf8_lossy(&output.stdout).trim()).ok()
}
