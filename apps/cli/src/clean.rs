use runner::{GitHub, GitHubStatus, InstalledRunner, RepoName, ServiceState, inspect};
use runner_adapters::{RunnerHome, SystemServices, UnfinishedStep, WorkFolder};
use serde::Serialize;

use crate::{error::CliError, list::human_size, output, service};

const FAILED: &str = "failed";
const WOULD_CLEAN: &str = "would_clean";

enum Outcome {
    Freed(u64),
    Empty,
    Skipped(&'static str),
}

#[derive(Serialize)]
struct Report {
    dry_run: bool,
    total_bytes: u64,
    runners: Vec<Cleaned>,
}

#[derive(Serialize)]
struct Cleaned {
    repo: String,
    instance: u32,
    result: &'static str,
    bytes: u64,
    reason: Option<String>,
}

pub fn run(
    home: &RunnerHome,
    github: &impl GitHub,
    repo: Option<&RepoName>,
    instance: Option<u32>,
    is_dry_run: bool,
    json: bool,
) -> Result<(), CliError> {
    let _lock = if is_dry_run { None } else { Some(home.lock()?) };
    let runners = match repo {
        Some(repo) => service::find_all(home, repo, instance)?,
        None => home.installed()?,
    };
    let titles = runners.iter().map(|runner| runner.title().chars().count());
    let width = titles.max().unwrap_or(0);
    let mut report = Report {
        dry_run: is_dry_run,
        total_bytes: 0,
        runners: Vec::new(),
    };
    for runner in &runners {
        let cleaned = describe(runner, clean(home, github, runner, is_dry_run), is_dry_run);
        report.total_bytes += cleaned.bytes;
        let title = runner.title();
        match &cleaned.reason {
            Some(reason) if cleaned.result == FAILED => {
                output::warning(format_args!("{title}: {reason}"))?;
            }
            _ if !json => output::result(format_args!("{title:<width$}  {}", text(&cleaned)))?,
            _ => {}
        }
        report.runners.push(cleaned);
    }
    print_total(&report, json)?;
    let failures = report.runners.iter().filter(|r| r.result == FAILED).count();
    if failures == 0 {
        Ok(())
    } else {
        Err(CliError::NotCleaned(failures))
    }
}

fn describe(
    runner: &InstalledRunner,
    outcome: Result<Outcome, CliError>,
    is_dry_run: bool,
) -> Cleaned {
    let (result, bytes, reason) = match outcome {
        Ok(Outcome::Freed(bytes)) if is_dry_run => (WOULD_CLEAN, bytes, None),
        Ok(Outcome::Freed(bytes)) => ("cleaned", bytes, None),
        Ok(Outcome::Empty) => ("empty", 0, None),
        Ok(Outcome::Skipped(reason)) => ("skipped", 0, Some(reason.to_owned())),
        Err(error) => (FAILED, 0, Some(output::with_causes(&error))),
    };
    Cleaned {
        repo: runner.repo.to_string(),
        instance: runner.instance,
        result,
        bytes,
        reason,
    }
}

fn text(cleaned: &Cleaned) -> String {
    match (&cleaned.reason, cleaned.result) {
        (Some(reason), _) => format!("skipped: {reason}"),
        (None, "empty") => "nothing to clean".to_owned(),
        (None, WOULD_CLEAN) => format!("would free {}", human_size(cleaned.bytes)),
        (None, _) => format!("freed {}", human_size(cleaned.bytes)),
    }
}

fn print_total(report: &Report, json: bool) -> std::io::Result<()> {
    if json {
        return output::json(report);
    }
    if report.runners.is_empty() {
        return output::message("No runners yet, so there is nothing to clean");
    }
    if report.runners.len() == 1 {
        return Ok(());
    }
    let freed = if report.dry_run {
        "Would free"
    } else {
        "Freed"
    };
    let total = human_size(report.total_bytes);
    output::result(format_args!("{freed} {total} in total"))
}

fn clean(
    home: &RunnerHome,
    github: &impl GitHub,
    runner: &InstalledRunner,
    is_dry_run: bool,
) -> Result<Outcome, CliError> {
    let work = WorkFolder::of(runner);
    let not_cleaned = |source| CliError::Clean {
        path: work.path().to_owned(),
        source,
    };
    let size = work.size().map_err(not_cleaned)?;
    if size == 0 {
        return Ok(Outcome::Empty);
    }
    let report = inspect(runner.clone(), github, &SystemServices);
    if let Some(error) = report.error {
        return Err(error.into());
    }
    let is_running = report.service == ServiceState::Running;
    if report.busy == Some(true) {
        return Ok(Outcome::Skipped("it is running a job"));
    }
    if report.service == ServiceState::Unknown {
        return Ok(Outcome::Skipped("its service could not be checked"));
    }
    if report.status == GitHubStatus::Online && !is_running {
        return Ok(Outcome::Skipped(
            "its service is stopped but GitHub sees it online; \
             stop it if it runs in a terminal, or try again in a minute",
        ));
    }
    if is_dry_run {
        return Ok(Outcome::Freed(size));
    }
    work.empty_trash().map_err(not_cleaned)?;
    let stopped = UnfinishedStep::begin();
    if is_running {
        service::ensure_stopped(runner)?;
    }
    let moved = work.move_to_trash();
    if is_running {
        service::start_runner(home, runner)?;
    }
    drop(stopped);
    moved
        .and_then(|()| work.empty_trash())
        .map_err(not_cleaned)?;
    Ok(Outcome::Freed(size))
}
