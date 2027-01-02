#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "test support shared by several test files"
)]

pub mod release;
#[cfg(unix)]
pub mod scaling;
#[cfg(unix)]
pub mod services;

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

use tempfile::TempDir;

type Responses = Arc<Mutex<HashMap<String, Vec<Response>>>>;

#[derive(Clone)]
struct Response {
    status: u16,
    headers: String,
    body: Vec<u8>,
    missing_bytes: usize,
}

pub struct Machine {
    root: TempDir,
    api_url: String,
    responses: Responses,
    requested: Arc<Mutex<Vec<String>>>,
}

pub struct Outcome {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Machine {
    pub fn new() -> Self {
        let root = TempDir::new().unwrap();
        fs::create_dir(root.path().join("tools")).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api_url = format!("http://{}", listener.local_addr().unwrap());
        let responses = Responses::default();
        let served = Arc::clone(&responses);
        let requested = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requested);
        thread::spawn(move || {
            for stream in listener.incoming() {
                respond(&stream.unwrap(), &served, &log);
            }
        });
        let machine = Self {
            root,
            api_url,
            responses,
            requested,
        };
        #[cfg(target_os = "linux")]
        services::healthy_linux(&machine);
        machine
    }

    pub fn requests(&self, path: &str) -> usize {
        let requested = self.requested.lock().unwrap();
        requested.iter().filter(|seen| *seen == path).count()
    }

    pub fn home(&self) -> PathBuf {
        self.root.path().join("runner home")
    }

    pub fn folder(&self, folder: &str) -> PathBuf {
        self.home().join("repos").join(folder)
    }

    pub fn install(&self, folder: &str, agent_name: &str) -> PathBuf {
        let path = self.folder(folder);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join(".runner"),
            format!("\u{feff}{{\"agentId\": 1, \"agentName\": \"{agent_name}\"}}"),
        )
        .unwrap();
        path
    }

    pub fn install_app(&self, config: &str) {
        let app = self.home().join("dist/2.339.1");
        fs::create_dir_all(app.join("bin")).unwrap();
        executable(&app.join(script_name("config")), config);
        fs::write(app.join("bin/tool"), "tool").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            fs::write(app.join("bin/runsvc.sh"), "").unwrap();
            symlink("tool", app.join("bin/link")).unwrap();
            symlink("2.339.1", self.home().join("dist/current")).unwrap();
        }
        #[cfg(windows)]
        fs::write(self.home().join("dist/current"), "2.339.1").unwrap();
    }

    pub fn user_home(&self) -> PathBuf {
        self.root.path().join("user home")
    }

    pub fn units(&self) -> PathBuf {
        self.user_home().join(".config/systemd/user")
    }

    pub fn install_service(&self, folder: &str) {
        fs::write(
            self.folder(folder).join(".service"),
            if cfg!(target_os = "linux") {
                "actions.runner.me-App.mac-app.service\n"
            } else {
                "/Users/me/Library/LaunchAgents/actions.runner.me-App.mac-app.plist\n"
            },
        )
        .unwrap();
        fs::create_dir_all(self.units()).unwrap();
        fs::write(
            self.units().join("actions.runner.me-App.mac-app.service"),
            "",
        )
        .unwrap();
    }

    pub fn github(&self, path: &str, status: u16, body: &str) {
        self.responses.lock().unwrap().insert(
            path.to_owned(),
            vec![Response::new(status, body.as_bytes())],
        );
    }

    pub fn github_with_headers(
        &self,
        path: &str,
        status: u16,
        headers: &[(&str, &str)],
        body: &str,
    ) {
        let headers: Vec<_> = headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}\r\n"))
            .collect();
        let response = Response {
            headers: headers.concat(),
            ..Response::new(status, body.as_bytes())
        };
        self.responses
            .lock()
            .unwrap()
            .insert(path.to_owned(), vec![response]);
    }

    pub fn github_then(&self, path: &str, status: u16, body: impl AsRef<[u8]>) {
        self.responses
            .lock()
            .unwrap()
            .get_mut(path)
            .unwrap()
            .push(Response::new(status, body.as_ref()));
    }

    pub fn download(&self, path: &str, body: &[u8], missing_bytes: usize) -> String {
        let response = Response {
            missing_bytes,
            ..Response::new(200, body)
        };
        self.responses
            .lock()
            .unwrap()
            .insert(path.to_owned(), vec![response]);
        format!("{}{path}", self.api_url)
    }

    pub fn github_repo(&self, repo: &str, private: bool, runners: &str) {
        self.github(
            &format!("/repos/{repo}"),
            200,
            &format!("{{\"private\": {private}}}"),
        );
        self.github(&runners_path(repo, 1), 200, &runners_body(runners));
    }

    #[cfg(unix)]
    pub fn tool(&self, name: &str, script: &str) {
        executable(&self.tools().join(name), script);
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_runnerpad"));
        command
            .args(arguments)
            .env("PATH", self.tools())
            .env("HOME", self.user_home())
            .env("RUNNERPAD_HOME", self.home())
            .env("GITHUB_API_URL", &self.api_url)
            .env("GH_TOKEN", "good-token")
            .env("NO_COLOR", "1");
        command
    }

    pub fn run(&self, arguments: &[&str]) -> Outcome {
        outcome(&mut self.command(arguments))
    }

    pub fn tools(&self) -> PathBuf {
        Path::join(self.root.path(), "tools")
    }
}

