mod support;

use serde_json::Value;
use support::{Machine, Outcome, outcome, runner_entry, runners_path};

fn assert_healthy(outcome: &Outcome) {
    assert_eq!(outcome.code, Some(0), "{}", outcome.stdout);
}

fn assert_problem(outcome: &Outcome, message: &str, fix: &str) {
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    let lines: Vec<_> = outcome.stdout.lines().collect();
    let fix_line = lines
        .iter()
        .position(|line| *line == format!("FAIL  {message}"))
        .and_then(|line| lines.get(line + 1));
    assert!(
        fix_line.is_some_and(|line| line.starts_with(&format!("      fix: {fix}"))),
        "{}",
        outcome.stdout
    );
}

#[test]
fn passes_without_runners() {
    let outcome = Machine::new().run(&["doctor"]);
    assert_healthy(&outcome);
    assert!(outcome.stdout.contains("ok    supported "));
    assert!(outcome.stdout.contains("no runners yet"));
    assert!(outcome.stdout.contains(" GB of disk space free"));
}

#[test]
fn passes_when_a_runner_is_online() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    let outcome = machine.run(&["doctor"]);
    assert_healthy(&outcome);
    assert!(outcome.stdout.contains("ok    me/App is online"));
    assert!(!outcome.stdout.contains("warn  me/App"));
}

#[test]
fn warns_about_a_public_repo_without_failing() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", false, &runner_entry("mac-app", "online"));
    let outcome = machine.run(&["doctor"]);
    assert_healthy(&outcome);
    assert!(outcome.stdout.contains("warn  me/App is public"));
}

#[test]
fn reports_a_lost_registration_and_keeps_checking() {
    let machine = Machine::new();
    machine.install("me__Lost", "mac-lost");
    machine.install("me__Ok", "mac-ok");
    machine.github_repo("me/Lost", true, "");
    machine.github_repo("me/Ok", true, &runner_entry("mac-ok", "online"));
    let outcome = machine.run(&["doctor"]);
    assert_problem(
        &outcome,
        "me/Lost is not registered on GitHub",
        "runnerpad remove me/Lost --local (this deletes its checkouts), then: runnerpad up me/Lost",
    );
    assert!(outcome.stdout.contains("ok    me/Ok is online"));
}

#[test]
fn reports_an_offline_runner_without_a_service() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    assert_problem(
        &machine.run(&["doctor"]),
        "me/App is offline and its service is not_installed",
        "runnerpad start me/App",
    );
}

#[cfg(target_os = "macos")]
#[test]
fn points_to_the_logs_when_a_running_runner_is_offline() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install_service("me__App");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    machine.tool("launchctl", "echo '\"PID\" = 42;'");
    let outcome = machine.run(&["doctor"]);
    assert_problem(
        &outcome,
        "me/App is running but GitHub sees it offline",
        "if this machine just woke up, wait two minutes and try again; \
         otherwise check your connection, then the newest log in ",
    );
    assert!(outcome.stdout.contains("me__App/_diag"));
}

#[cfg(target_os = "macos")]
mod mac_sleep {
    use super::*;

    const WARNING: &str = "warn  this Mac sleeps when idle, so its runners go offline\n      \
                           fix: to keep it awake while plugged in: sudo pmset -c sleep 0\n";

    fn doctor(battery: u8, plugged_in: u8, has_runner: bool) -> Outcome {
        let machine = Machine::new();
        if has_runner {
            machine.install("me__App", "mac-app");
            machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
        }
        machine.tool(
            "pmset",
            &format!(
                "[ \"$*\" = '-g custom' ] || exit 9\n\
                 echo 'Battery Power:'\n\
                 echo ' Sleep On Power Button 1'\n\
                 echo ' sleep                {battery}'\n\
                 echo 'AC Power:'\n\
                 echo ' Sleep On Power Button 1'\n\
                 echo ' displaysleep         10'\n\
                 echo ' sleep                {plugged_in}'\n\
                 echo 'UPS Power:'\n\
                 echo ' sleep                {battery}'"
            ),
        );
        let outcome = machine.run(&["doctor"]);
        assert_eq!(outcome.code, Some(0), "{}", outcome.stdout);
        outcome
    }

