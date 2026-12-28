#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacArm64,
    MacX64,
    LinuxArm64,
    LinuxX64,
}

impl Platform {
    #[must_use]
    pub fn archive_name(self, version: &str) -> String {
        let build = match self {
            Self::MacArm64 => "osx-arm64",
            Self::MacX64 => "osx-x64",
            Self::LinuxArm64 => "linux-arm64",
            Self::LinuxX64 => "linux-x64",
        };
        format!("actions-runner-{build}-{version}.tar.gz")
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::MacArm64 | Self::MacX64 => "macOS",
            Self::LinuxArm64 | Self::LinuxX64 => "Linux",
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
    fn labels_each_system_like_github_does() {
        assert_eq!(Platform::MacArm64.label(), "macOS");
        assert_eq!(Platform::MacX64.label(), "macOS");
        assert_eq!(Platform::LinuxArm64.label(), "Linux");
        assert_eq!(Platform::LinuxX64.label(), "Linux");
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
