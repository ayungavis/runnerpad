#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};

use support::{
    Machine, Outcome, executable, outcome, runner_entry,
    scaling::{machine_with_two, name, on_github, step, steps},
};

const TRASH: &str = ".runnerpad-trash";

fn work(machine: &Machine, instance: u32) -> PathBuf {
    let folder = match instance {
        1 => "me__App".to_owned(),
        _ => format!("{instance}/me__App"),
    };
    machine.folder(&folder).join("_work")
}

fn fill(folder: &Path) {
    fs::create_dir_all(folder.join("App")).unwrap();
    fs::write(folder.join("App/build"), vec![1; 3_000_000]).unwrap();
}

fn machine_with_checkouts() -> Machine {
    let machine = machine_with_two();
    fill(&work(&machine, 1));
    fill(&work(&machine, 2));
    machine
}

fn clean(machine: &Machine, arguments: &[&str]) -> Outcome {
    let arguments = [&["clean"], arguments].concat();
    outcome(
        machine
            .command(&arguments)
            .env("RUNNERPAD_EXPERIMENTAL", "scaling"),
    )
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).unwrap().next().is_none()
}

fn results(outcome: &Outcome) -> Vec<String> {
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    outcome.stdout.lines().map(words).collect()
}

#[test]
fn frees_the_space_of_idle_runners() {
    let machine = machine_with_checkouts();
    let outcome = clean(&machine, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(
        results(&outcome),
        [
            "me/App freed 3 MB",
            "me/App #2 freed 3 MB",
            "Freed 6 MB in total"
        ]
    );
    let restarted = [
        step("stop", 1),
        step("start", 1),
        step("stop", 2),
        step("start", 2),
    ];
    assert_eq!(steps(&machine), restarted);
    for instance in [1, 2] {
        assert!(is_empty(&work(&machine, instance)));
    }
    assert!(machine.folder("me__App").join(".runner").is_file());
}

#[test]
fn a_dry_run_changes_nothing() {
    let machine = machine_with_checkouts();
    let outcome = clean(&machine, &["--dry-run"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(
        results(&outcome),
        [
            "me/App would free 3 MB",
            "me/App #2 would free 3 MB",
            "Would free 6 MB in total"
        ]
    );
    assert_eq!(steps(&machine), [""; 0]);
    assert!(work(&machine, 1).join("App/build").is_file());
}

#[test]
fn leaves_a_busy_runner_alone() {
    let machine = machine_with_checkouts();
    let busy = runner_entry(&name(1), "online").replace("\"busy\": false", "\"busy\": true");
    let runners = [busy, runner_entry(&name(2), "online")].join(",");
    machine.github_repo("me/App", true, &runners);
    let outcome = clean(&machine, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(results(&outcome)[0], "me/App skipped: it is running a job");
    assert_eq!(results(&outcome)[1], "me/App #2 freed 3 MB");
    assert_eq!(steps(&machine), [step("stop", 2), step("start", 2)]);
    assert!(work(&machine, 1).join("App/build").is_file());
}

#[test]
fn does_not_restart_a_runner_with_nothing_to_clean() {
    let machine = machine_with_two();
    fs::create_dir(work(&machine, 1)).unwrap();
    let outcome = clean(&machine, &[]);
    assert_eq!(results(&outcome)[0], "me/App nothing to clean");
    assert_eq!(results(&outcome)[1], "me/App #2 nothing to clean");
    assert_eq!(steps(&machine), [""; 0]);
}

#[test]
fn keeps_a_stopped_runner_stopped() {
    let machine = machine_with_checkouts();
    machine.run(&["stop", "me/App", "--instance", "1"]);
    on_github(&machine, &[(1, "offline"), (2, "online")]);
    steps(&machine);
    let outcome = clean(&machine, &["me/App", "--instance", "1"]);
    assert_eq!(results(&outcome), ["me/App freed 3 MB"]);
    assert_eq!(steps(&machine), [""; 0]);
    assert!(is_empty(&work(&machine, 1)));
    assert!(work(&machine, 2).join("App/build").is_file());
}

#[test]
fn leaves_a_runner_in_a_terminal_alone() {
    let machine = machine_with_checkouts();
    machine.run(&["stop", "me/App", "--instance", "1"]);
    steps(&machine);
    let outcome = clean(&machine, &["me/App", "--instance", "1"]);
    assert!(
        results(&outcome)[0].starts_with("me/App skipped: its service is stopped but GitHub"),
        "{}",
        outcome.stdout
    );
    assert!(work(&machine, 1).join("App/build").is_file());
}

#[test]
fn does_not_guess_when_github_cannot_be_asked() {
    let machine = machine_with_checkouts();
    machine.install("me__Broken", "broken");
    fill(&machine.folder("me__Broken").join("_work"));
    let outcome = clean(&machine, &[]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("me/Broken: the repo was not found"),
        "{}",
        outcome.stderr
    );
    assert!(
        outcome.stderr.contains("runners not cleaned: 1"),
        "{}",
        outcome.stderr
    );
    assert!(machine.folder("me__Broken/_work/App/build").is_file());
    assert!(is_empty(&work(&machine, 2)));
}

#[test]
fn restarts_the_runner_before_the_slow_part() {
    let machine = machine_with_checkouts();
    let waiting = work(&machine, 1).join(TRASH).join("App/build");
    let log = machine.home().join("log");
    executable(
        &machine.home().join("on-start"),
        &format!(
            "[ ! -e '{}' ] || echo not-deleted-yet >> '{}'",
            waiting.display(),
            log.display()
        ),
    );
    clean(&machine, &["me/App", "--instance", "1"]);
    assert_eq!(
        steps(&machine),
        [
            step("stop", 1),
            step("start", 1),
            "not-deleted-yet".to_owned()
        ]
    );
}

#[test]
fn finishes_an_interrupted_clean() {
    let machine = machine_with_checkouts();
    fill(&work(&machine, 1).join(TRASH));
    let outcome = clean(&machine, &["me/App", "--instance", "1"]);
    assert_eq!(results(&outcome), ["me/App freed 6 MB"]);
    assert!(is_empty(&work(&machine, 1)));
}

#[test]
fn deletes_read_only_folders_but_never_follows_links() {
    let machine = machine_with_checkouts();
    let precious = machine.home().join("precious");
    fill(&precious);
    let app = work(&machine, 1).join("App");
    symlink(&precious, app.join("link")).unwrap();
    symlink(&precious, work(&machine, 1).join("link")).unwrap();
    let cache = app.join("mod");
    fs::create_dir(&cache).unwrap();
    symlink(&precious, cache.join("link")).unwrap();
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o500)).unwrap();
    fs::set_permissions(&precious, fs::Permissions::from_mode(0o500)).unwrap();
    let outcome = clean(&machine, &["me/App", "--instance", "1"]);
    let mode = fs::metadata(&precious).unwrap().permissions().mode() & 0o777;
    fs::set_permissions(&precious, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(is_empty(&work(&machine, 1)));
    assert!(precious.join("App/build").is_file());
    assert_eq!(mode, 0o500);
}

#[test]
fn restarts_the_runner_even_when_cleaning_fails() {
    let machine = machine_with_checkouts();
    let locked = work(&machine, 1);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let outcome = clean(&machine, &["me/App"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("me/App: could not clean"),
        "{}",
        outcome.stderr
    );
    let steps = steps(&machine);
    assert_eq!(steps[..2], [step("stop", 1), step("start", 1)]);
    assert!(is_empty(&work(&machine, 2)));
}

#[test]
fn needs_a_repo_to_choose_a_runner() {
    let machine = machine_with_two();
    assert_eq!(clean(&machine, &["--instance", "2"]).code, Some(2));
    let missing = clean(&machine, &["me/Other"]);
    assert!(missing.stderr.contains("there is no runner for me/Other"));
}

#[test]
fn is_off_until_it_is_finished() {
    let machine = machine_with_checkouts();
    let outcome = machine.run(&["clean"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("clean is not ready yet"),
        "{}",
        outcome.stderr
    );
    assert!(work(&machine, 1).join("App/build").is_file());
    assert!(!machine.run(&["--help"]).stdout.contains("clean"));
}

#[test]
fn stops_while_another_command_is_changing_runners() {
    let machine = machine_with_checkouts();
    let lock = fs::File::create(machine.home().join(".lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(clean(&machine, &[]).code, Some(1));
    assert_eq!(clean(&machine, &["--dry-run"]).code, Some(0));
    assert_eq!(steps(&machine), [""; 0]);
}
