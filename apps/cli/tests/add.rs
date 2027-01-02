#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::fs;

use support::{Machine, host_name, outcome, release::publish_app, script_name};

const TOKEN: &str = "POST /repos/me/App/actions/runners/registration-token";
const SYSTEM: &str = if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(windows) {
    "Windows"
} else {
    "Linux"
};
const REGISTERS: &str = if cfg!(windows) {
    "echo %* > arguments\necho {\"agentName\": \"mac-app\"} > .runner"
} else {
    r#"echo "$*" > arguments; echo '{"agentName": "mac-app"}' > .runner"#
};

fn machine_with(config: &str) -> Machine {
    let machine = Machine::new();
    machine.install_app(config);
    #[cfg(unix)]
    machine.tool(
        "scutil",
        r#"[ "$*" = "--get LocalHostName" ] && echo My-Mac"#,
    );
    machine.github_repo("me/App", true, "");
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    machine
}

fn variable(name: &str) -> String {
    if cfg!(windows) {
        format!("%{name}%")
    } else {
        format!("${name}")
    }
}

#[test]
fn registers_a_runner_in_its_own_copy_of_the_app() {
    let machine = machine_with(REGISTERS);
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains(&format!("runs-on: [self-hosted, {SYSTEM}, app]"))
    );
    assert!(outcome.stdout.contains("runnerpad start me/App"));
    let folder = machine.folder("me__App");
    assert_eq!(
        fs::read_to_string(folder.join("arguments")).unwrap().trim(),
        format!(
            "--unattended --url https://github.com/me/App --name {}-app \
             --labels app --work _work --replace",
            host_name()
        )
    );
    assert_eq!(fs::read_to_string(folder.join("bin/tool")).unwrap(), "tool");
    #[cfg(unix)]
    assert_eq!(
        fs::read_link(folder.join("bin/link")).unwrap(),
        std::path::PathBuf::from("tool")
    );
}

#[test]
fn refuses_a_public_repo_unless_told_otherwise() {
    let machine = machine_with(REGISTERS);
    machine.github_repo("me/App", false, "");
    let refused = machine.run(&["add", "me/App"]);
    assert_eq!(refused.code, Some(1));
    assert!(
        refused.stderr.contains("me/App is public"),
        "{}",
        refused.stderr
    );
    assert!(
        refused.stderr.contains("--allow-public"),
        "{}",
        refused.stderr
    );
    assert!(!machine.folder("me__App").exists());

    let allowed = machine.run(&["add", "me/App", "--allow-public"]);
    assert_eq!(allowed.code, Some(0), "{}", allowed.stderr);
}

#[test]
fn never_shows_the_registration_token() {
    let machine = machine_with(&format!(
        "{REGISTERS}\necho {} > received",
        variable("ACTIONS_RUNNER_INPUT_TOKEN")
    ));
    let outcome = machine.run(&["add", "me/App"]);
    let folder = machine.folder("me__App");
    let received = fs::read_to_string(folder.join("received")).unwrap();
    assert_eq!(received.trim(), "one-time-secret");
    let arguments = fs::read_to_string(folder.join("arguments")).unwrap();
    assert!(!format!("{arguments}{}{}", outcome.stdout, outcome.stderr).contains("secret"));
}

#[test]
fn keeps_your_github_login_away_from_the_runner_app() {
    let machine = machine_with(&format!(
        "{REGISTERS}\necho login={}{} > login",
        variable("GH_TOKEN"),
        variable("GITHUB_TOKEN")
    ));
    outcome(
        machine
            .command(&["add", "me/App"])
            .env("GITHUB_TOKEN", "other"),
    );
    let login = fs::read_to_string(machine.folder("me__App").join("login")).unwrap();
    assert_eq!(login.trim(), "login=");
}

#[test]
fn prints_the_runner_apps_messages_apart_from_the_result() {
    let machine = machine_with(&format!("{REGISTERS}\necho connected to GitHub"));
    let outcome = machine.run(&["add", "me/App", "--verbose"]);
    assert!(outcome.stderr.contains("connected to GitHub"));
    assert!(!outcome.stdout.contains("connected to GitHub"));
}

