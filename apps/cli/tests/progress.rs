#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    fs,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use serde_json::Value;
use support::{
    Machine, Outcome,
    release::{DOWNLOAD, publish_app},
    runner_entry,
    services::{FakeServices, calls, fake_services_in},
};

const TOKEN: &str = "POST /repos/me/App/actions/runners/registration-token";
const REMOVAL: &str = "POST /repos/me/App/actions/runners/remove-token";
const NOISE: &str = "echo '--------'; echo '|  GitHub Actions  |'; echo; echo 'Settings Saved.'";

fn machine_with(config: &str, fake: &FakeServices) -> Machine {
    let machine = Machine::new();
    machine.install_app(&format!(
        "{NOISE}\n[ \"$1\" != remove ] || exit 0\n{config}\n\
         echo registered >> registrations; echo '{{\"agentName\": \"mac-app\"}}' > .runner"
    ));
    let app = machine.home().join("dist/2.339.1");
    fake_services_in(&machine, fake, &app);
    machine.tool("scutil", "echo My-Mac");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    machine.github(REMOVAL, 201, r#"{"token": "one-time-secret"}"#);
    machine
}

fn machine() -> Machine {
    machine_with(":", &FakeServices::default())
}

fn succeeds(machine: &Machine, arguments: &[&str]) -> Outcome {
    let mut outcome = machine.run(arguments);
    let (_low_space, rest): (Vec<_>, Vec<_>) = outcome
        .stderr
        .split_inclusive('\n')
        .partition(|line| line.starts_with("warning: only "));
    outcome.stderr = rest.concat();
    assert_eq!(outcome.code, Some(0), "{arguments:?}: {}", outcome.stderr);
    outcome
}

#[test]
fn up_and_remove_show_short_steps_instead_of_githubs_output() {
    let machine = machine();
    let up = succeeds(&machine, &["up", "me/App"]);
    assert_eq!(
        up.stderr,
        "Setting up the runner for me/App\n  \
         ok  Access to the repo\n  \
         ok  GitHub's runner app is ready\n  \
         ok  Registered on GitHub\n  \
         ok  Service installed and started\n  \
         ..  Waiting for GitHub to see it online\n  \
         ok  Connected to GitHub\n"
    );
    let again = succeeds(&machine, &["up", "me/App"]);
    assert!(!again.stderr.contains("Registered"), "{}", again.stderr);
    assert_eq!(again.stdout, up.stdout);

    let remove = succeeds(&machine, &["remove", "me/App"]);
    assert_eq!(
        remove.stderr,
        "Removing the runner for me/App\n  \
         ok  Service stopped and removed\n  \
         ok  Unregistered on GitHub\n"
    );
    assert_eq!(remove.stdout, "Removed the runner for me/App\n");
}

#[test]
fn verbose_shows_everything_but_never_a_token() {
    let machine = machine_with(
        "echo \"token is $ACTIONS_RUNNER_INPUT_TOKEN.\"",
        &FakeServices::default(),
    );
    for arguments in [["up", "me/App", "--verbose"], ["-v", "remove", "me/App"]] {
        let outcome = succeeds(&machine, &arguments);
        for expected in ["Settings Saved.", "GET /repos/me/App", ": 200", "config.sh"] {
            assert!(
                outcome.stderr.contains(expected),
                "{expected}: {}",
                outcome.stderr
            );
        }
        let all = format!("{}{}", outcome.stdout, outcome.stderr);
        assert!(!all.contains("good-token") && !all.contains("one-time-secret"));
        assert_eq!(all.contains("token is ***."), arguments[0] == "up");
    }
}

#[test]
fn quiet_only_prints_the_result_and_problems() {
    let machine = machine();
    let up = succeeds(&machine, &["up", "me/App", "--quiet"]);
    assert_eq!(up.stderr, "");
    assert!(up.stdout.starts_with("Online."));
    let remove = succeeds(&machine, &["-q", "remove", "me/App"]);
    assert_eq!(remove.stderr, "");
    let failed = machine.run(&["-q", "remove", "me/App"]);
    assert!(failed.stderr.starts_with("error: there is no runner"));
    let both = machine.run(&["up", "me/App", "--quiet", "--verbose"]);
    assert_eq!(both.code, Some(2));
}

#[test]
fn a_failed_step_shows_githubs_reason_without_the_noise_or_the_token() {
    let machine = machine_with(
        "echo \"Http response code: Forbidden $ACTIONS_RUNNER_INPUT_TOKEN\" >&2; exit 1",
        &FakeServices::default(),
    );
    let outcome = machine.run(&["up", "me/App", "--json"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains(
            "error: GitHub's runner app could not register the runner\n  \
             output:\n    \
             Settings Saved.\n    \
             Http response code: Forbidden ***\n  \
             fix: "
        ),
        "{}",
        outcome.stderr
    );
    let report: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(
        report["error"]["output"],
        "Settings Saved.\nHttp response code: Forbidden ***"
    );
}

#[test]
fn checks_access_before_it_downloads_anything() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    machine.github_repo("me/App", true, "");
    machine.github(TOKEN, 403, "{}");
    for command in ["up", "add"] {
        let outcome = machine.run(&[command, "me/App"]);
        assert_eq!(outcome.code, Some(1));
        assert!(outcome.stderr.contains("you lack admin access"));
        assert_eq!(machine.requests(DOWNLOAD), 0, "{command}");
    }
}

#[test]
fn says_what_it_downloads() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    let outcome = succeeds(&machine, &["update"]);
    assert_eq!(
        outcome.stderr,
        "  ..  Downloading GitHub's runner app 2.339.1\n  \
         ok  Downloaded GitHub's runner app 2.339.1\n"
    );
}

