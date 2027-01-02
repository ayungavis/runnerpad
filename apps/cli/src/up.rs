use std::{
    io, thread,
    time::{Duration, Instant},
};

use runner::{
    GitHub, GitHubError, GitHubStatus, InstalledRunner, Level, OncePerRepo, Platform, RepoName,
    check_space, inspect, missing_instances,
};
use runner_adapters::{GitHubApi, RunnerHome, SystemServices, UnfinishedStep, available_space};
use serde::Serialize;

use crate::{add, error::CliError, output, service};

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
    output::message(format_args!("Setting up the runner for {repo}"))?;
    service::check_manager()?;
    let lock = home.lock()?;
    let mut runners = registered(home, repo)?;
    let repo = &runners
        .first()
        .map_or_else(|| repo.clone(), |runner| runner.repo.clone());
    add::check_visibility(github, repo, options.allow_public)?;
    check_registrations(&runners, github)?;
    let total = runners.len().max(options.count);
    for runner in &runners {
        let step = UnfinishedStep::begin();
        let updated = service::update(runner, github);
        service::start_with_progress(home, runner, &service::label(runner, total))?;
        updated?;
        drop(step);
    }
    let present: Vec<_> = runners.iter().map(|runner| runner.instance).collect();
    let missing = missing_instances(&present, options.count);
    if !missing.is_empty() {
        warn_about_space(home)?;
        let token = add::prepare(home, github, platform, repo)?;
        for instance in missing {
            let label = if total > 1 {
                format!(" (#{instance})")
            } else {
                String::new()
            };
            add::register(home, repo, instance, &token, &label)?;
            let runner = service::find_one(home, repo, Some(instance), "")?;
            service::start_with_progress(home, &runner, &label)?;
        }
        runners = registered(home, repo)?;
    }
    service::keep_after_logout()?;
    drop(lock);
    output::begin_slow("Waiting for GitHub to see it online")?;
    let started = Instant::now();
    wait_until_online(&runners, github, options.timeout)?;
    let waited = match started.elapsed().as_secs() {
        0 => String::new(),
        1 => " after 1 second".to_owned(),
        seconds => format!(" after {seconds} seconds"),
    };
    output::done(format_args!("Connected to GitHub{waited}"))?;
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
        if read_status(runner, &github)?.0 == GitHubStatus::NotRegistered {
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
    output::warning(format_args!("{}; {fix}", check.message))
}

fn print_ready(
    platform: Platform,
    repo: &RepoName,
    runners: Vec<InstalledRunner>,
    json: bool,
) -> io::Result<()> {
    let runs_on = add::runs_on(platform, repo);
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
        output::json(&ready)
    } else {
        let count = match runners.len() {
            1 => String::new(),
            count => format!(" ({count} runners)"),
        };
        let runs_on = runs_on.join(", ");
        output::result(format_args!(
            "Online{count}. In {repo}'s workflow use:\n  runs-on: [{runs_on}]"
        ))
    }
}

fn wait_until_online(
    runners: &[InstalledRunner],
    github: &impl GitHub,
    timeout: Duration,
) -> Result<(), CliError> {
    let deadline = Instant::now() + timeout;
    loop {
        let Some((offline, error)) = first_offline(runners, github)? else {
            return Ok(());
        };
        if Instant::now() >= deadline {
            if let Some(error) = error {
                return Err(error.into());
            }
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
) -> Result<Option<(&'a InstalledRunner, Option<GitHubError>)>, CliError> {
    let github = OncePerRepo::new(github);
    for runner in runners {
        let (status, error) = read_status(runner, &github)?;
        if status != GitHubStatus::Online {
            return Ok(Some((runner, error)));
        }
    }
    Ok(None)
}

fn read_status(
    runner: &InstalledRunner,
    github: &impl GitHub,
) -> Result<(GitHubStatus, Option<GitHubError>), CliError> {
    let report = inspect(runner.clone(), github, &SystemServices);
    match report.error {
        Some(error) if !error.is_temporary() => Err(error.into()),
        error => Ok((report.status, error)),
    }
}
