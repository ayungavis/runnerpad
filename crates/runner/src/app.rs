#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacArm64,
    MacX64,
    LinuxArm64,
    LinuxX64,
    WindowsArm64,
    WindowsX64,
}

impl Platform {
    #[must_use]
    pub fn archive_name(self, version: &str) -> String {
        let (build, format) = match self {
            Self::MacArm64 => ("osx-arm64", "tar.gz"),
            Self::MacX64 => ("osx-x64", "tar.gz"),
            Self::LinuxArm64 => ("linux-arm64", "tar.gz"),
            Self::LinuxX64 => ("linux-x64", "tar.gz"),
            Self::WindowsArm64 => ("win-arm64", "zip"),
            Self::WindowsX64 => ("win-x64", "zip"),
        };
        format!("actions-runner-{build}-{version}.{format}")
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::MacArm64 | Self::MacX64 => "macOS",
            Self::LinuxArm64 | Self::LinuxX64 => "Linux",
            Self::WindowsArm64 | Self::WindowsX64 => "Windows",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_build_for_each_linux_machine() {
        assert_eq!(
            Platform::LinuxArm64.archive_name("2.339.1"),
            "actions-runner-linux-arm64-2.339.1.tar.gz"
        );
        assert_eq!(
            Platform::LinuxX64.archive_name("2.339.1"),
            "actions-runner-linux-x64-2.339.1.tar.gz"
        );
    }

    #[test]
    fn names_the_build_for_each_windows_machine() {
        assert_eq!(
            Platform::WindowsArm64.archive_name("2.339.1"),
            "actions-runner-win-arm64-2.339.1.zip"
        );
        assert_eq!(
            Platform::WindowsX64.archive_name("2.339.1"),
            "actions-runner-win-x64-2.339.1.zip"
        );
    }

    #[test]
    fn labels_each_system_like_github_does() {
        assert_eq!(Platform::MacArm64.label(), "macOS");
        assert_eq!(Platform::MacX64.label(), "macOS");
        assert_eq!(Platform::LinuxArm64.label(), "Linux");
        assert_eq!(Platform::LinuxX64.label(), "Linux");
        assert_eq!(Platform::WindowsArm64.label(), "Windows");
        assert_eq!(Platform::WindowsX64.label(), "Windows");
    }

    #[test]
    fn names_the_build_for_each_mac() {
        assert_eq!(
            Platform::MacArm64.archive_name("2.339.1"),
            "actions-runner-osx-arm64-2.339.1.tar.gz"
        );
        assert_eq!(
            Platform::MacX64.archive_name("2.339.1"),
            "actions-runner-osx-x64-2.339.1.tar.gz"
        );
    }
}