static STARTING_OR_WRITING_PROGRAMS: Mutex<()> = Mutex::new(());

pub fn start(command: &mut Command) -> Child {
    let _guard = STARTING_OR_WRITING_PROGRAMS.lock();
    command.spawn().unwrap()
}

#[cfg(unix)]
pub fn executable(path: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let _guard = STARTING_OR_WRITING_PROGRAMS.lock();
    fs::write(path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(windows)]
pub fn executable(path: &Path, script: &str) {
    let _guard = STARTING_OR_WRITING_PROGRAMS.lock();
    let script = script.replace('\n', "\r\n");
    fs::write(path, format!("@echo off\r\n{script}\r\n")).unwrap();
}

pub fn script_name(name: &str) -> String {
    let extension = if cfg!(windows) { "cmd" } else { "sh" };
    format!("{name}.{extension}")
}

pub fn outcome(command: &mut Command) -> Outcome {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = start(command).wait_with_output().unwrap();
    Outcome {
        code: output.status.code(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

pub fn host_name() -> String {
    if cfg!(target_os = "macos") {
        return "My-Mac".to_owned();
    }
    if cfg!(windows) {
        return std::env::var("COMPUTERNAME").unwrap();
    }
    let name = fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
    name.trim().to_owned()
}

pub fn runners_path(repo: &str, page: u32) -> String {
    format!("/repos/{repo}/actions/runners?per_page=100&page={page}")
}

pub fn runners_body(runners: &str) -> String {
    format!("{{\"total_count\": 1, \"runners\": [{runners}]}}")
}

pub fn runner_entry(name: &str, status: &str) -> String {
    format!(
        "{{\"id\": 1, \"name\": \"{name}\", \"os\": \"macOS\", \"status\": \"{status}\", \
         \"busy\": false, \"labels\": [{{\"name\": \"self-hosted\"}}, {{\"name\": \"app\"}}]}}"
    )
}

impl Response {
    fn new(status: u16, body: &[u8]) -> Self {
        Self {
            status,
            headers: String::new(),
            body: body.to_owned(),
            missing_bytes: 0,
        }
    }
}

fn respond(mut stream: &TcpStream, responses: &Responses, requested: &Mutex<Vec<String>>) {
    let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
    let Some(request) = lines.next() else { return };
    let logins: Vec<_> = lines
        .take_while(|line| !line.is_empty())
        .filter(|line| line.to_ascii_lowercase().starts_with("authorization:"))
        .collect();
    let path = request.split(' ').nth(1).unwrap();
    let path = if request.starts_with("POST ") {
        format!("POST {path}")
    } else {
        path.to_owned()
    };
    requested.lock().unwrap().push(path.clone());
    let is_allowed = if path.starts_with("/download/") {
        logins.is_empty()
    } else {
        logins.len() == 1 && logins[0].eq_ignore_ascii_case("authorization: Bearer good-token")
    };
    let response = if is_allowed {
        responses.lock().unwrap().get_mut(&path).map(|queued| {
            if queued.len() > 1 {
                queued.remove(0)
            } else {
                queued[0].clone()
            }
        })
    } else {
        Some(Response::new(401, b"{}"))
    }
    .unwrap_or_else(|| Response::new(404, b"{}"));
    let location = if response.status == 301 {
        format!("Location: {}\r\n", String::from_utf8_lossy(&response.body))
    } else {
        String::new()
    };
    let mut message = format!(
        "HTTP/1.1 {} Status\r\n{location}{}Content-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        response.headers,
        response.body.len() + response.missing_bytes
    )
    .into_bytes();
    message.extend_from_slice(&response.body);
    let _client_may_hang_up_early = stream.write_all(&message);
}
