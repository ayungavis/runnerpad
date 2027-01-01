#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tempfile::TempDir;

const NEW_CONSOLE: u32 = 0x10;

const LISTENER: &str = r#"using System; using System.IO; using System.Threading;
class Listener {
    static string folder = AppDomain.CurrentDomain.BaseDirectory + "..\\";
    static void Log(string line) { File.AppendAllText(folder + "log", line + "\n"); }
    static int Main() {
        Log("start " + System.Diagnostics.Process.GetCurrentProcess().PriorityClass);
        bool stop = false;
        Console.CancelKeyPress += (sender, key) => { key.Cancel = true; stop = !File.Exists(folder + "stubborn"); };
        while (!stop && !File.Exists(folder + "quit")) Thread.Sleep(100);
        File.Delete(folder + "quit");
        if (stop) { Thread.Sleep(2000); Log("asked to stop"); }
        return 0;
    }
}"#;

const SEND_CTRL_C: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -Name Console -Namespace Test -MemberDefinition '
[DllImport("kernel32.dll")] public static extern bool FreeConsole();
[DllImport("kernel32.dll")] public static extern bool AttachConsole(int process);
[DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool ignore);
[DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(int kind, int group);'
$listener = Get-Process Runner.Listener | Where-Object { $_.Path -like "*me__App*" }
[void][Test.Console]::FreeConsole()
if (-not [Test.Console]::AttachConsole($listener.Id)) { exit 3 }
[void][Test.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
if (-not [Test.Console]::GenerateConsoleCtrlEvent(0, 0)) { exit 4 }
Start-Sleep 1"#;

struct RealRunner {
    home: TempDir,
}

impl RealRunner {
    fn new() -> Self {
        assert_eq!(env::var("CI").as_deref(), Ok("true"), "only run this on CI");
        let runner = Self {
            home: tempfile::Builder::new()
                .prefix("runners & \u{f6} ")
                .tempdir()
                .unwrap(),
        };
        runner.succeeds(&["update"]);
        let dist = runner.home.path().join("dist");
        let version = fs::read_to_string(dist.join("current")).unwrap();
        let folder = runner.folder();
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        fs::rename(dist.join(version), &folder).unwrap();
        fs::write(folder.join(".runner"), r#"{"agentName": "test"}"#).unwrap();
        runner.replace_listener();
        runner
    }

    fn replace_listener(&self) {
        let source = self.folder().join("Listener.cs");
        fs::write(&source, LISTENER).unwrap();
        let program = self.folder().join(r"bin\Runner.Listener.exe");
        let output = Command::new(r"C:\Windows\Microsoft.NET\Framework\v4.0.30319\csc.exe")
            .arg("/nologo")
            .arg(format!("/out:{}", program.display()))
            .arg(source)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    fn folder(&self) -> PathBuf {
        self.home.path().join("repos/me__App")
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_runnerpad"));
        command
            .args(arguments)
            .env("RUNNERPAD_HOME", self.home.path())
            .env("RUNNERPAD_EXPERIMENTAL", "windows");
        command
    }

    fn succeeds(&self, arguments: &[&str]) -> String {
        let output = self.command(arguments).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{arguments:?}: {stderr}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn state(&self) -> String {
        self.succeeds(&["status", "me/App"])
            .trim()
            .replace("me/App service: ", "")
    }

    fn log(&self) -> Vec<String> {
        let log = fs::read_to_string(self.folder().join("log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }

    fn starts(&self) -> usize {
        let log = self.log();
        log.iter().filter(|line| line.starts_with("start")).count()
    }

    fn is_unused(&self) -> bool {
        let moved = self.home.path().join("moved");
        fs::rename(self.folder(), &moved)
            .and_then(|()| fs::rename(&moved, self.folder()))
            .is_ok()
    }

    fn quits(&self) {
        let second = || {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
            now.as_secs() % 60
        };
        within(60, "the start of a minute", || (3..35).contains(&second()));
        fs::write(self.folder().join("quit"), "").unwrap();
    }
}

impl Drop for RealRunner {
    fn drop(&mut self) {
        let Ok(task) = fs::read_to_string(self.folder().join(".service")) else {
            return;
        };
        let _ = self.command(&["stop", "me/App"]).status();
        let _ = Command::new("schtasks")
            .args(["/delete", "/f", "/tn"])
            .arg(format!(r"\runnerpad\{}", task.trim()))
            .status();
    }
}

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = Command::new("taskkill")
            .args(["/t", "/f", "/pid", &self.0.id().to_string()])
            .stdout(Stdio::null())
            .status();
    }
}

fn within(seconds: u64, what: &str, mut is_done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !is_done() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        sleep(Duration::from_millis(200));
    }
}

#[test]
#[ignore = "creates a real scheduled task; run it on a CI machine"]
fn controls_a_real_task() {
    let runner = RealRunner::new();
    assert_eq!(runner.state(), "not_installed");

    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");
    within(60, "first start", || runner.starts() == 1);
    runner.succeeds(&["start", "me/App"]);

    runner.succeeds(&["stop", "me/App"]);
    assert_eq!(runner.state(), "stopped");
    assert_eq!(runner.log(), ["start Normal", "asked to stop"]);
    assert!(runner.is_unused());

    runner.succeeds(&["start", "me/App"]);
    within(60, "second start", || runner.starts() == 2);
    runner.quits();
    within(10, "exited", || runner.state() == "exited");
    within(120, "automatic restart", || runner.starts() == 3);
    assert_eq!(runner.state(), "running");

    runner.quits();
    within(10, "exited", || runner.state() == "exited");
    runner.succeeds(&["start", "me/App"]);
    assert_eq!(runner.state(), "running");
    within(60, "start while waiting", || runner.starts() == 4);

    runner.quits();
    runner.succeeds(&["stop", "me/App"]);
    sleep(Duration::from_secs(70));
    assert_eq!(runner.state(), "stopped");
    assert_eq!(runner.starts(), 4);

    fs::write(runner.folder().join("stubborn"), "").unwrap();
    runner.succeeds(&["start", "me/App"]);
    within(60, "start of a stubborn runner", || runner.starts() == 5);
    runner.succeeds(&["stop", "me/App"]);
    assert_eq!(runner.state(), "stopped");
    assert!(runner.is_unused());
}

#[test]
#[ignore = "opens a console; run it on a CI machine"]
fn run_lets_the_runner_finish_when_interrupted() {
    let runner = RealRunner::new();
    let mut child = Program(
        runner
            .command(&["run", "me/App"])
            .creation_flags(NEW_CONSOLE)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    within(60, "start", || runner.starts() == 1);
    let sent = Command::new("powershell")
        .args(["-NoProfile", "-Command", SEND_CTRL_C])
        .status();
    assert!(sent.unwrap().success());
    let is_alive = child.0.try_wait().unwrap().is_none();
    let has_ended_cleanly = runner.log().len() == 2;
    assert!(
        is_alive || has_ended_cleanly,
        "runnerpad left before the runner"
    );
    within(10, "a clean end", || runner.log().len() == 2);
    within(10, "the end of runnerpad", || {
        child.0.try_wait().unwrap().is_some()
    });
}
