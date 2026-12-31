#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use support::{
    Machine, Outcome, executable, outcome,
    services::{FakeServices, calls, fake_services},
    start,
};

fn write_script(machine: &Machine, name: &str, script: &str) {
    executable(&machine.folder("me__App").join(name), script);
}

fn machine_with_runner() -> Machine {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    fs::create_dir(machine.folder("me__App").join("bin")).unwrap();
    write_script(&machine, "bin/runsvc.sh", ":");
    fake_services(&machine, &FakeServices::default());
    machine
}

fn without_login(machine: &Machine, arguments: &[&str]) -> Outcome {
    outcome(machine.command(arguments).env_remove("GH_TOKEN"))
}

#[test]
fn start_installs_the_service_the_first_time() {
    let machine = machine_with_runner();
    let outcome = without_login(&machine, &["start", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(calls(&machine), ["install", "start"]);
    assert_eq!(outcome.stdout, "The runner for me/App is running\n");
    assert!(outcome.stderr.contains("service script: install"));
}

#[test]
fn start_leaves_a_running_service_alone() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(calls(&machine), ["install", "start"]);
    assert_eq!(outcome.stdout, "The runner for me/App is running\n");
}

#[test]
fn start_does_not_install_a_stopped_service_again() {
    let machine = machine_with_runner();
    machine.install_service("me__App");
    machine.run(&["start", "me/App"]);
    assert_eq!(calls(&machine), ["start"]);
}

#[test]
fn start_restarts_a_service_that_exited() {
    let machine = machine_with_runner();
    machine.install_service("me__App");
    fs::write(machine.folder("me__App").join("loaded"), "").unwrap();
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(calls(&machine), ["stop", "start"]);
    assert_eq!(outcome.stdout, "The runner for me/App is running\n");
}

#[test]
fn start_reports_a_script_that_fails() {
    let machine = machine_with_runner();
    let fake = FakeServices {
        install: "echo 'already exists' >&2; exit 1",
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not install the service"),
        "{}",
        outcome.stderr
    );
    assert!(outcome.stderr.contains("already exists"));
}

#[test]
fn start_reports_a_runner_that_does_not_stay_up() {
    let machine = machine_with_runner();
    let fake = FakeServices {
        start: ": > loaded",
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome.stderr.contains("did not stay running"),
        "{}",
        outcome.stderr
    );
    assert!(outcome.stderr.contains("_diag"), "{}", outcome.stderr);
}

#[test]
fn finds_a_runner_whatever_the_capitals() {
    let outcome = machine_with_runner().run(&["start", "Me/app"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
}

#[test]
fn stop_stops_a_running_service() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let outcome = without_login(&machine, &["stop", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(calls(&machine), ["install", "start", "stop"]);
    assert_eq!(outcome.stdout, "The runner for me/App is stopped\n");
}

#[test]
fn stop_does_nothing_when_the_service_is_not_loaded() {
    let machine = machine_with_runner();
    for _ in 0..2 {
        let outcome = machine.run(&["stop", "me/App"]);
        assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
        assert_eq!(outcome.stdout, "The runner for me/App is stopped\n");
        assert_eq!(calls(&machine), [""; 0]);
        machine.install_service("me__App");
    }
}

#[test]
fn stop_reports_a_service_that_keeps_running() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let fake = FakeServices {
        stop: ":",
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    let outcome = machine.run(&["stop", "me/App"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert!(
        outcome.stderr.contains("could not stop"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn status_shows_the_service_state() {
    let machine = machine_with_runner();
    let status = |expected: &str| {
        let outcome = without_login(&machine, &["status", "me/App"]);
        assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
        assert_eq!(outcome.stdout, format!("me/App service: {expected}\n"));
    };
    status("not_installed");
    machine.run(&["start", "me/App"]);
    status("running");
    fs::remove_file(machine.folder("me__App").join("running")).unwrap();
    status("exited");
    machine.run(&["stop", "me/App"]);
    status("stopped");
}

#[test]
fn stops_while_another_command_is_changing_runners() {
    let machine = machine_with_runner();
    let lock = fs::File::create(machine.home().join(".lock")).unwrap();
    lock.lock().unwrap();
    for command in ["start", "stop"] {
        let outcome = machine.run(&[command, "me/App"]);
        assert_eq!(outcome.code, Some(1), "{command}");
        assert!(
            outcome.stderr.contains("another runnerpad command"),
            "{}",
            outcome.stderr
        );
    }
    assert_eq!(machine.run(&["status", "me/App"]).code, Some(0));
    assert_eq!(calls(&machine), [""; 0]);
}

#[test]
fn stop_waits_for_the_runner_to_shut_down() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let fake = FakeServices {
        stop: "(/bin/sleep 1; /bin/rm loaded running) &",
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    let outcome = machine.run(&["stop", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
}

#[test]
fn run_uses_this_terminal_and_passes_on_the_exit_code() {
    let machine = machine_with_runner();
    write_script(&machine, "run.sh", "echo \"listening in $PWD\"; exit 7");
    let outcome = without_login(&machine, &["run", "me/App"]);
    assert_eq!(outcome.code, Some(7), "{}", outcome.stderr);
    let folder = machine.folder("me__App").canonicalize().unwrap();
    assert_eq!(
        outcome.stdout,
        format!("listening in {}\n", folder.display())
    );
}

#[test]
fn run_keeps_your_github_login_away_from_jobs() {
    let machine = machine_with_runner();
    write_script(&machine, "run.sh", "echo \"login=$GH_TOKEN$GITHUB_TOKEN\"");
    let outcome = outcome(machine.command(&["run", "me/App"]).env("GITHUB_TOKEN", "x"));
    assert_eq!(outcome.stdout, "login=\n");
}

fn within_a_minute(mut is_done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !is_done() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn run_lets_the_runner_finish_when_interrupted() {
    let machine = machine_with_runner();
    write_script(
        &machine,
        "run.sh",
        "trap 'exit 5' TERM\n: > ready\nwhile :; do /bin/sleep 0.1; done",
    );
    let folder = machine.folder("me__App");
    let mut child = start(&mut machine.command(&["run", "me/App"]));
    let is_ready = within_a_minute(|| folder.join("ready").exists());
    let signal = Command::new("/bin/kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let has_ended = within_a_minute(|| child.try_wait().unwrap().is_some());
    let _ = child.kill();
    let _ = Command::new("/usr/bin/pkill")
        .args(["-9", "-f", &folder.display().to_string()])
        .status();
    assert!(is_ready && signal.unwrap().success() && has_ended);
    assert_eq!(child.wait().unwrap().code(), Some(5));
}

#[test]
fn run_explains_a_missing_runner_app() {
    let outcome = machine_with_runner().run(&["run", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not run"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn every_command_names_a_missing_runner() {
    let machine = machine_with_runner();
    for command in ["start", "stop", "status", "run"] {
        let outcome = machine.run(&[command, "me/Gone"]);
        assert_eq!(outcome.code, Some(1), "{command}");
        assert!(
            outcome.stderr.contains("no runner for me/Gone"),
            "{}",
            outcome.stderr
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_restarts_a_runner_that_shuts_down() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let plist = machine
        .user_home()
        .join("Library/LaunchAgents/actions.runner.me-App.mac-app.plist");
    let read = |key: &str| {
        let output = Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(&plist)
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    assert_eq!(read("KeepAlive"), "true");
    assert_eq!(read("ThrottleInterval"), "60");
    assert_eq!(read("EnvironmentVariables.ACTIONS_RUNNER_SVC"), "1");
}

#[cfg(target_os = "macos")]
#[test]
fn start_reports_a_service_file_it_cannot_change() {
    let machine = machine_with_runner();
    let fake = FakeServices {
        install: "echo /nowhere/service.plist > .service; exit 0",
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome
            .stderr
            .contains("could not write the service's files"),
        "{}",
        outcome.stderr
    );
}
