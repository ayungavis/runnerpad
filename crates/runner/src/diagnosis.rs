use std::path::Path;

use serde::Serialize;

use crate::{Fix, GitHubError, GitHubStatus, RepoName, RunnerReport, ServiceState};

const LOW_SPACE_BYTES: u64 = 10_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub level: Level,
    pub message: String,
    pub fix: Option<String>,
    pub commands: Vec<String>,
    pub ask_user_first: bool,
}

impl Check {
    #[must_use]
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            level: Level::Ok,
            message: message.into(),
            fix: None,
            commands: Vec::new(),
            ask_user_first: false,
        }
    }

    #[must_use]
    pub fn warn(message: impl Into<String>, fix: impl Into<Fix>) -> Self {
        Self::problem(Level::Warn, message.into(), fix.into())
    }

    #[must_use]
    pub fn fail(message: impl Into<String>, fix: impl Into<Fix>) -> Self {
        Self::problem(Level::Fail, message.into(), fix.into())
    }

    fn problem(level: Level, message: String, fix: Fix) -> Self {
        Self {
            level,
            message,
            fix: Some(fix.text),
            commands: fix.commands,
            ask_user_first: fix.ask_user_first,
        }
    }
}

#[must_use]
pub fn check_space(available_bytes: u64) -> Check {
    let space = format!("{} GB of disk space free", available_bytes / 1_000_000_000);
    if available_bytes >= LOW_SPACE_BYTES {
        Check::ok(space)
    } else {
        Check::warn(
            format!("only {space}"),
            Fix::text("free up space; see each runner's size with: runnerpad list").after_asking(),
        )
    }
}

#[must_use]
pub fn check_libraries(installed: &str, library_script: &Path) -> Check {
    let has = |name: &str| installed.contains(name);
    let has_openssl = has("libssl.so.3") || has("libssl.so.1.1");
    if has("libssl.so.4") && !has_openssl {
        Check::fail(
            "GitHub's runner app does not work with OpenSSL 4 yet",
            "use a system with OpenSSL 3, such as Ubuntu, Debian or Fedora 44",
        )
    } else if has_openssl && has("libicuuc.so") {
        Check::ok("system libraries found")
    } else {
        Check::fail(
            "GitHub's runner app needs system libraries that are missing",
            install_libraries(library_script),
        )
    }
}

fn install_libraries(library_script: &Path) -> Fix {
    let install = format!("sudo '{}'", library_script.display());
    Fix::text(format!("runnerpad update, then: {install}"))
        .with_commands(["runnerpad update".to_owned(), install])
        .after_asking()
}

fn keep_awake(command: &str) -> Fix {
    Fix::text(format!("to keep it awake while plugged in: {command}"))
        .with_commands([command.to_owned()])
        .after_asking()
}

#[must_use]
pub fn check_sleep(power_settings: &str) -> Option<Check> {
    let sleeps = power_settings
        .lines()
        .skip_while(|line| line.trim() != "AC Power:")
        .skip(1)
        .take_while(|line| !line.ends_with(':'))
        .filter_map(|line| line.trim().strip_prefix("sleep "))
        .any(|minutes| minutes.trim() != "0");
    sleeps.then(|| {
        Check::warn(
            "this Mac sleeps when idle, so its runners go offline",
            keep_awake("sudo pmset -c sleep 0"),
        )
    })
}

#[must_use]
pub fn check_windows_sleep(power_settings: &str) -> Option<Check> {
    let numbers: Vec<_> = power_settings
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("0x"))
        .filter_map(|number| u32::from_str_radix(number, 16).ok())
        .collect();
    let [.., plugged_in, _battery] = numbers[..] else {
        return None;
    };
    (plugged_in != 0).then(|| {
        Check::warn(
            "this PC sleeps when idle, so its runners go offline",
            keep_awake("powercfg /change standby-timeout-ac 0"),
        )
    })
}

