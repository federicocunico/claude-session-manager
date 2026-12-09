//! Persistent data model (`config.json`).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Current on-disk schema version of `config.json`.
pub const SCHEMA_VERSION: u32 = 1;

/// Shell hosting Claude inside the Windows Terminal tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    /// Windows PowerShell 5.1 (`powershell.exe`).
    #[default]
    Powershell,
    /// PowerShell 7 (`pwsh.exe`).
    Pwsh,
}

impl Shell {
    pub fn exe(self) -> &'static str {
        match self {
            Shell::Powershell => "powershell.exe",
            Shell::Pwsh => "pwsh.exe",
        }
    }
}

/// How Claude is started for a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ResumeStrategy {
    /// Resume the last tracked session id, falling back to `--continue`.
    #[default]
    Last,
    /// Always `--continue` (most recent conversation in the folder).
    Continue,
    /// Always start a new conversation.
    New,
}

/// A launch profile: which Claude executable and configuration directory to use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Stable identifier (e.g. `personal`).
    pub id: String,
    /// Display name.
    pub name: String,
    pub claude_exe: PathBuf,
    /// Value of `CLAUDE_CONFIG_DIR` for sessions of this profile.
    pub config_dir: PathBuf,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default)]
    pub shell: Shell,
}

/// A registered project folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// ULID, stable for the lifetime of the project.
    pub id: String,
    pub title: String,
    pub path: PathBuf,
    pub enabled: bool,
    /// Tab colour as `#RRGGBB`.
    #[serde(default)]
    pub color: Option<String>,
    pub profile_id: String,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default)]
    pub resume: ResumeStrategy,
}

/// User preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub default_profile_id: Option<String>,
    /// Layout polling interval.
    pub poll_interval_secs: u32,
    /// Minimum delay after login before proposing the restore.
    pub login_min_delay_secs: u32,
    /// Upper bound of the wait for a stable environment after login.
    pub login_max_wait_secs: u32,
    /// If set, the restore starts automatically after this many seconds.
    pub auto_restore_delay_secs: Option<u32>,
    /// Global shortcut of the quick switcher.
    pub switcher_hotkey: String,
    /// Toast when a session starts waiting while in background.
    pub notify_waiting: bool,
    /// Start with Windows.
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_profile_id: None,
            poll_interval_secs: 30,
            login_min_delay_secs: 10,
            login_max_wait_secs: 60,
            auto_restore_delay_secs: None,
            switcher_hotkey: "Ctrl+Alt+Space".into(),
            notify_waiting: true,
            autostart: true,
        }
    }
}

/// Root of `config.json`. The order of `projects` is the user-defined order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub schema_version: u32,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub settings: Settings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            profiles: Vec::new(),
            projects: Vec::new(),
            settings: Settings::default(),
        }
    }
}

impl Config {
    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: &str) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Config {
        Config {
            schema_version: SCHEMA_VERSION,
            profiles: vec![Profile {
                id: "personal".into(),
                name: "personal".into(),
                claude_exe: r"C:\Users\u\.local\bin\claude.exe".into(),
                config_dir: r"C:\Users\u\.claude-personal".into(),
                extra_args: vec![],
                shell: Shell::Powershell,
            }],
            projects: vec![Project {
                id: "01JABCDEF".into(),
                title: "HiveTeX - server".into(),
                path: r"D:\Github\hivetex".into(),
                enabled: true,
                color: Some("#E5534B".into()),
                profile_id: "personal".into(),
                extra_args: vec!["--model".into(), "opus".into()],
                resume: ResumeStrategy::Last,
            }],
            settings: Settings {
                auto_restore_delay_secs: Some(20),
                ..Settings::default()
            },
        }
    }

    #[test]
    fn config_round_trips_through_json() {
        let c = sample();
        let json = serde_json::to_string_pretty(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn json_uses_camel_case_and_lowercase_enums() {
        let json = serde_json::to_string(&sample()).unwrap();
        assert!(json.contains("\"schemaVersion\":1"));
        assert!(json.contains("\"profileId\":\"personal\""));
        assert!(json.contains("\"resume\":\"last\""));
        assert!(json.contains("\"shell\":\"powershell\""));
    }

    #[test]
    fn missing_optional_fields_take_defaults() {
        let json = r#"{"schemaVersion":1,"projects":[{"id":"a","title":"t","path":"D:\\x","enabled":false,"profileId":"p"}]}"#;
        let c: Config = serde_json::from_str(json).unwrap();
        let p = &c.projects[0];
        assert_eq!(p.resume, ResumeStrategy::Last);
        assert!(p.extra_args.is_empty());
        assert_eq!(p.color, None);
        assert_eq!(c.settings, Settings::default());
        assert!(c.profiles.is_empty());
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let json =
            r#"{"schemaVersion":1,"future":true,"settings":{"pollIntervalSecs":5,"newThing":1}}"#;
        let c: Config = serde_json::from_str(json).unwrap();
        assert_eq!(c.settings.poll_interval_secs, 5);
    }
}
