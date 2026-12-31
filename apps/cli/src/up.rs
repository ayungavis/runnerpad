use std::{
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

use runner::{
    GitHub, GitHubError, GitHubStatus, InstalledRunner, Level, OncePerRepo, Platform, RepoName,
    check_space, inspect, missing_instances,
};
use runner_adapters::{GitHubApi, RunnerHome, SystemServices, available_space};
use serde::Serialize;

use crate::{add, error::CliError, service};

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub count: usize,
    pub allow_public: bool,
    pub timeout: Duration,
    pub json: bool,
}

#[derive(Serialize)]
struct Ready {
    repo: String,
    status: GitHubStatus,
    runs_on: [String; 3],
    runners: Vec<ReadyRunner>,
}

#[derive(Serialize)]
struct ReadyRunner {
    instance: u32,
    name: String,
    status: GitHubStatus,
}

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
    options: Options,
) -> Result<(), CliError> {
    writeln!(io::stderr().lock(), "Setting up the runner for {repo}")?;
    let lock = home.lock()?;
    let mut runners = registered(home, repo)?;
    let repo = &runners
        .first()
        .map_or_else(|| repo.clone(), |runner| runner.repo.clone());
    add::check_visibility(github, repo, options.allow_public)?;
    check_registrations(&runners, github)?;
    for runner in &runners {
        let updated = service::update(runner, github);
        service::start_runner(home, runner)?;
        updated?;
    }
    let present: Vec<_> = runners.iter().map(|runner| runner.instance).collect();
    let missing = missing_instances(&present, options.count);
    if !missing.is_empty() {
        warn_about_space(home)?;
        let token = add::prepare(home, github, platform, repo)?;
        for instance in missing {
            home.register(repo, instance, &token)?;
            service::start_runner(home, &service::find_one(home, repo, Some(instance), "")?)?;
        }
        runners = registered(home, repo)?;
    }
    service::keep_after_logout()?;
    drop(lock);
    writeln!(
        io::stderr().lock(),
        "Waiting for GitHub to see {repo} online"
    )?;
    wait_until_online(&runners, github, options.timeout)?;
    print_ready(platform, repo, runners, options.json)?;
    Ok(())
}

fn registered(home: &RunnerHome, repo: &RepoName) -> Result<Vec<InstalledRunner>, CliError> {
    let mut runners = home.find_all(repo)?;
    runners.retain(|runner| runner.agent_name.is_some());
    Ok(runners)
}

fn check_registrations(runners: &[InstalledRunner], github: &impl GitHub) -> Result<(), CliError> {
    let github = OncePerRepo::new(github);
    for runner in runners {
        if read_status(runner, &github)? == GitHubStatus::NotRegistered {
            return Err(CliError::LostRegistration {
                runner: runner.title(),
                fix: runner.register_again(),
            });
        }
    }
    Ok(())
}

fn warn_about_space(home: &RunnerHome) -> io::Result<()> {
    let Ok(bytes) = available_space(home.path()) else {
        return Ok(());
    };
    let check = check_space(bytes);
    if check.level == Level::Ok {
        return Ok(());
    }
    let fix = check.fix.unwrap_or_default();
    writeln!(io::stderr().lock(), "warning: {}; {fix}", check.message)
}

fn print_ready(
    platform: Platform,
    repo: &RepoName,
    runners: Vec<InstalledRunner>,
    json: bool,
) -> io::Result<()> {
    let runs_on = add::runs_on(platform, repo);
    let mut stdout = io::stdout().lock();
    if json {
        let ready = Ready {
            repo: repo.to_string(),
            status: GitHubStatus::Online,
            runs_on,
            runners: runners
                .into_iter()
                .map(|runner| ReadyRunner {
                    instance: runner.instance,
                    name: runner.agent_name.unwrap_or_default(),
                    status: GitHubStatus::Online,
                })
                .collect(),
        };
        serde_json::to_writer(&mut stdout, &ready)?;
        writeln!(stdout)
    } else {
        let count = match runners.len() {
            1 => String::new(),
            count => format!(" ({count} runners)"),
        };
        let runs_on = runs_on.join(", ");
        writeln!(
            stdout,
            "Online{count}. In {repo}'s workflow use:  runs-on: [{runs_on}]"
        )
    }
}

fn wait_until_online(
    runners: &[InstalledRunner],
    github: &impl GitHub,
    timeout: Duration,
) -> Result<(), CliError> {
    let deadline = Instant::now() + timeout;
    loop {
        let Some(offline) = first_offline(runners, github)? else {
            return Ok(());
        };
        if Instant::now() >= deadline {
            return Err(CliError::NotOnline {
                runner: offline.title(),
                logs: offline.folder.join("_diag"),
            });
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn first_offline<'a>(
    runners: &'a [InstalledRunner],
    github: &impl GitHub,
) -> Result<Option<&'a InstalledRunner>, CliError> {
    let github = OncePerRepo::new(github);
    for runner in runners {
        if read_status(runner, &github)? != GitHubStatus::Online {
            return Ok(Some(runner));
        }
    }
    Ok(None)
}

fn read_status(runner: &InstalledRunner, github: &impl GitHub) -> Result<GitHubStatus, CliError> {
    let report = inspect(runner.clone(), github, &SystemServices);
    match report.error {
        Some(error @ (GitHubError::Unauthorized | GitHubError::NoAccess)) => Err(error.into()),
        _ => Ok(report.status),
    }
}