    #[test]
    fn warns_when_it_sleeps_while_plugged_in() {
        let outcome = doctor(0, 1, true);
        assert!(outcome.stdout.contains(WARNING), "{}", outcome.stdout);
    }

    #[test]
    fn accepts_sleep_on_battery() {
        assert!(!doctor(1, 0, true).stdout.contains("sleeps"));
    }

    #[test]
    fn does_not_matter_without_runners() {
        assert!(!doctor(1, 1, false).stdout.contains("sleeps"));
    }
}

#[test]
fn names_the_runner_that_needs_fixing() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install("2/me__App", "mac-app-2");
    machine.install("3/me__App", "mac-app-3");
    machine.install("4/me__App", "mac-app-4");
    let runners = [
        runner_entry("mac-app", "offline"),
        runner_entry("mac-app-2", "offline"),
        runner_entry("mac-app-4", "online"),
    ];
    machine.github_repo("me/App", false, &runners.join(","));
    let outcome = machine.run(&["doctor"]);
    assert!(outcome.stdout.contains("ok    me/App #4 is online"));
    assert_problem(
        &outcome,
        "me/App is offline and its service is not_installed",
        "runnerpad start me/App --instance 1",
    );
    assert_problem(
        &outcome,
        "me/App #2 is offline and its service is not_installed",
        "runnerpad start me/App --instance 2",
    );
    assert_problem(
        &outcome,
        "me/App #3 is not registered on GitHub",
        "runnerpad remove me/App --instance 3 --local (this deletes its checkouts), \
         then: runnerpad up me/App --count 4",
    );
    assert_eq!(outcome.stdout.matches("me/App is public").count(), 1);
    assert_eq!(machine.requests("/repos/me/App"), 1);
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 1);
}

#[test]
fn reports_an_unreachable_repo() {
    let machine = Machine::new();
    machine.install("me__Gone", "mac-gone");
    machine.github(&runners_path("me/Gone", 1), 404, "{}");
    assert_problem(
        &machine.run(&["doctor"]),
        "me/Gone could not be read on GitHub",
        "check your admin access; if the repo is gone: runnerpad remove me/Gone --local",
    );
}

#[test]
fn never_suggests_a_removal_while_github_has_a_problem() {
    for (status, message, fix) in [
        (
            503,
            "me/App could not be read: GitHub has a problem (status 503)",
            "try again later",
        ),
        (
            429,
            "me/App could not be read: GitHub's limit for requests is reached",
            "wait a few minutes",
        ),
    ] {
        let machine = Machine::new();
        machine.install("me__App", "mac-app");
        machine.github(&runners_path("me/App", 1), status, "{}");
        let outcome = machine.run(&["doctor"]);
        assert_problem(&outcome, message, fix);
        assert!(!outcome.stdout.contains("remove"), "{}", outcome.stdout);
    }
}

#[test]
fn an_expired_login_is_not_blamed_on_the_repo() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    let outcome = outcome(machine.command(&["doctor"]).env("GH_TOKEN", "expired"));
    assert_problem(
        &outcome,
        "GitHub rejected the login while reading me/App",
        "gh auth login",
    );
    assert!(!outcome.stdout.contains("runnerpad remove"));
}

#[test]
fn explains_a_missing_login() {
    let outcome = outcome(Machine::new().command(&["doctor"]).env_remove("GH_TOKEN"));
    assert_problem(&outcome, "GitHub CLI not found", "install the GitHub CLI");
}

