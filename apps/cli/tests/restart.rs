#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use support::{
    Machine, runner_entry,
    scaling::{machine_with_two, name, on_github, step, steps, up},
    services::{made_by_an_older_version, restarts_by_itself},
};

const MAC: bool = cfg!(target_os = "macos");

fn machine_with_old_runners() -> Machine {
    let machine = machine_with_two();
    for instance in [1, 2] {
        made_by_an_older_version(&machine, &name(instance));
    }
    machine
}

fn is_running(machine: &Machine, instance: u32) -> bool {
    machine.home().join("running").join(name(instance)).exists()
}

#[test]
fn up_updates_runners_made_by_an_older_version_once() {
    let machine = machine_with_old_runners();
    let outcome = up(&machine, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    for instance in [1, 2] {
        assert!(restarts_by_itself(&machine, &name(instance)));
        assert!(is_running(&machine, instance));
    }
    let restarted = [
        step("stop", 1),
        step("start", 1),
        step("stop", 2),
        step("start", 2),
    ];
    assert_eq!(steps(&machine), if MAC { &restarted[..] } else { &[] });
    up(&machine, &[]);
    assert_eq!(steps(&machine), [""; 0]);
}

#[test]
fn up_updates_a_stopped_runner_before_it_starts() {
    let machine = machine_with_old_runners();
    machine.run(&["stop", "me/App", "--instance", "2"]);
    up(&machine, &[]);
    steps(&machine);
    made_by_an_older_version(&machine, &name(1));
    machine.run(&["stop", "me/App", "--instance", "1"]);
    steps(&machine);
    let outcome = up(&machine, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), [step("start", 1)]);
    assert!(restarts_by_itself(&machine, &name(1)));
    assert!(restarts_by_itself(&machine, &name(2)));
}

#[test]
fn up_never_interrupts_a_job() {
    let machine = machine_with_old_runners();
    let busy = runner_entry(&name(1), "online").replace("\"busy\": false", "\"busy\": true");
    let idle = runner_entry(&name(2), "online");
    machine.github_repo("me/App", true, &format!("{busy},{idle}"));
    let outcome = up(&machine, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!steps(&machine).contains(&step("stop", 1)));
    assert!(restarts_by_itself(&machine, &name(2)));
    assert_eq!(restarts_by_itself(&machine, &name(1)), !MAC);
    let warning = "warning: me/App does not restart by itself yet, because it may be running \
                   a job; when it is idle, run: runnerpad up me/App\n";
    assert_eq!(outcome.stderr.contains(warning), MAC, "{}", outcome.stderr);
    assert!(
        !outcome.stderr.contains("warning: me/App #2"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn up_does_not_stop_a_runner_when_github_cannot_say_if_it_is_idle() {
    let machine = machine_with_old_runners();
    machine.github(&support::runners_path("me/App", 1), 503, "{}");
    up(&machine, &["--timeout", "0"]);
    assert_eq!(steps(&machine), [""; 0]);
    assert!(is_running(&machine, 1) && is_running(&machine, 2));
}

#[cfg(target_os = "macos")]
#[test]
fn up_starts_the_runner_again_when_its_service_file_cannot_change() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let machine = machine_with_old_runners();
    let file = support::services::service_file(&machine, &name(1));
    fs::set_permissions(file, fs::Permissions::from_mode(0o444)).unwrap();
    let outcome = up(&machine, &[]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome
            .stderr
            .contains("could not write the service's files"),
        "{}",
        outcome.stderr
    );
    assert!(is_running(&machine, 1));
}

#[test]
fn doctor_names_runners_that_do_not_restart_by_themselves() {
    let machine = machine_with_two();
    let healthy = machine.run(&["doctor"]);
    assert!(!healthy.stdout.contains("restart"), "{}", healthy.stdout);
    made_by_an_older_version(&machine, &name(2));
    let outcome = machine.run(&["doctor"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stdout);
    assert!(
        outcome.stdout.contains(
            "warn  me/App #2 does not restart by itself when it shuts down\n      \
             fix: runnerpad up me/App\n"
        ),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("restart by itself").count(), 1);
}

#[test]
fn doctor_only_asks_for_a_new_registration_when_it_is_lost() {
    let machine = machine_with_old_runners();
    on_github(&machine, &[(1, "online")]);
    let outcome = machine.run(&["doctor"]);
    assert!(
        outcome
            .stdout
            .contains("FAIL  me/App #2 is not registered on GitHub")
    );
    assert!(
        !outcome.stdout.contains("me/App #2 does not restart"),
        "{}",
        outcome.stdout
    );
}
