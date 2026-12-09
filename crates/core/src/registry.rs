//! Operations on the project registry held in [`Config`].

use std::path::{Path, PathBuf};

use crate::model::{Config, Project, ResumeStrategy};

/// Normalizes a Windows path for equality comparisons: separators unified to
/// `\`, verbatim prefix removed, case folded, trailing separator dropped
/// (except for drive roots).
///
/// It is purely lexical: callers that need symlink resolution canonicalize
/// before calling it.
pub fn normalize_path(path: &Path) -> String {
    let mut s = path.to_string_lossy().replace('/', "\\");
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        s = format!(r"\\{rest}");
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    }
    // Collapse repeated separators, keeping a leading UNC `\\`.
    let (prefix, body) = if let Some(b) = s.strip_prefix(r"\\") {
        (r"\\", b.to_string())
    } else {
        ("", s.clone())
    };
    let mut collapsed = String::with_capacity(body.len());
    let mut prev_sep = false;
    for ch in body.chars() {
        if ch == '\\' {
            if !prev_sep {
                collapsed.push(ch);
            }
            prev_sep = true;
        } else {
            collapsed.push(ch);
            prev_sep = false;
        }
    }
    let mut out = format!("{prefix}{collapsed}").to_lowercase();
    while out.ends_with('\\') && !(out.len() == 3 && out.as_bytes()[1] == b':') && out.len() > 1 {
        out.pop();
    }
    out
}

/// True if both paths denote the same folder after normalization.
pub fn same_path(a: &Path, b: &Path) -> bool {
    normalize_path(a) == normalize_path(b)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error("the folder is already registered as project {existing_id}")]
    DuplicatePath { existing_id: String },
    #[error("another project already uses the title \"{0}\"")]
    TitleTaken(String),
    #[error("the title cannot be empty")]
    EmptyTitle,
    #[error("unknown project {0}")]
    UnknownProject(String),
    #[error("unknown profile {0}")]
    UnknownProfile(String),
    #[error("invalid colour \"{0}\": expected #RRGGBB")]
    InvalidColor(String),
}

/// Fields that can be changed on an existing project. `None` keeps the value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectUpdate {
    pub title: Option<String>,
    pub path: Option<PathBuf>,
    /// `Some(None)` clears the colour.
    pub color: Option<Option<String>>,
    pub profile_id: Option<String>,
    pub extra_args: Option<Vec<String>>,
    pub resume: Option<ResumeStrategy>,
    pub enabled: Option<bool>,
}

