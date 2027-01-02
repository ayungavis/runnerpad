#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use support::{Machine, Outcome, host_name, outcome, runner_entry};
use tempfile::TempDir;

const NEW_CONSOLE: u32 = 0x10;

const LISTENER: &str = r#"using System; using System.IO; using System.Threading;
class Listener {
    static string folder = AppDomain.CurrentDomain.BaseDirectory + "..\\";
    static void Log(string line) { File.AppendAllText(folder + "log", line + "\n"); }
    static int Main(string[] args) {
        if (args[0] == "configure") {
            string name = args[Array.IndexOf(args, "--name") + 1];
            File.WriteAllText(folder + ".runner", "{\"agentName\": \"" + name + "\"}");
            return 0;
        }
        if (args[0] == "remove") return File.Exists(folder + ".service") ? 1 : 0;
        Log("start " + System.Diagnostics.Process.GetCurrentProcess().PriorityClass + " " + Environment.GetEnvironmentVariable("PSExecutionPolicyPreference"));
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
$listener = if ($env:PROCESS_ID) { Get-Process -Id $env:PROCESS_ID } else {
    Get-Process Runner.Listener | Where-Object { $_.Path.Contains($env:HOME_NAME) }
}
[void][Test.Console]::FreeConsole()
if (-not [Test.Console]::AttachConsole($listener.Id)) { exit 3 }
[void][Test.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
if (-not [Test.Console]::GenerateConsoleCtrlEvent(0, 0)) { exit 4 }
Start-Sleep 1"#;

fn write_listener(app: &Path) {
    let source = app.join("Listener.cs");
    fs::write(&source, LISTENER).unwrap();
    let program = app.join(r"bin\Runner.Listener.exe");
    let output = Command::new(r"C:\Windows\Microsoft.NET\Framework\v4.0.30319\csc.exe")
        .arg("/nologo")
        .arg(format!("/out:{}", program.display()))
        .arg(source)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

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
        write_listener(&folder);
        runner
    }

    fn folder(&self) -> PathBuf {
        self.home.path().join("repos/me__App")
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_runnerpad"));
        command
            .args(arguments)
            .env("RUNNERPAD_HOME", self.home.path());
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
    assert_eq!(runner.log(), ["start Normal RemoteSigned", "asked to stop"]);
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
        .env("HOME_NAME", runner.home.path().file_name().unwrap())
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

#[test]
#[ignore = "opens a console; run it on a CI machine"]
fn ctrl_c_lets_a_registration_finish() {
    assert_eq!(env::var("CI").as_deref(), Ok("true"), "only run this on CI");
    let machine = Machine::new();
    machine.install_app(
        "echo x>registering\nping -n 15 127.0.0.1 >nul\necho {\"agentName\": \"pc-app\"}>.runner",
    );
    machine.github_repo("me/App", true, "");
    machine.github(
        "POST /repos/me/App/actions/runners/registration-token",
        201,
        r#"{"token": "one-time-secret"}"#,
    );
    let mut child = Program(
        with_real_programs(&machine, &["add", "me/App"])
            .creation_flags(NEW_CONSOLE)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let folder = machine.folder("me__App");
    within(20, "registration", || folder.join("registering").is_file());
    let sent = Command::new("powershell")
        .args(["-NoProfile", "-Command", SEND_CTRL_C])
        .env("PROCESS_ID", child.0.id().to_string())
        .status();
    assert!(sent.unwrap().success());
    let mut code = None;
    within(40, "the end of runnerpad", || {
        code = child.0.try_wait().unwrap();
        code.is_some()
    });
    assert_eq!(code.unwrap().code(), Some(130));
    assert!(folder.join(".runner").is_file());
}

fn with_real_programs(machine: &Machine, arguments: &[&str]) -> Command {
    let mut command = machine.command(arguments);
    command.env("PATH", env::var_os("PATH").unwrap());
    command
}

fn run(machine: &Machine, arguments: &[&str]) -> Outcome {
    let outcome = outcome(&mut with_real_programs(machine, arguments));
    assert_eq!(outcome.code, Some(0), "{arguments:?}: {}", outcome.stderr);
    outcome
}

fn has_task(agent_name: &str) -> bool {
    Command::new("schtasks")
        .args(["/query", "/tn"])
        .arg(format!(r"\runnerpad\actions.runner.me-App.{agent_name}"))
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
#[ignore = "creates real scheduled tasks; run it on a CI machine"]
fn manages_several_runners() {
    assert_eq!(env::var("CI").as_deref(), Ok("true"), "only run this on CI");
    let machine = Machine::new();
    let names = [
        format!("{}-app", host_name()),
        format!("{}-app-2", host_name()),
    ];
    let online = names.each_ref().map(|name| runner_entry(name, "online"));
    machine.github_repo("me/App", true, &online.join(","));
    for kind in ["registration", "remove"] {
        let path = format!("POST /repos/me/App/actions/runners/{kind}-token");
        machine.github(&path, 201, r#"{"token": "one-time-secret"}"#);
    }
    let updated = with_real_programs(&machine, &["update"])
        .env("GITHUB_API_URL", "https://api.github.com")
        .env("GH_TOKEN", env::var_os("GH_TOKEN").unwrap())
        .status();
    assert!(updated.unwrap().success());
    let dist = machine.home().join("dist");
    write_listener(&dist.join(fs::read_to_string(dist.join("current")).unwrap()));
    let folders = [machine.folder("me__App"), machine.folder("2/me__App")];
    let starts = |folder: &PathBuf| {
        let log = fs::read_to_string(folder.join("log")).unwrap_or_default();
        log.lines().filter(|line| line.starts_with("start")).count()
    };

    let up = run(&machine, &["up", "me/App", "--count", "2"]);
    assert!(up.stdout.starts_with("Online (2 runners)."));
    for folder in &folders {
        within(60, "first start", || starts(folder) == 1);
        fs::create_dir_all(folder.join("_work/App")).unwrap();
        fs::write(folder.join("_work/App/build"), vec![1; 3_000_000]).unwrap();
    }
    run(&machine, &["up", "me/App"]);
    let doctor = run(&machine, &["doctor"]);
    assert!(!doctor.stdout.contains("restart"), "{}", doctor.stdout);

    let clean = run(&machine, &["clean"]);
    assert!(clean.stdout.contains("Freed 6 MB in total"));
    for folder in &folders {
        within(60, "start after clean", || starts(folder) == 2);
        assert_eq!(fs::read_dir(folder.join("_work")).unwrap().count(), 0);
    }

    run(&machine, &["remove", "me/App", "--instance", "2"]);
    assert!(!folders[1].exists() && !has_task(&names[1]));
    assert!(has_task(&names[0]));
    run(&machine, &["remove", "me/App", "--all"]);
    assert!(!folders[0].exists() && !has_task(&names[0]));
}