#[test]
fn leaves_an_existing_runner_alone() {
    for file in [".runner", ".credentials", ".service", "_work"] {
        let machine = machine_with(REGISTERS);
        let folder = machine.folder("me__App");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(file), "mine").unwrap();
        let outcome = machine.run(&["add", "me/App"]);
        assert_eq!(outcome.code, Some(1), "{file}");
        assert!(
            outcome.stderr.contains("already has a runner"),
            "{}",
            outcome.stderr
        );
        assert_eq!(fs::read_to_string(folder.join(file)).unwrap(), "mine");
        assert!(!folder.join(script_name("config")).exists());
    }
}

#[test]
fn replaces_the_folder_of_an_interrupted_add() {
    let machine = machine_with(REGISTERS);
    let folder = machine.folder("me__App");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("half-copied"), "").unwrap();
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!folder.join("half-copied").exists());
}

#[test]
fn leaves_nothing_behind_when_registration_fails() {
    let machine = machine_with("echo cannot connect\nexit 1");
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("cannot connect"),
        "{}",
        outcome.stderr
    );
    assert!(
        outcome.stderr.contains("could not register"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn explains_missing_admin_access() {
    let machine = machine_with(REGISTERS);
    machine.github(TOKEN, 403, "{}");
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("you lack admin access"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn checks_for_an_existing_runner_before_asking_github() {
    let machine = machine_with(REGISTERS);
    machine.install("me__App", "mac-app");
    machine.github("/repos/me/App", 404, "{}");
    let outcome = machine.run(&["add", "me/App"]);
    assert!(
        outcome.stderr.contains("already has a runner"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn downloads_the_runner_app_when_there_is_none() {
    let machine = machine_with(REGISTERS);
    fs::remove_dir_all(machine.home()).unwrap();
    publish_app(&machine, "2.339.1");
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(machine.folder("me__App").join("bin/tool").is_file());
}

#[test]
fn stops_while_another_command_is_changing_runners() {
    let machine = machine_with(REGISTERS);
    let lock = fs::File::create(machine.home().join(".lock")).unwrap();
    lock.lock().unwrap();
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("another runnerpad command"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn shortens_a_name_that_is_too_long_for_github() {
    let machine = machine_with(REGISTERS);
    let repo = format!("me/{}", "a".repeat(100));
    machine.github_repo(&repo, true, "");
    let token = format!("POST /repos/{repo}/actions/runners/registration-token");
    machine.github(&token, 201, r#"{"token": "one-time-secret"}"#);
    machine.run(&["add", &repo]);
    let folder = machine.folder(&repo.replace('/', "__"));
    let arguments = fs::read_to_string(folder.join("arguments")).unwrap();
    let name = arguments
        .split(' ')
        .skip_while(|word| *word != "--name")
        .nth(1);
    let full_name = format!("{}-{}", host_name(), "a".repeat(100));
    assert_eq!(name.unwrap(), &full_name[..64]);
}

#[test]
fn a_malformed_repo_is_wrong_usage() {
    let outcome = machine_with(REGISTERS).run(&["add", "../App"]);
    assert_eq!(outcome.code, Some(2));
    assert!(
        outcome.stderr.contains("expected OWNER/REPO"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn works_with_a_relative_runner_folder() {
    let machine = machine_with(REGISTERS);
    let outcome = outcome(
        machine
            .command(&["add", "me/App"])
            .current_dir(machine.home())
            .env("RUNNERPAD_HOME", "."),
    );
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(machine.folder("me__App").join("arguments").is_file());
}

#[cfg(target_os = "linux")]
#[test]
fn a_failure_on_linux_says_how_to_install_missing_libraries() {
    let machine = machine_with("echo \"Libicu's dependencies is missing\"; exit 1");
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    let script = machine
        .home()
        .join("dist/current/bin/installdependencies.sh");
    let command = format!("sudo '{}'", script.display());
    assert!(outcome.stderr.contains(&command), "{}", outcome.stderr);
    assert!(outcome.stderr.contains("Fedora 45"), "{}", outcome.stderr);
}

#[cfg(target_os = "linux")]
#[test]
fn refuses_to_run_as_root() {
    use std::os::unix::fs::MetadataExt;
    let is_root = fs::metadata("/proc/self").unwrap().uid() == 0;
    let machine = machine_with(REGISTERS);
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(i32::from(is_root)), "{}", outcome.stderr);
    assert_eq!(outcome.stderr.contains("as root"), is_root);
    assert_eq!(machine.folder("me__App").exists(), !is_root);
}
