//! Launch profile detection and validation.

use std::path::{Path, PathBuf};

use crate::model::{Config, Profile, Shell};

/// Default location of the Claude Code native installer binary.
pub fn default_claude_exe(home: &Path) -> PathBuf {
    home.join(".local").join("bin").join("claude.exe")
}

/// Profiles found under `home` on first run: `personal` for
/// `.claude-personal` and `work` for `.claude-work`, when those folders exist.
/// Falls back to a `default` profile on `.claude` when neither exists.
pub fn detect_profiles(home: &Path) -> Vec<Profile> {
    let exe = default_claude_exe(home);
    let mut out = Vec::new();
    for (id, dir) in [("personal", ".claude-personal"), ("work", ".claude-work")] {
        let config_dir = home.join(dir);
        if config_dir.is_dir() {
            out.push(Profile {
                id: id.into(),
                name: id.into(),
                claude_exe: exe.clone(),
                config_dir,
                extra_args: Vec::new(),
                shell: Shell::Powershell,
            });
        }
    }
    if out.is_empty() {
        out.push(Profile {
            id: "default".into(),
            name: "default".into(),
            claude_exe: exe,
            config_dir: home.join(".claude"),
            extra_args: Vec::new(),
            shell: Shell::Powershell,
        });
    }
    out
}

/// Populates profiles and the default profile on a fresh configuration.
/// Does nothing if profiles already exist. Returns true if it changed `config`.
pub fn initialize_profiles(config: &mut Config, home: &Path) -> bool {
    if !config.profiles.is_empty() {
        return false;
    }
    config.profiles = detect_profiles(home);
    config.settings.default_profile_id = config.profiles.first().map(|p| p.id.clone());
    true
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProfileProblem {
    #[error("Claude executable not found: {0}")]
    MissingExecutable(PathBuf),
    #[error("Claude configuration folder not found: {0}")]
    MissingConfigDir(PathBuf),
}

/// Checks that a profile can launch sessions.
pub fn validate_profile(profile: &Profile) -> Result<(), ProfileProblem> {
    if !profile.claude_exe.is_file() {
        return Err(ProfileProblem::MissingExecutable(
            profile.claude_exe.clone(),
        ));
    }
    if !profile.config_dir.is_dir() {
        return Err(ProfileProblem::MissingConfigDir(profile.config_dir.clone()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn home_with(dirs: &[&str], exe: bool) -> tempfile::TempDir {
        let h = tempfile::tempdir().unwrap();
        for d in dirs {
            fs::create_dir_all(h.path().join(d)).unwrap();
        }
        if exe {
            let p = default_claude_exe(h.path());
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"MZ").unwrap();
        }
        h
    }

    #[test]
    fn detects_personal_and_work_with_personal_default() {
        let h = home_with(&[".claude-personal", ".claude-work", ".claude"], true);
        let mut c = Config::default();
        assert!(initialize_profiles(&mut c, h.path()));
        let ids: Vec<_> = c.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["personal", "work"]);
        assert_eq!(c.settings.default_profile_id.as_deref(), Some("personal"));
        assert_eq!(c.profiles[0].config_dir, h.path().join(".claude-personal"));
        assert_eq!(
            c.profiles[1].claude_exe,
            h.path().join(".local").join("bin").join("claude.exe")
        );
        // Second call is a no-op.
        assert!(!initialize_profiles(&mut c, h.path()));
    }

    #[test]
    fn only_work_present() {
        let h = home_with(&[".claude-work"], true);
        let p = detect_profiles(h.path());
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].id, "work");
    }

    #[test]
    fn falls_back_to_default_profile() {
        let h = home_with(&[], false);
        let p = detect_profiles(h.path());
        assert_eq!(p[0].id, "default");
        assert_eq!(p[0].config_dir, h.path().join(".claude"));
    }

    #[test]
    fn validation_reports_missing_executable_and_config() {
        let h = home_with(&[".claude-personal"], false);
        let p = &detect_profiles(h.path())[0];
        assert!(matches!(
            validate_profile(p),
            Err(ProfileProblem::MissingExecutable(_))
        ));

        let h2 = home_with(&[".claude-personal"], true);
        let mut p2 = detect_profiles(h2.path()).remove(0);
        assert_eq!(validate_profile(&p2), Ok(()));
        p2.config_dir = h2.path().join("nope");
        assert!(matches!(
            validate_profile(&p2),
            Err(ProfileProblem::MissingConfigDir(_))
        ));
    }
}