fn wait_for(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !path.exists() {
        assert!(
            Instant::now() < deadline,
            "never appeared: {}",
            path.display()
        );
        sleep(Duration::from_millis(20));
    }
}

fn interrupt_when(machine: &Machine, arguments: &[&str], is_time: impl FnOnce()) -> Outcome {
    let mut command = machine.command(arguments);
    command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = support::start(&mut command);
    is_time();
    let sent = Command::new("/bin/sh")
        .args(["-c", &format!("kill -INT -{}", child.id())])
        .status();
    assert!(sent.unwrap().success());
    let output = child.wait_with_output().unwrap();
    Outcome {
        code: output.status.code(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

#[test]
fn ctrl_c_finishes_the_registration_and_says_how_to_continue() {
    let machine = machine_with(": > registering; /bin/sleep 1", &FakeServices::default());
    let folder = machine.folder("me__App");
    let outcome = interrupt_when(&machine, &["up", "me/App"], || {
        wait_for(&folder.join("registering"));
    });
    assert_eq!(outcome.code, Some(130), "{}", outcome.stderr);
    assert!(
        outcome.stderr.contains("Stopping after this step")
            && outcome
                .stderr
                .contains("to continue, run: runnerpad up me/App"),
        "{}",
        outcome.stderr
    );
    assert!(folder.join(".runner").is_file());
    assert_eq!(calls(&machine), [""; 0]);

    succeeds(&machine, &["up", "me/App"]);
    let registrations = fs::read_to_string(folder.join("registrations")).unwrap();
    assert_eq!(registrations, "registered\n");
}

#[test]
fn ctrl_c_ends_a_wait_at_once_and_tells_agents_too() {
    let machine = machine();
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    let started = Instant::now();
    let outcome = interrupt_when(&machine, &["up", "me/App", "--json"], || {
        wait_for(&machine.folder("me__App").join("running"));
        sleep(Duration::from_millis(1500));
    });
    assert_eq!(outcome.code, Some(130), "{}", outcome.stderr);
    assert!(started.elapsed() < Duration::from_secs(20));
    let report: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(report["error"]["code"], "interrupted");
    assert_eq!(
        report["error"]["commands"],
        serde_json::json!(["runnerpad up me/App --json"])
    );
}

#[test]
fn ctrl_c_never_leaves_a_cleaned_runner_stopped() {
    let machine = machine_with(
        ":",
        &FakeServices {
            stop: ": > stopping; /bin/sleep 1; /bin/rm -f loaded running",
            ..FakeServices::default()
        },
    );
    succeeds(&machine, &["up", "me/App"]);
    let folder = machine.folder("me__App");
    fs::create_dir_all(folder.join("_work/App")).unwrap();
    fs::write(folder.join("_work/App/build"), "x").unwrap();
    let outcome = interrupt_when(&machine, &["clean", "me/App"], || {
        wait_for(&folder.join("stopping"));
    });
    assert_eq!(outcome.code, Some(130), "{}", outcome.stderr);
    assert_eq!(calls(&machine), ["install", "start", "stop", "start"]);
    assert!(folder.join("running").is_file());
}
