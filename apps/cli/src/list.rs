use std::io::{self, Write};

use runner::{GitHub, GitHubStatus, OncePerRepo, RunnerReport, ServiceState, inspect};
use runner_adapters::{RunnerHome, SystemServices, folder_size};
use serde::Serialize;

use crate::error::CliError;

#[derive(Serialize)]
struct Row {
    repo: String,
    instance: u32,
    #[serde(skip)]
    title: String,
    name: String,
    status: GitHubStatus,
    busy: Option<bool>,
    service: ServiceState,
    labels: Vec<String>,
    size_bytes: Option<u64>,
}

pub fn run(home: &RunnerHome, github: &impl GitHub, json: bool) -> Result<(), CliError> {
    let github = OncePerRepo::new(github);
    let mut rows = Vec::new();
    for runner in home.installed()? {
        rows.push(row(inspect(runner, &github, &SystemServices))?);
    }
    let mut stdout = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut stdout, &rows).map_err(io::Error::from)?;
        writeln!(stdout)?;
    } else {
        for row in rows {
            writeln!(stdout, "{}", text(&row))?;
        }
    }
    Ok(())
}

pub fn human_size(bytes: u64) -> String {
    let tenths_of_gb = bytes / 100_000_000;
    if tenths_of_gb < 10 {
        format!("{} MB", bytes / 1_000_000)
    } else {
        format!("{}.{} GB", tenths_of_gb / 10, tenths_of_gb % 10)
    }
}

fn row(report: RunnerReport) -> io::Result<Row> {
    let title = report.runner.title();
    let mut stderr = io::stderr().lock();
    if let Some(error) = &report.error {
        writeln!(stderr, "warning: {title}: {error}")?;
    }
    let size_bytes = match folder_size(&report.runner.folder) {
        Ok(size) => Some(size),
        Err(error) => {
            writeln!(
                stderr,
                "warning: {title}: could not measure its folder: {error}"
            )?;
            None
        }
    };
    Ok(Row {
        repo: report.runner.repo.to_string(),
        instance: report.runner.instance,
        title,
        name: report.runner.agent_name.unwrap_or_default(),
        status: report.status,
        busy: report.busy,
        service: report.service,
        labels: report.labels,
        size_bytes,
    })
}

fn text(row: &Row) -> String {
    format!(
        "{:<40} {:<15} service: {:<14} {:>8}  [{}]",
        row.title,
        row.status.as_str(),
        row.service.as_str(),
        row.size_bytes.map_or_else(|| "?".to_owned(), human_size),
        row.labels.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_sizes_in_readable_units() {
        assert_eq!(human_size(0), "0 MB");
        assert_eq!(human_size(950_000_000), "950 MB");
        assert_eq!(human_size(1_000_000_000), "1.0 GB");
        assert_eq!(human_size(12_990_000_000), "12.9 GB");
    }
}
