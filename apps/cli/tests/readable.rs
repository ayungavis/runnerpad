#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::fs;

use serde_json::{Value, json};
use support::{Machine, outcome, runner_entry, runners_path};

fn with_three_runners() -> Machine {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install("2/me__App", "mac-app-2");
    machine.install("someone-else__a-longer-name", "mac-long");
    let busy = runner_entry("mac-app-2", "online").replace("\"busy\": false", "\"busy\": true");
    let runners = [runner_entry("mac-app", "online"), busy];
    machine.github_repo("me/App", true, &runners.join(","));
    machine.github_repo("someone-else/a-longer-name", true, "");
    machine
}

fn parsed(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap()
}

#[test]
fn list_is_a_table_that_fits_a_terminal() {
    let outcome = with_three_runners().run(&["list"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(
        outcome.stdout,
        "RUNNER                      GITHUB          SERVICE        DISK\n\
         me/App                      online          not installed  0 MB\n\
         me/App #2                   online, busy    not installed  0 MB\n\
         someone-else/a-longer-name  not registered  not installed  0 MB\n"
    );
    assert!(outcome.stdout.lines().all(|line| line.len() <= 80));
    assert_eq!(
        outcome.stderr,
        "Some runners need attention. See how to fix them with: runnerpad doctor\n"
    );
}

#[test]
fn list_says_what_to_do_when_it_is_empty() {
    let machine = Machine::new();
    let outcome = machine.run(&["list"]);
    assert_eq!(outcome.code, Some(0));
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        "No runners yet. Add one from inside a project with: runnerpad up\n"
    );
    let json = machine.run(&["list", "--json"]);
    assert_eq!((json.stdout.as_str(), json.stderr.as_str()), ("[]\n", ""));
}

#[test]
fn colour_is_only_for_terminals_and_never_in_json() {
    let machine = with_three_runners();
    let run = |arguments: &[&str], variables: &[(&str, &str)]| {
        let mut command = machine.command(arguments);
        command.env_remove("NO_COLOR");
        outcome(command.envs(variables.iter().copied()))
    };
    let escape = '\u{1b}';
    let forced = ("CLICOLOR_FORCE", "1");
    for arguments in [["list"], ["doctor"]] {
        let plain = run(&arguments, &[]);
        assert!(!format!("{}{}", plain.stdout, plain.stderr).contains(escape));
        let coloured = run(&arguments, &[forced]);
        assert!(
            coloured.stdout.contains("\u{1b}[32monline\u{1b}[0m")
                || coloured.stdout.contains("\u{1b}[32mok\u{1b}[0m"),
            "{:?}",
            coloured.stdout
        );
        let refused = run(&arguments, &[("NO_COLOR", "1")]);
        assert!(!refused.stdout.contains(escape));
    }
    for arguments in [["list", "--json"], ["doctor", "--json"]] {
        assert!(!run(&arguments, &[forced]).stdout.contains(escape));
    }
}

#[test]
fn every_help_has_examples_and_says_where_to_report_problems() {
    let machine = Machine::new();
    for name in [
        "add", "clean", "doctor", "list", "remove", "run", "start", "status", "stop", "up",
        "update",
    ] {
        let help = machine.run(&[name, "--help"]).stdout;
        let examples = help.split("Examples:\n").nth(1).unwrap_or_default();
        assert!(
            examples.starts_with(&format!("  runnerpad {name}")),
            "{help}"
        );
    }
    let help = machine.run(&["--help"]).stdout;
    assert!(help.contains("https://github.com/ayungavis/runnerpad/issues"));
}

#[test]
fn clean_reports_every_runner_in_json() {
    let machine = with_three_runners();
    let busy = runner_entry("mac-app-2", "online").replace("\"busy\": false", "\"busy\": true");
    let runners = [runner_entry("mac-app", "offline"), busy];
    machine.github_repo("me/App", true, &runners.join(","));
    machine.install("me__Broken", "mac-broken");
    machine.github(&runners_path("me/Broken", 1), 404, "{}");
    for folder in ["me__App", "2/me__App", "me__Broken"] {
        let work = machine.folder(folder).join("_work/App");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("build"), vec![1; 3_000_000]).unwrap();
    }
    let dry_run = machine.run(&["clean", "--dry-run", "--json"]);
    assert_eq!(dry_run.code, Some(1));
    let report = parsed(&dry_run.stdout);
    assert_eq!(report["dry_run"], true);
    let freed = report["total_bytes"].as_u64().unwrap();
    assert!((3_000_000..3_200_000).contains(&freed), "{freed}");
    let runners = report["runners"].as_array().unwrap();
    let results: Vec<_> = runners
        .iter()
        .map(|runner| json!([runner["repo"], runner["instance"], runner["result"]]))
        .collect();
    assert_eq!(
        results,
        [
            json!(["me/App", 1, "would_clean"]),
            json!(["me/App", 2, "skipped"]),
            json!(["me/Broken", 1, "failed"]),
            json!(["someone-else/a-longer-name", 1, "empty"]),
        ]
    );
    assert_eq!(runners[0]["reason"], Value::Null);
    assert_eq!(runners[1]["reason"], "it is running a job");
    let reason = runners[2]["reason"].as_str().unwrap();
    assert!(reason.contains("admin access"), "{reason}");
    assert!(machine.folder("me__App/_work/App/build").is_file());

    let cleaned = machine.run(&["clean", "me/App", "--instance", "1", "--json"]);
    assert_eq!(cleaned.code, Some(0), "{}", cleaned.stderr);
    let report = parsed(&cleaned.stdout);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["runners"][0]["result"], "cleaned");
}

