mod app;
mod diagnosis;
mod fix;
mod once;
mod repo;
mod report;

pub use app::Platform;
pub use diagnosis::{
    Check, Level, check_libraries, check_restart, check_runner, check_sleep, check_space,
    check_visibility, check_windows_sleep,
};
pub use fix::Fix;
pub use once::OncePerRepo;
pub use repo::{InvalidRepoName, RepoName};
pub use report::{
    GitHub, GitHubError, GitHubStatus, InstalledRunner, RegisteredRunner, RunnerReport,
    ServiceManager, ServiceState, inspect, missing_instances, service_state,
};
