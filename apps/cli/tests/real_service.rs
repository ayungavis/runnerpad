#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use tempfile::TempDir;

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
            "#!/bin/sh\nexec /bin/sleep 600\n",
        )
        .unwrap();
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
        runner
    }

    fn folder(&self) -> PathBuf {
        self.home.path().join("repos/me__App")
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_runnerpad"))
            .args(arguments)
            .env("RUNNERPAD_HOME", self.home.path())
            .output()
            .unwrap()
    }

    fn succeeds(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{arguments:?}: {stderr}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn state(&self) -> String {
        self.succeeds(&["status", "me/App"])
            .trim()
            .replace("me/App service: ", "")
    }
}

impl Drop for RealRunner {
    fn drop(&mut self) {
        if self.folder().join(".service").exists() {
            let _ = Command::new("./svc.sh")
                .arg("uninstall")
                .current_dir(self.folder())
                .status();
        }
    }
}

fn plist(folder: &Path) -> PathBuf {
    PathBuf::from(fs::read_to_string(folder.join(".service")).unwrap().trim())
}

#[test]
#[ignore = "installs a real login service; run it with make test-service on a CI machine"]
fn controls_a_real_service() {
    assert_eq!(env::var("CI").as_deref(), Ok("true"), "only run this on CI");
    let runner = RealRunner::new();
    assert_eq!(runner.state(), "not_installed");

    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");
    assert!(plist(&runner.folder()).is_file());

    runner.succeeds(&["stop", "me/App"]);
    assert_eq!(runner.state(), "stopped");

    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");

    let label = plist(&runner.folder());
    let label = label.file_stem().unwrap().to_str().unwrap();
    let stopped = Command::new("launchctl").args(["stop", label]).status();
    assert!(stopped.unwrap().success());
    for _ in 0..100 {
        if runner.state() == "exited" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(runner.state(), "exited");

    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");
    let service = plist(&runner.folder());
    runner.succeeds(&["remove", "me/App", "--local"]);
    assert!(!service.exists());
    assert!(!runner.folder().exists());
    let label = service.file_stem().unwrap().to_str().unwrap();
    let listed = Command::new("launchctl").args(["list", label]).output();
    assert!(!listed.unwrap().status.success());
}
