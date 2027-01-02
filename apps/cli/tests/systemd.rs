#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::fs;

use support::{
    Machine, executable,
    services::{FakeServices, calls, fake_services, user_id},
};

const TOKEN: &str = "POST /repos/me/App/actions/runners/registration-token";
const UNIT: &str = "actions.runner.me-App.mac-app.service";

fn machine_with_runner() -> Machine {
    let machine = Machine::new();
    let folder = machine.install("me__App", "mac-app");
    fs::create_dir(folder.join("bin")).unwrap();
    executable(&folder.join("bin/runsvc.sh"), ":");
    fake_services(&machine, &FakeServices::default());
    machine
}

#[test]
fn writes_a_unit_that_survives_spaces_and_special_characters() {
    let machine = machine_with_runner();
    let strange = machine.home().with_file_name("100% \"my\" back\\slash");
    fs::rename(machine.home(), &strange).unwrap();
    let mut command = machine.command(&["start", "me/App"]);
    support::outcome(command.env("RUNNERPAD_HOME", &strange));
    let unit = fs::read_to_string(machine.units().join(UNIT)).unwrap();
    let parent = strange.parent().unwrap().display();
    let start =
        format!("ExecStart=\"{parent}/100%% \\\"my\\\" back\\\\slash/repos/me__App/runsvc.sh\"\n");
    let folder = format!("WorkingDirectory={parent}/100%% \"my\" back\\slash/repos/me__App\n");
    assert!(unit.contains(&start), "{unit}");
    assert!(unit.contains(&folder), "{unit}");
    assert!(unit.contains("WantedBy=default.target\n"), "{unit}");
}

#[test]
fn restarts_a_runner_that_shuts_down() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let unit = fs::read_to_string(machine.units().join(UNIT)).unwrap();
    let (before, service) = unit.split_once("[Service]\n").unwrap();
    assert!(before.contains("StartLimitIntervalSec=0\n"), "{unit}");
    assert!(
        service.contains("Restart=always\nRestartSec=60\n"),
        "{unit}"
    );
}

#[test]
fn a_runner_waiting_for_its_restart_is_not_running() {
    let machine = machine_with_runner();
    machine.install_service("me__App");
    machine.tool(
        "systemctl",
        "echo LoadState=loaded; echo ActiveState=activating; echo SubState=auto-restart",
    );
    let outcome = machine.run(&["status", "me/App"]);
    assert_eq!(outcome.stdout, "me/App service: exited\n");
}

#[test]
fn installs_again_when_the_unit_file_was_deleted() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    machine.run(&["stop", "me/App"]);
    fs::remove_file(machine.units().join(UNIT)).unwrap();
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(
        calls(&machine),
        ["install", "start", "stop", "install", "start"]
    );
}

#[test]
fn explains_a_session_that_cannot_reach_systemd() {
    let without_systemctl = machine_with_runner();
    fs::remove_file(without_systemctl.tools().join("systemctl")).unwrap();
    let without_session = machine_with_runner();
    without_session.tool("systemctl", "echo 'Failed to connect to bus' >&2; exit 1");
    for machine in [without_systemctl, without_session] {
        let outcome = machine.run(&["start", "me/App"]);
        assert_eq!(outcome.code, Some(1));
        assert!(
            outcome.stderr.contains("cannot reach systemd"),
            "{}",
            outcome.stderr
        );
        assert!(
            outcome.stderr.contains("runnerpad run"),
            "{}",
            outcome.stderr
        );
        assert!(!machine.units().join(UNIT).exists());
        assert!(!machine.folder("me__App").join(".service").exists());
    }
}

const LINGER: &str = r#"
case "$*" in
  "show-user "*" --property=Linger") [ -e "$HOME/lingers" ] && echo Linger=yes || echo Linger=no ;;
  "--no-ask-password enable-linger") ALLOW : > "$HOME/lingers" ;;
esac"#;

#[test]
fn keeps_the_runner_going_after_logout() {
    let machine = machine_with_runner();
    machine.tool("loginctl", &LINGER.replace("ALLOW", ""));
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(machine.user_home().join("lingers").exists());
    assert!(!outcome.stderr.contains("log out"), "{}", outcome.stderr);
}

#[test]
fn says_what_to_run_when_linux_refuses_to_keep_it_going() {
    let machine = machine_with_runner();
    machine.tool("loginctl", &LINGER.replace("ALLOW", "exit 1;"));
    for _ in 0..2 {
        let outcome = machine.run(&["start", "me/App"]);
        assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
        assert_eq!(outcome.stdout, "The runner for me/App is running\n");
        let command = format!("sudo loginctl enable-linger {}", user_id());
        assert!(outcome.stderr.contains(&command), "{}", outcome.stderr);
    }
}

#[test]
fn does_not_touch_linger_when_it_is_already_on() {
    let machine = machine_with_runner();
    let script = "[ \"$1\" = show-user ] && echo Linger=yes || : > \"$HOME/changed\"";
    machine.tool("loginctl", script);
    machine.run(&["start", "me/App"]);
    assert!(!machine.user_home().join("changed").exists());
}

#[test]
fn uses_only_characters_systemd_allows_in_the_service_name() {
    let machine = machine_with_runner();
    machine.install("me__App", "my mac/über@1");
    machine.run(&["start", "me/App"]);
    let service = fs::read_to_string(machine.folder("me__App").join(".service")).unwrap();
    assert_eq!(service, "actions.runner.me-App.my-mac--ber-1.service\n");
    assert!(machine.units().join(service.trim()).is_file());
}

#[test]
fn an_unregistered_runner_cannot_start() {
    let machine = machine_with_runner();
    fs::remove_file(machine.folder("me__App").join(".runner")).unwrap();
    let outcome = machine.run(&["start", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("not registered"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn up_registers_nothing_when_systemd_cannot_be_reached() {
    let machine = Machine::new();
    machine.install_app("echo '{\"agentName\": \"mac-app\"}' > .runner");
    machine.github_repo("me/App", true, "");
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    machine.tool("systemctl", "exit 1");
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("cannot reach systemd"),
        "{}",
        outcome.stderr
    );
    assert_eq!(machine.requests(TOKEN), 0);
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn remove_leaves_no_service_file_behind() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    let outcome = machine.run(&["remove", "me/App", "--local"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!machine.units().join(UNIT).exists());
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn remove_works_when_the_unit_file_was_deleted() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    machine.run(&["stop", "me/App"]);
    fs::remove_file(machine.units().join(UNIT)).unwrap();
    let outcome = machine.run(&["remove", "me/App", "--local"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn remove_keeps_everything_when_systemd_cannot_be_reached() {
    let machine = machine_with_runner();
    machine.run(&["start", "me/App"]);
    machine.tool("systemctl", "exit 1");
    let outcome = machine.run(&["remove", "me/App", "--local"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("cannot reach systemd"),
        "{}",
        outcome.stderr
    );
    assert!(machine.units().join(UNIT).is_file());
    assert!(machine.folder("me__App").join(".runner").is_file());
}