/// Default title for a folder: its last path component.
pub fn default_title(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn title_key(t: &str) -> String {
    t.trim().to_lowercase()
}

fn is_valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

impl Config {
    /// Project whose folder equals `path` after normalization.
    pub fn find_by_path(&self, path: &Path) -> Option<&Project> {
        let key = normalize_path(path);
        self.projects
            .iter()
            .find(|p| normalize_path(&p.path) == key)
    }

    fn title_in_use(&self, title: &str, except_id: Option<&str>) -> bool {
        let key = title_key(title);
        self.projects
            .iter()
            .any(|p| Some(p.id.as_str()) != except_id && title_key(&p.title) == key)
    }

    /// A title derived from `base` that no other project uses: `base`,
    /// `base (2)`, `base (3)`…
    pub fn unique_title(&self, base: &str) -> String {
        if !self.title_in_use(base, None) {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base} ({n})"))
            .find(|t| !self.title_in_use(t, None))
            .expect("infinite iterator")
    }

    /// Adds a project for `path` at the end of the list, enabled, with the
    /// default profile. Returns its id.
    pub fn add_project(
        &mut self,
        path: &Path,
        title: Option<&str>,
    ) -> Result<String, RegistryError> {
        if let Some(existing) = self.find_by_path(path) {
            return Err(RegistryError::DuplicatePath {
                existing_id: existing.id.clone(),
            });
        }
        let title = match title.map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) if self.title_in_use(t, None) => {
                return Err(RegistryError::TitleTaken(t.to_string()))
            }
            Some(t) => t.to_string(),
            None => self.unique_title(&default_title(path)),
        };
        let profile_id = self
            .settings
            .default_profile_id
            .clone()
            .or_else(|| self.profiles.first().map(|p| p.id.clone()))
            .unwrap_or_default();
        let id = ulid::Ulid::new().to_string();
        self.projects.push(Project {
            id: id.clone(),
            title,
            path: path.to_path_buf(),
            enabled: true,
            color: None,
            profile_id,
            extra_args: Vec::new(),
            resume: ResumeStrategy::Last,
        });
        Ok(id)
    }

    /// Applies `update` to project `id` after validating every field.
    pub fn update_project(&mut self, id: &str, update: ProjectUpdate) -> Result<(), RegistryError> {
        if self.project(id).is_none() {
            return Err(RegistryError::UnknownProject(id.into()));
        }
        if let Some(t) = &update.title {
            let t = t.trim();
            if t.is_empty() {
                return Err(RegistryError::EmptyTitle);
            }
            if self.title_in_use(t, Some(id)) {
                return Err(RegistryError::TitleTaken(t.into()));
            }
        }
        if let Some(path) = &update.path {
            if let Some(other) = self.find_by_path(path).filter(|p| p.id != id) {
                return Err(RegistryError::DuplicatePath {
                    existing_id: other.id.clone(),
                });
            }
        }
        if let Some(Some(c)) = &update.color {
            if !is_valid_color(c) {
                return Err(RegistryError::InvalidColor(c.clone()));
            }
        }
        if let Some(pid) = &update.profile_id {
            if self.profile(pid).is_none() {
                return Err(RegistryError::UnknownProfile(pid.clone()));
            }
        }
        let p = self.project_mut(id).expect("checked above");
        if let Some(t) = update.title {
            p.title = t.trim().to_string();
        }
        if let Some(path) = update.path {
            p.path = path;
        }
        if let Some(c) = update.color {
            p.color = c.map(|c| c.to_uppercase());
        }
        if let Some(pid) = update.profile_id {
            p.profile_id = pid;
        }
        if let Some(a) = update.extra_args {
            p.extra_args = a;
        }
        if let Some(r) = update.resume {
            p.resume = r;
        }
        if let Some(e) = update.enabled {
            p.enabled = e;
        }
        Ok(())
    }

    /// Removes project `id` from the registry. Running sessions are not touched.
    pub fn remove_project(&mut self, id: &str) -> Result<Project, RegistryError> {
        let idx = self
            .projects
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| RegistryError::UnknownProject(id.into()))?;
        Ok(self.projects.remove(idx))
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), RegistryError> {
        self.project_mut(id)
            .ok_or_else(|| RegistryError::UnknownProject(id.into()))?
            .enabled = enabled;
        Ok(())
    }

    /// Moves project `id` to position `index` (clamped to the list length).
    pub fn move_project(&mut self, id: &str, index: usize) -> Result<(), RegistryError> {
        let from = self
            .projects
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| RegistryError::UnknownProject(id.into()))?;
        let p = self.projects.remove(from);
        let to = index.min(self.projects.len());
        self.projects.insert(to, p);
        Ok(())
    }

    /// Enabled projects in user order, as used by bulk operations.
    pub fn enabled_projects(&self) -> impl Iterator<Item = &Project> {
        self.projects.iter().filter(|p| p.enabled)
    }

    /// Groups of project ids sharing the same title (case-insensitive), e.g.
    /// from a hand-edited config. Empty when titles are unique.
    pub fn duplicate_titles(&self) -> Vec<Vec<String>> {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for p in &self.projects {
            let k = title_key(&p.title);
            match groups.iter_mut().find(|(t, _)| *t == k) {
                Some((_, ids)) => ids.push(p.id.clone()),
                None => groups.push((k, vec![p.id.clone()])),
            }
        }
        groups
            .into_iter()
            .filter(|(_, ids)| ids.len() > 1)
            .map(|(_, ids)| ids)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Profile, Shell};

    fn cfg() -> Config {
        let mut c = Config::default();
        c.profiles.push(Profile {
            id: "personal".into(),
            name: "personal".into(),
            claude_exe: "claude.exe".into(),
            config_dir: ".claude-personal".into(),
            extra_args: vec![],
            shell: Shell::Powershell,
        });
        c.profiles.push(Profile {
            id: "work".into(),
            name: "work".into(),
            claude_exe: "claude.exe".into(),
            config_dir: ".claude-work".into(),
            extra_args: vec![],
            shell: Shell::Powershell,
        });
        c.settings.default_profile_id = Some("personal".into());
        c
    }

    #[test]
    fn normalize_handles_case_separators_and_trailing_slash() {
        let a = normalize_path(Path::new(r"D:\Github\HiveTeX\"));
        assert_eq!(a, r"d:\github\hivetex");
        assert_eq!(normalize_path(Path::new("d:/github//hivetex")), a);
        assert_eq!(normalize_path(Path::new(r"\\?\D:\Github\hivetex")), a);
        assert_eq!(normalize_path(Path::new(r"C:\")), r"c:\");
        assert_eq!(
            normalize_path(Path::new(r"\\Server\Share\Dir\")),
            r"\\server\share\dir"
        );
    }

    #[test]
    fn add_uses_folder_name_default_profile_and_enabled() {
        let mut c = cfg();
        let id = c
            .add_project(Path::new(r"D:\Github\hivetex"), None)
            .unwrap();
        let p = c.project(&id).unwrap();
        assert_eq!(p.title, "hivetex");
        assert_eq!(p.profile_id, "personal");
        assert!(p.enabled);
        assert_eq!(p.resume, ResumeStrategy::Last);
    }

    #[test]
    fn add_rejects_same_folder_with_different_spelling() {
        let mut c = cfg();
        let id = c
            .add_project(Path::new(r"D:\Github\hivetex"), None)
            .unwrap();
        let err = c
            .add_project(Path::new("d:/GITHUB/HiveTeX/"), None)
            .unwrap_err();
        assert_eq!(err, RegistryError::DuplicatePath { existing_id: id });
        assert_eq!(c.projects.len(), 1);
    }

    #[test]
    fn add_makes_default_title_unique_but_rejects_explicit_duplicate() {
        let mut c = cfg();
        c.add_project(Path::new(r"D:\a\app"), None).unwrap();
        let id2 = c.add_project(Path::new(r"D:\b\app"), None).unwrap();
        assert_eq!(c.project(&id2).unwrap().title, "app (2)");
        let err = c
            .add_project(Path::new(r"D:\c\x"), Some("APP"))
            .unwrap_err();
        assert_eq!(err, RegistryError::TitleTaken("APP".into()));
    }

    #[test]
    fn update_validates_and_applies() {
        let mut c = cfg();
        let a = c.add_project(Path::new(r"D:\a"), None).unwrap();
        let b = c.add_project(Path::new(r"D:\b"), None).unwrap();
        assert_eq!(
            c.update_project(
                &b,
                ProjectUpdate {
                    title: Some(" A ".into()),
                    ..Default::default()
                }
            ),
            Err(RegistryError::TitleTaken("A".into()))
        );
        assert!(matches!(
            c.update_project(
                &b,
                ProjectUpdate {
                    path: Some(r"d:\A\".into()),
                    ..Default::default()
                }
            ),
            Err(RegistryError::DuplicatePath { .. })
        ));
        assert_eq!(
            c.update_project(
                &b,
                ProjectUpdate {
                    color: Some(Some("red".into())),
                    ..Default::default()
                }
            ),
            Err(RegistryError::InvalidColor("red".into()))
        );
        assert_eq!(
            c.update_project(
                &b,
                ProjectUpdate {
                    profile_id: Some("nope".into()),
                    ..Default::default()
                }
            ),
            Err(RegistryError::UnknownProfile("nope".into()))
        );
        c.update_project(
            &a,
            ProjectUpdate {
                title: Some("HiveTeX - server".into()),
                color: Some(Some("#e5534b".into())),
                profile_id: Some("work".into()),
                resume: Some(ResumeStrategy::New),
                extra_args: Some(vec!["--model".into(), "opus".into()]),
                ..Default::default()
            },
        )
        .unwrap();
        let p = c.project(&a).unwrap();
        assert_eq!(p.title, "HiveTeX - server");
        assert_eq!(p.color.as_deref(), Some("#E5534B"));
        assert_eq!(p.profile_id, "work");
        assert_eq!(p.resume, ResumeStrategy::New);
        // Renaming to its own title (different case) is allowed.
        c.update_project(
            &a,
            ProjectUpdate {
                title: Some("hivetex - SERVER".into()),
                ..Default::default()
            },
        )
        .unwrap();
        // Clearing the colour.
        c.update_project(
            &a,
            ProjectUpdate {
                color: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(c.project(&a).unwrap().color, None);
    }

    #[test]
    fn enable_reorder_and_remove() {
        let mut c = cfg();
        let a = c.add_project(Path::new(r"D:\a"), None).unwrap();
        let b = c.add_project(Path::new(r"D:\b"), None).unwrap();
        let d = c.add_project(Path::new(r"D:\d"), None).unwrap();
        c.set_enabled(&b, false).unwrap();
        let enabled: Vec<_> = c.enabled_projects().map(|p| p.id.clone()).collect();
        assert_eq!(enabled, vec![a.clone(), d.clone()]);

        c.move_project(&d, 0).unwrap();
        let order: Vec<_> = c.projects.iter().map(|p| p.id.clone()).collect();
        assert_eq!(order, vec![d.clone(), a.clone(), b.clone()]);
        c.move_project(&d, 99).unwrap();
        assert_eq!(c.projects.last().unwrap().id, d);

        let removed = c.remove_project(&a).unwrap();
        assert_eq!(removed.id, a);
        assert_eq!(c.projects.len(), 2);
        assert!(matches!(
            c.remove_project(&a),
            Err(RegistryError::UnknownProject(_))
        ));
    }

    #[test]
    fn duplicate_titles_reports_hand_edited_collisions() {
        let mut c = cfg();
        let a = c.add_project(Path::new(r"D:\a"), Some("X")).unwrap();
        let b = c.add_project(Path::new(r"D:\b"), Some("Y")).unwrap();
        assert!(c.duplicate_titles().is_empty());
        c.project_mut(&b).unwrap().title = "x".into();
        assert_eq!(c.duplicate_titles(), vec![vec![a, b]]);
    }
}
