//! Entry points shared by the installed shortcut and its temporary worker.
use std::{ffi::OsString, num::NonZeroU32, path::Path};

pub const WORKER_PREFIX: &str = "zanryo-worker-";
pub const WORKER_EXE: &str = "uninstall.exe";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Maintenance,
    Uninstall,
}

impl Mode {
    pub fn worker_flag(self) -> &'static str {
        match self {
            Self::Maintenance => "--maintenance-worker",
            Self::Uninstall => "--uninstall-worker",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    Open { maintenance: bool },
    Handoff(Mode),
    Worker(Mode, NonZeroU32),
    InvalidWorker,
}

pub fn route(args: &[OsString], from_install: bool) -> Launch {
    for mode in [Mode::Maintenance, Mode::Uninstall] {
        if let Some(position) = args.iter().position(|arg| arg == mode.worker_flag()) {
            return match args
                .get(position + 1)
                .and_then(|arg| arg.to_str())
                .and_then(|pid| pid.parse().ok())
            {
                Some(pid) => Launch::Worker(mode, pid),
                None => Launch::InvalidWorker,
            };
        }
    }
    if args.iter().any(|arg| arg == "--uninstall") {
        return Launch::Handoff(Mode::Uninstall);
    }
    if from_install {
        return Launch::Handoff(Mode::Maintenance);
    }
    Launch::Open {
        maintenance: args.iter().any(|arg| arg == "--maintenance"),
    }
}

/// Inputs have already been canonicalized. Workers may only clean up their own copy.
pub fn is_worker_path(executable: &Path, temp_root: &Path) -> bool {
    executable
        .file_name()
        .is_some_and(|name| name == WORKER_EXE)
        && executable.parent().is_some_and(|folder| {
            folder.parent() == Some(temp_root)
                && folder
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_prefix(WORKER_PREFIX))
                    .is_some_and(|suffix| !suffix.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(args: &[&str], from_install: bool) -> Launch {
        route(
            &args.iter().map(OsString::from).collect::<Vec<_>>(),
            from_install,
        )
    }

    #[test]
    fn settings_modify_hands_off_before_showing_maintenance() {
        assert_eq!(
            entry(&["--maintenance"], true),
            Launch::Handoff(Mode::Maintenance)
        );
        assert_eq!(entry(&[], true), Launch::Handoff(Mode::Maintenance));
        let flags = ["--maintenance-worker", "42", "--lang", "en"];
        assert_eq!(
            entry(&flags, false),
            Launch::Worker(Mode::Maintenance, NonZeroU32::new(42).unwrap())
        );
        assert_eq!(
            entry(&["--maintenance"], false),
            Launch::Open { maintenance: true }
        );
        assert_eq!(entry(&[], false), Launch::Open { maintenance: false });
    }

    #[test]
    fn uninstall_handoff_keeps_its_own_mode_and_requires_a_parent() {
        assert_eq!(
            entry(&["--uninstall"], true),
            Launch::Handoff(Mode::Uninstall)
        );
        assert_eq!(
            entry(&["--uninstall"], false),
            Launch::Handoff(Mode::Uninstall)
        );
        assert_eq!(
            entry(&["--uninstall-worker", "42"], false),
            Launch::Worker(Mode::Uninstall, NonZeroU32::new(42).unwrap())
        );
        assert_eq!(
            entry(&["--uninstall-worker", "0"], false),
            Launch::InvalidWorker
        );
        assert_eq!(
            entry(&["--maintenance-worker"], false),
            Launch::InvalidWorker
        );
    }

    #[test]
    fn cleanup_is_limited_to_the_expected_executable_and_temporary_directory() {
        let temp = Path::new("Temp");
        assert!(is_worker_path(
            &temp.join("zanryo-worker-abc/uninstall.exe"),
            temp
        ));
        for path in [
            "Temp/uninstall.exe",
            "Temp/zanryo-worker-/uninstall.exe",
            "Temp/zanryo-worker-abc/app.exe",
            "Temp/zanryo-worker-abc/nested/uninstall.exe",
            "Programs/zanryo-worker-abc/uninstall.exe",
        ] {
            assert!(!is_worker_path(Path::new(path), temp));
        }
    }
}
