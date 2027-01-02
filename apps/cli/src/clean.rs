use runner::{GitHub, GitHubStatus, InstalledRunner, RepoName, ServiceState, inspect};
use runner_adapters::{RunnerHome, SystemServices, UnfinishedStep, WorkFolder};

use crate::{error::CliError, list::human_size, output, service};

enum Outcome {
    Freed(u64),
    Empty,
    Skipped(&'static str),
}

pub fn run(
    home: &RunnerHome,
    github: &impl GitHub,
    repo: Option<&RepoName>,
    instance: Option<u32>,
    is_dry_run: bool,
) -> Result<(), CliError> {
    let _lock = if is_dry_run { None } else { Some(home.lock()?) };
    let runners = match repo {
        Some(repo) => service::find_all(home, repo, instance)?,
        None => home.installed()?,
    };
    let (freed, freed_in_total) = if is_dry_run {
        ("would free", "Would free")
    } else {
        ("freed", "Freed")
    };
    let mut total = 0;
    let mut failures = 0;
    for runner in &runners {
        let title = runner.title();
        let result = match clean(home, github, runner, is_dry_run) {
            Ok(Outcome::Freed(bytes)) => {
                total += bytes;
                format!("{freed} {}", human_size(bytes))
            }
            Ok(Outcome::Empty) => "nothing to clean".to_owned(),
            Ok(Outcome::Skipped(reason)) => format!("skipped: {reason}"),
            Err(error) => {
                failures += 1;
                output::warning(format_args!("{title}: {}", output::with_causes(&error)))?;
                continue;
            }
        };
        output::result(format_args!("{title:<40} {result}"))?;
    }
    if runners.len() > 1 {
        let total = human_size(total);
        output::result(format_args!("{freed_in_total} {total} in total"))?;
    }
    if failures == 0 {
        Ok(())
    } else {
        Err(CliError::NotCleaned(failures))
    }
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