#[must_use]
pub fn check_visibility(repo: &RepoName, is_private: bool) -> Option<Check> {
    (!is_private).then(|| {
        Check::warn(
            format!(
                "{repo} is public, so a stranger's pull request could run code on this machine"
            ),
            Fix::text(format!("make {repo} private, or remove its runners")).after_asking(),
        )
    })
}

#[must_use]
pub fn check_runner(report: &RunnerReport) -> Check {
    let runner = report.runner.title();
    let arguments = report.runner.arguments();
    match (report.status, report.service, &report.error) {
        (GitHubStatus::Online, ..) => Check::ok(format!("{runner} is online")),
        (_, _, Some(error @ GitHubError::Unauthorized)) => Check::fail(
            format!("GitHub rejected the login while reading {runner}"),
            error.fix(),
        ),
        (GitHubStatus::NotRegistered | GitHubStatus::NotConfigured, ..) => Check::fail(
            format!("{runner} is not registered on GitHub"),
            report.runner.register_again(),
        ),
        (_, _, Some(error)) if *error != GitHubError::NoAccess => {
            Check::fail(format!("{runner} could not be read: {error}"), error.fix())
        }
        (GitHubStatus::Unknown, ..) => {
            let remove = format!("runnerpad remove {arguments} --local");
            Check::fail(
                format!("{runner} could not be read on GitHub"),
                Fix::text(format!(
                    "check your admin access; if the repo is gone: {remove}"
                ))
                .with_commands([remove])
                .after_asking(),
            )
        }
        (GitHubStatus::Offline, ServiceState::Running, _) => Check::fail(
            format!("{runner} is running but GitHub sees it offline"),
            format!(
                "if this machine just woke up, wait two minutes and try again; \
                 otherwise check your connection, then the newest log in {}",
                report.runner.folder.join("_diag").display()
            ),
        ),
        (GitHubStatus::Offline, service, _) => Check::fail(
            format!(
                "{runner} is offline and its service is {}",
                service.as_str()
            ),
            Fix::run(format!("runnerpad start {arguments}")),
        ),
    }
}

#[must_use]
pub fn check_restart(report: &RunnerReport, never_restarts: bool) -> Option<Check> {
    let can_update = matches!(report.status, GitHubStatus::Online | GitHubStatus::Offline)
        && report.service != ServiceState::NotInstalled;
    (never_restarts && can_update).then(|| {
        Check::warn(
            format!(
                "{} does not restart by itself when it shuts down",
                report.runner.title()
            ),
            Fix::run(format!("runnerpad up {}", report.runner.repo)),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_when_disk_space_is_low() {
        assert_eq!(check_space(10_000_000_000).level, Level::Ok);
        let low = check_space(9_999_999_999);
        assert_eq!(low.level, Level::Warn);
        assert_eq!(low.message, "only 9 GB of disk space free");
        assert!(low.fix.unwrap().contains("runnerpad list"));
    }

    const POWERCFG: &str = "GUID: 29f6c1db (Energie sparen nach)\n\
        Minimum: 0x00000000\n Maximum: 0xffffffff\n Abstand: 0x00000001\n\
        Wechselstrom: 0xAC\n Gleichstrom: 0xDC\n\n";

    fn check_pc(plugged_in: &str, battery: &str) -> Option<Check> {
        check_windows_sleep(
            &POWERCFG
                .replace("0xAC", plugged_in)
                .replace("0xDC", battery),
        )
    }

    #[test]
    fn warns_when_a_pc_sleeps_while_plugged_in() {
        let check = check_pc("0x00000708", "0x00000000").unwrap();
        assert_eq!(check.level, Level::Warn);
        assert_eq!(
            check.fix.unwrap(),
            "to keep it awake while plugged in: powercfg /change standby-timeout-ac 0"
        );
    }

    #[test]
    fn accepts_a_pc_that_only_sleeps_on_battery_or_gives_no_answer() {
        assert_eq!(check_pc("0x00000000", "0x00000708"), None);
        assert_eq!(check_windows_sleep(""), None);
        assert_eq!(check_windows_sleep("0x00000708"), None);
    }
}