#[test]
fn every_command_that_changes_runners_reports_failures_in_json() {
    let machine = Machine::new();
    for name in ["start", "stop", "status", "remove", "clean"] {
        let outcome = machine.run(&[name, "me/Gone", "--json"]);
        assert_eq!(outcome.code, Some(1), "{name}");
        assert_eq!(parsed(&outcome.stdout)["error"]["code"], "no_runner");
    }
    let public = Machine::new();
    public.github_repo("me/App", false, "");
    let outcome = public.run(&["add", "me/App", "--json"]);
    assert_eq!(parsed(&outcome.stdout)["error"]["code"], "public_repo");
}

#[test]
fn update_reports_the_version_in_json() {
    let machine = Machine::new();
    support::release::publish_app(&machine, "2.339.1");
    let outcome = machine.run(&["update", "--json"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(parsed(&outcome.stdout), json!({"version": "2.339.1"}));
}

#[cfg(unix)]
mod services {
    use super::*;
    use support::scaling::{REMOVAL, TOKEN, machine, name};

    const SYSTEM: &str = if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };

    fn run(machine: &Machine, arguments: &[&str]) -> Value {
        let outcome = machine.run(arguments);
        assert_eq!(outcome.code, Some(0), "{arguments:?}: {}", outcome.stderr);
        parsed(&outcome.stdout)
    }

    #[test]
    fn service_commands_and_remove_report_each_runner_in_json() {
        let machine = machine();
        machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
        machine.github(REMOVAL, 201, r#"{"token": "one-time-secret"}"#);
        assert_eq!(
            run(&machine, &["add", "me/App", "--json"]),
            json!({
                "repo": "me/App",
                "runs_on": ["self-hosted", SYSTEM, "app"],
                "runners": [{"instance": 1, "name": name(1)}],
            })
        );
        run(&machine, &["up", "me/App", "--count", "2", "--json"]);
        let both = |state: &str| {
            json!({"repo": "me/App", "runners": [
                {"instance": 1, "name": name(1), "service": state},
                {"instance": 2, "name": name(2), "service": state},
            ]})
        };
        let steps = [
            ("stop", "stopped"),
            ("status", "stopped"),
            ("start", "running"),
            ("status", "running"),
        ];
        for (command, state) in steps {
            let report = run(&machine, &[command, "me/App", "--json"]);
            assert_eq!(report, both(state), "{command}");
        }
        assert_eq!(
            run(&machine, &["remove", "me/App", "--all", "--json"]),
            json!({"repo": "me/App", "removed": [
                {"instance": 1, "name": name(1)},
                {"instance": 2, "name": name(2)},
            ]})
        );
    }
}
