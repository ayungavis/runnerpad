#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread::sleep,
    time::{Duration, Instant},
};

use support::{Machine, runner_entry};
use tempfile::TempDir;

fn write_service_script(folder: &Path) {
    let template = fs::read_to_string(folder.join("bin/darwin.svc.sh.template")).unwrap();
    let name = format!("actions.runner.runnerpad-test.{}", std::process::id());
    let script = template
        .replace("{{SvcNameVar}}", &name)
        .replace("{{SvcDescription}}", "runnerpad test");
    fs::write(folder.join("svc.sh"), script).unwrap();
    let executable = Command::new("/bin/chmod")
        .arg("+x")
        .arg(folder.join("svc.sh"))
        .status();
    assert!(executable.unwrap().success());
}

fn systemctl(arguments: &[&str]) -> bool {
    let user = Command::new("id").arg("-u").output().unwrap().stdout;
    let user = String::from_utf8(user).unwrap();
    Command::new("systemctl")
        .arg("--user")
        .args(arguments)
        .env("XDG_RUNTIME_DIR", format!("/run/user/{}", user.trim()))
        .status()
        .is_ok_and(|status| status.success())
}

struct RealRunner {
    home: TempDir,
}

impl RealRunner {
    fn new() -> Self {
        let runner = Self {
            home: TempDir::new().unwrap(),
        };
        runner.succeeds(&["update"]);
        let folder = runner.folder();
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        let app = runner.home.path().join("dist/current/");
        let copied = Command::new("/bin/cp")
            .arg("-R")
            .arg(app)
            .arg(&folder)
            .status();
        assert!(copied.unwrap().success());
        fs::write(folder.join(".runner"), r#"{"agentName": "test"}"#).unwrap();
        fs::write(
            folder.join("bin/runsvc.sh"),
            "#!/bin/sh\ntrap 'kill $!; exit 0' TERM\n/bin/sleep 600 &\nwait\n",
        )
        .unwrap();
        if cfg!(target_os = "macos") {
            write_service_script(&folder);
        }
        runner
    }

    fn folder(&self) -> PathBuf {
        self.home.path().join("repos/me__App")
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_runnerpad"))
            .args(arguments)
            .env("RUNNERPAD_HOME", self.home.path())
            .env_remove("XDG_RUNTIME_DIR")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .output()
            .unwrap()
    }

    fn succeeds(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{arguments:?}: {stderr}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn was_set_up_by_an_older_version(&self) {
        self.succeeds(&["stop", "me/App"]);
        let service = service_file(&self.folder());
        if cfg!(target_os = "macos") {
            for key in ["KeepAlive", "ThrottleInterval"] {
                let removed = Command::new("plutil")
                    .args(["-remove", key])
                    .arg(&service)
                    .status();
                assert!(removed.unwrap().success());
            }
        } else {
            let unit = fs::read_to_string(&service).unwrap();
            let old = unit.replace("Restart=always\nRestartSec=60\n", "");
            assert_ne!(old, unit);
            fs::write(&service, old).unwrap();
            assert!(systemctl(&["daemon-reload"]));
        }
        self.succeeds(&["start", "me/App"]);
    }

    fn up(&self) {
        let github = Machine::new();
        github.github_repo("me/App", true, &runner_entry("test", "online"));
        let output = github
            .command(&["up", "me/App"])
            .env("PATH", env::var_os("PATH").unwrap())
            .env("HOME", env::home_dir().unwrap())
            .env("RUNNERPAD_HOME", self.home.path())
            .env_remove("XDG_RUNTIME_DIR")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
    }

    fn waits_for(&self, state: &str, seconds: u64) {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        while self.state() != state {
            assert!(Instant::now() < deadline, "never became {state}");
            sleep(Duration::from_millis(200));
        }
    }

    fn state(&self) -> String {
        self.succeeds(&["status", "me/App"])
            .trim()
            .replace("me/App service: ", "")
    }
}

impl Drop for RealRunner {
    fn drop(&mut self) {
        if !self.folder().join(".service").exists() {
            return;
        }
        if cfg!(target_os = "macos") {
            let _ = Command::new("./svc.sh")
                .arg("uninstall")
                .current_dir(self.folder())
                .status();
        } else {
            let file = service_file(&self.folder());
            systemctl(&["disable", "--now", &service_name(&file)]);
            let _ = fs::remove_file(file);
            systemctl(&["daemon-reload"]);
        }
    }
}

fn service_file(folder: &Path) -> PathBuf {
    let written = fs::read_to_string(folder.join(".service")).unwrap();
    env::home_dir()
        .unwrap()
        .join(".config/systemd/user")
        .join(written.trim())
}

fn service_name(file: &Path) -> String {
    let name = file.file_name().unwrap().to_str().unwrap();
    name.trim_end_matches(".plist").to_owned()
}

fn make_it_quit(service: &str) {
    let has_quit = if cfg!(target_os = "macos") {
        let stopped = Command::new("launchctl").args(["stop", service]).status();
        stopped.unwrap().success()
    } else {
        systemctl(&["kill", "--signal=SIGTERM", "--kill-whom=main", service])
    };
    assert!(has_quit);
}

#[test]
#[ignore = "installs a real login service; run it with make test-service on a CI machine"]
fn controls_a_real_service() {
    assert_eq!(env::var("CI").as_deref(), Ok("true"), "only run this on CI");
    let runner = RealRunner::new();
    assert_eq!(runner.state(), "not_installed");

    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");
    assert!(service_file(&runner.folder()).is_file());

    runner.succeeds(&["stop", "me/App"]);
    assert_eq!(runner.state(), "stopped");

    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");

    runner.was_set_up_by_an_older_version();
    runner.up();
    assert_eq!(runner.state(), "running");

    let name = service_name(&service_file(&runner.folder()));
    make_it_quit(&name);
    runner.waits_for("exited", 10);
    runner.waits_for("running", 90);

    make_it_quit(&name);
    runner.succeeds(&["stop", "me/App"]);
    sleep(Duration::from_secs(70));
    assert_eq!(runner.state(), "stopped");

    runner.succeeds(&["start", "me/App"]);
    make_it_quit(&name);
    runner.waits_for("exited", 10);
    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");
    let service = service_file(&runner.folder());
    runner.succeeds(&["remove", "me/App", "--local"]);
    assert!(!service.exists());
    assert!(!runner.folder().exists());
    assert!(!is_known(&service_name(&service)));
}

fn is_known(service: &str) -> bool {
    if cfg!(target_os = "macos") {
        let listed = Command::new("launchctl").args(["list", service]).output();
        listed.unwrap().status.success()
    } else {
        systemctl(&["cat", service])
    }
}