#[test]
fn prints_json_for_agents() {
    let machine = Machine::new();
    machine.install("me__Lost", "mac-lost");
    machine.github_repo("me/Lost", true, "");
    let outcome = machine.run(&["doctor", "--json"]);
    assert_eq!(outcome.code, Some(1));
    let report: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(report["ok"], false);
    let checks = report["checks"].as_array().unwrap();
    let lost = checks.last().unwrap();
    assert_eq!(lost["level"], "fail");
    assert_eq!(lost["message"], "me/Lost is not registered on GitHub");
    assert!(
        lost["fix"]
            .as_str()
            .unwrap()
            .contains("runnerpad up me/Lost")
    );
}

#[cfg(unix)]
#[test]
fn tells_a_logged_out_github_cli_from_a_missing_one() {
    let machine = Machine::new();
    machine.tool("gh", "exit 1");
    let outcome = outcome(machine.command(&["doctor"]).env_remove("GH_TOKEN"));
    assert_problem(
        &outcome,
        "GitHub CLI is not logged in",
        "run: gh auth login",
    );
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use support::services::user_id;

    fn doctor(prepare: impl Fn(&Machine)) -> Outcome {
        let machine = Machine::new();
        machine.install("me__App", "mac-app");
        machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
        prepare(&machine);
        machine.run(&["doctor"])
    }

    #[test]
    fn confirms_a_healthy_system() {
        let outcome = doctor(|_| ());
        assert_eq!(outcome.code, Some(0), "{}", outcome.stdout);
        assert!(outcome.stdout.contains("ok    supported Linux system"));
        assert!(outcome.stdout.contains("ok    systemd is available"));
        assert!(outcome.stdout.contains("ok    system libraries found"));
        assert!(!outcome.stdout.contains("log out"), "{}", outcome.stdout);
    }

    #[test]
    fn reports_a_session_without_systemd() {
        assert_problem(
            &doctor(|machine| machine.tool("systemctl", "exit 1")),
            "this session cannot reach systemd, which keeps the runner going",
            "log in as this user over SSH",
        );
    }

    #[test]
    fn warns_when_runners_stop_at_logout() {
        let outcome = doctor(|machine| machine.tool("loginctl", "echo Linger=no"));
        assert_eq!(outcome.code, Some(0), "{}", outcome.stdout);
        assert!(
            outcome
                .stdout
                .contains("warn  runners stop when you log out")
        );
        let fix = format!("fix: sudo loginctl enable-linger {}", user_id());
        assert!(outcome.stdout.contains(&fix), "{}", outcome.stdout);
    }

    #[test]
    fn never_changes_linger_itself() {
        let machine = Machine::new();
        machine.install("me__App", "mac-app");
        let script = "[ \"$1\" = show-user ] && echo Linger=no || : > \"$HOME/changed\"";
        machine.tool("loginctl", script);
        std::fs::create_dir_all(machine.user_home()).unwrap();
        machine.run(&["doctor"]);
        assert!(!machine.user_home().join("changed").exists());
    }

    #[test]
    fn says_nothing_about_logout_without_runners() {
        let machine = Machine::new();
        machine.tool("loginctl", "echo Linger=no");
        let outcome = machine.run(&["doctor"]);
        assert!(!outcome.stdout.contains("log out"), "{}", outcome.stdout);
    }

    #[test]
    fn reports_missing_libraries() {
        let machine = Machine::new();
        machine.tool("ldconfig", "echo 'libssl.so.3 => /lib/y'");
        let script = machine
            .home()
            .join("dist/current/bin/installdependencies.sh");
        assert_problem(
            &machine.run(&["doctor"]),
            "GitHub's runner app needs system libraries that are missing",
            &format!("runnerpad update, then: sudo '{}'", script.display()),
        );
    }

    #[test]
    fn reports_an_openssl_that_github_does_not_support() {
        let machine = Machine::new();
        machine.tool("ldconfig", "echo 'libicuuc.so.78 libssl.so.4'");
        assert_problem(
            &machine.run(&["doctor"]),
            "GitHub's runner app does not work with OpenSSL 4 yet",
            "use a system with OpenSSL 3",
        );
    }
}
