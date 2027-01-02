use runner::{GitHub, GitHubStatus, OncePerRepo, RunnerReport, ServiceState, inspect};
use runner_adapters::{RunnerHome, SystemServices, folder_size};
use serde::Serialize;

use crate::{
    error::CliError,
    output::{self, Tone, toned},
};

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
    if json {
        return Ok(output::json(&rows)?);
    }
    if rows.is_empty() {
        return Ok(output::message(
            "No runners yet. Add one from inside a project with: runnerpad up",
        )?);
    }
    output::result(table(&rows))?;
    if rows.iter().any(|row| row.status != GitHubStatus::Online) {
        output::message("Some runners need attention. See how to fix them with: runnerpad doctor")?;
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

fn row(report: RunnerReport) -> std::io::Result<Row> {
    let title = report.runner.title();
    if let Some(error) = &report.error {
        output::warning(format_args!("{title}: {error}"))?;
    }
    let size_bytes = match folder_size(&report.runner.folder) {
        Ok(size) => Some(size),
        Err(error) => {
            output::warning(format_args!(
                "{title}: could not measure its folder: {error}"
            ))?;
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

fn table(rows: &[Row]) -> String {
    let cells: Vec<_> = rows
        .iter()
        .map(|row| {
            let busy = if row.busy == Some(true) { ", busy" } else { "" };
            [
                row.title.clone(),
                format!("{}{busy}", words(row.status.as_str())),
                words(row.service.as_str()),
            ]
        })
        .collect();
    let headings = ["RUNNER", "GITHUB", "SERVICE"];
    let widths = [0, 1, 2].map(|column| {
        let cells = cells.iter().map(|row| row[column].chars().count());
        cells.chain([headings[column].len()]).max().unwrap_or(0)
    });
    let pad = |text: &str, column: usize| format!("{text:<width$}", width = widths[column]);
    let heading = format!(
        "{}  {}  {}  DISK",
        pad(headings[0], 0),
        pad(headings[1], 1),
        pad(headings[2], 2)
    );
    let lines = rows
        .iter()
        .zip(&cells)
        .map(|(row, [title, status, service])| {
            format!(
                "{}  {}  {}  {}",
                pad(title, 0),
                aligned(status, status_tone(row.status), widths[1]),
                aligned(service, service_tone(row.service), widths[2]),
                row.size_bytes.map_or_else(|| "?".to_owned(), human_size)
            )
        });
    [toned(heading, Tone::Heading)]
        .into_iter()
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n")
}

fn words(state: &str) -> String {
    state.replace('_', " ")
}

fn aligned(text: &str, tone: Tone, width: usize) -> String {
    let padding = " ".repeat(width.saturating_sub(text.chars().count()));
    format!("{}{padding}", toned(text, tone))
}

fn status_tone(status: GitHubStatus) -> Tone {
    match status {
        GitHubStatus::Online => Tone::Good,
        GitHubStatus::Unknown => Tone::Caution,
        _ => Tone::Bad,
    }
}

pub fn service_tone(service: ServiceState) -> Tone {
    match service {
        ServiceState::Running => Tone::Good,
        ServiceState::Exited => Tone::Bad,
        _ => Tone::Caution,
    }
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
