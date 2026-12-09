//! Building the `wt.exe` command line that opens a project's session.
//!
//! ```text
//! wt.exe -w new [--pos X,Y] new-tab --title <title> --suppressApplicationTitle
//!        [--tabColor #RRGGBB] -d <path>
//!        powershell.exe -NoLogo -NoExit -EncodedCommand <base64 UTF-16LE>
//! ```
//!
//! The arguments are returned as a vector; the process layer quotes them for
//! `CreateProcessW` (MSVC rules). `wt` splits its command line into
//! sub-commands on `;`, so every literal `;` is escaped as `\;`. The script run
//! by PowerShell is base64-encoded so it needs no quoting at all.

use base64::Engine;
use std::path::Path;

use crate::hook::{ENV_PROJECT_ID, ENV_STATE_DIR};
use crate::model::{Profile, Project};
use crate::resume::ResumeDecision;

/// Everything needed to launch one project.
#[derive(Debug, Clone)]
pub struct LaunchSpec<'a> {
    pub project: &'a Project,
    pub profile: &'a Profile,
    pub decision: &'a ResumeDecision,
    /// File passed to `claude --settings` (hook registration).
    pub hooks_settings: &'a Path,
    /// Directory where the hook writes state files.
    pub state_dir: &'a Path,
    /// Initial window position hint in physical pixels.
    pub pos: Option<(i32, i32)>,
}

/// Escapes `;` so `wt` does not treat it as a sub-command separator.
pub fn wt_escape(s: &str) -> String {
    s.replace(';', r"\;")
}

/// Quotes a string as a PowerShell single-quoted literal.
pub fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Claude's command-line arguments: hook settings, resume arguments, then the
/// profile's and the project's extra arguments.
pub fn claude_args(spec: &LaunchSpec) -> Vec<String> {
    let mut args = vec![
        "--settings".to_string(),
        spec.hooks_settings.to_string_lossy().into_owned(),
    ];
    args.extend(spec.decision.claude_args());
    args.extend(spec.profile.extra_args.iter().cloned());
    args.extend(spec.project.extra_args.iter().cloned());
    args
}

/// PowerShell script that sets the environment and starts Claude. With
/// `-NoExit` the shell stays open in the project folder when Claude exits.
pub fn powershell_script(spec: &LaunchSpec) -> String {
    let mut s = String::new();
    let mut set = |name: &str, value: &str| {
        s.push_str(&format!("$env:{name}={}; ", ps_quote(value)));
    };
    set(
        "CLAUDE_CONFIG_DIR",
        &spec.profile.config_dir.to_string_lossy(),
    );
    set(ENV_PROJECT_ID, &spec.project.id);
    set(ENV_STATE_DIR, &spec.state_dir.to_string_lossy());
    s.push_str("& ");
    s.push_str(&ps_quote(&spec.profile.claude_exe.to_string_lossy()));
    for a in claude_args(spec) {
        s.push(' ');
        s.push_str(&ps_quote(&a));
    }
    s
}

/// Encodes a script for `powershell -EncodedCommand` (base64 of UTF-16LE).
pub fn encode_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Arguments for `wt.exe` (without the executable itself).
pub fn wt_args(spec: &LaunchSpec) -> Vec<String> {
    let mut a: Vec<String> = vec!["-w".into(), "new".into()];
    if let Some((x, y)) = spec.pos {
        a.push("--pos".into());
        a.push(format!("{x},{y}"));
    }
    a.push("new-tab".into());
    a.push("--title".into());
    a.push(wt_escape(&spec.project.title));
    a.push("--suppressApplicationTitle".into());
    if let Some(c) = &spec.project.color {
        a.push("--tabColor".into());
        a.push(c.clone());
    }
    a.push("-d".into());
    a.push(wt_escape(&spec.project.path.to_string_lossy()));
    a.push(spec.profile.shell.exe().into());
    a.push("-NoLogo".into());
    a.push("-NoExit".into());
    a.push("-EncodedCommand".into());
    a.push(encode_command(&powershell_script(spec)));
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ResumeStrategy, Shell};
    use crate::resume::CandidateSource;
    use std::path::PathBuf;

    fn decode(b64: &str) -> String {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&units).unwrap()
    }

    fn profile() -> Profile {
        Profile {
            id: "personal".into(),
            name: "personal".into(),
            claude_exe: PathBuf::from(r"C:\Users\Mario Rossi\.local\bin\claude.exe"),
            config_dir: PathBuf::from(r"C:\Users\Mario Rossi\.claude-personal"),
            extra_args: vec!["--model".into(), "opus".into()],
            shell: Shell::Powershell,
        }
    }

    fn project(title: &str, path: &str) -> Project {
        Project {
            id: "01JPROJ".into(),
            title: title.into(),
            path: PathBuf::from(path),
            enabled: true,
            color: Some("#E5534B".into()),
            profile_id: "personal".into(),
            extra_args: vec!["--permission-mode".into(), "plan".into()],
            resume: ResumeStrategy::Last,
        }
    }

    fn spec<'a>(p: &'a Project, pr: &'a Profile, d: &'a ResumeDecision) -> LaunchSpec<'a> {
        LaunchSpec {
            project: p,
            profile: pr,
            decision: d,
            hooks_settings: Path::new(
                r"C:\Users\Mario Rossi\AppData\Roaming\ClaudeSessionManager\hooks-settings.json",
            ),
            state_dir: Path::new(
                r"C:\Users\Mario Rossi\AppData\Roaming\ClaudeSessionManager\state",
            ),
            pos: Some((-1400, 600)),
        }
    }

    #[test]
    fn wt_arguments_have_expected_shape() {
        let (p, pr) = (
            project("HiveTeX - server", r"D:\Github\hive tex"),
            profile(),
        );
        let d = ResumeDecision::Resume {
            session_id: "abc".into(),
            source: CandidateSource::Hook,
        };
        let a = wt_args(&spec(&p, &pr, &d));
        assert_eq!(
            &a[..14],
            [
                "-w",
                "new",
                "--pos",
                "-1400,600",
                "new-tab",
                "--title",
                "HiveTeX - server",
                "--suppressApplicationTitle",
                "--tabColor",
                "#E5534B",
                "-d",
                r"D:\Github\hive tex",
                "powershell.exe",
                "-NoLogo"
            ]
        );
        assert_eq!(a[14], "-NoExit");
        assert_eq!(a[15], "-EncodedCommand");
        assert_eq!(a.len(), 17);
        assert!(!a[16].contains(';'), "base64 never contains ';'");
    }

    #[test]
    fn semicolons_in_title_and_path_are_escaped() {
        let (p, pr) = (project("a; b;c", r"D:\x;y"), profile());
        let a = wt_args(&spec(&p, &pr, &ResumeDecision::New));
        assert!(a.contains(&r"a\; b\;c".to_string()));
        assert!(a.contains(&r"D:\x\;y".to_string()));
    }

    #[test]
    fn optional_pos_and_color_are_omitted() {
        let (mut p, pr) = (project("t", r"D:\x"), profile());
        p.color = None;
        let mut s = spec(&p, &pr, &ResumeDecision::New);
        s.pos = None;
        let a = wt_args(&s);
        assert!(!a.contains(&"--pos".to_string()));
        assert!(!a.contains(&"--tabColor".to_string()));
        assert_eq!(&a[..4], ["-w", "new", "new-tab", "--title"]);
    }

    #[test]
    fn script_sets_environment_and_quotes_everything() {
        let (p, pr) = (
            project("O'Brien \"quoted\" é ✓", r"D:\Github\o'brien"),
            profile(),
        );
        let d = ResumeDecision::Resume {
            session_id: "abc-123".into(),
            source: CandidateSource::Hook,
        };
        let script = powershell_script(&spec(&p, &pr, &d));
        assert_eq!(
            script,
            "$env:CLAUDE_CONFIG_DIR='C:\\Users\\Mario Rossi\\.claude-personal'; \
             $env:CSM_PROJECT_ID='01JPROJ'; \
             $env:CSM_STATE_DIR='C:\\Users\\Mario Rossi\\AppData\\Roaming\\ClaudeSessionManager\\state'; \
             & 'C:\\Users\\Mario Rossi\\.local\\bin\\claude.exe' '--settings' \
             'C:\\Users\\Mario Rossi\\AppData\\Roaming\\ClaudeSessionManager\\hooks-settings.json' \
             '--resume' 'abc-123' '--model' 'opus' '--permission-mode' 'plan'"
        );
        let a = wt_args(&spec(&p, &pr, &d));
        assert_eq!(decode(a.last().unwrap()), script);
        // Non-ASCII title survives unchanged in the wt arguments.
        assert!(a.contains(&"O'Brien \"quoted\" é ✓".to_string()));
    }

    #[test]
    fn ps_quote_doubles_single_quotes() {
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert_eq!(ps_quote(""), "''");
        assert_eq!(ps_quote("$env:X; rm"), "'$env:X; rm'");
    }

    #[test]
    fn resume_and_extra_arguments_order() {
        let (p, pr) = (project("t", r"D:\x"), profile());
        let cont = claude_args(&spec(&p, &pr, &ResumeDecision::Continue));
        assert_eq!(
            cont[2..],
            ["--continue", "--model", "opus", "--permission-mode", "plan"]
        );
        let new = claude_args(&spec(&p, &pr, &ResumeDecision::New));
        assert_eq!(new[2..], ["--model", "opus", "--permission-mode", "plan"]);
        assert_eq!(new[0], "--settings");
    }

    #[test]
    fn pwsh_profile_uses_pwsh() {
        let (p, mut pr) = (project("t", r"D:\x"), profile());
        pr.shell = Shell::Pwsh;
        assert!(wt_args(&spec(&p, &pr, &ResumeDecision::New)).contains(&"pwsh.exe".to_string()));
    }

    #[test]
    fn encode_command_matches_powershell_reference() {
        // [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes("dir"))
        assert_eq!(encode_command("dir"), "ZABpAHIA");
    }
}
