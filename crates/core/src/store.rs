//! Crash-safe JSON persistence.
//!
//! Writes go to a temporary file in the same directory, are flushed to disk
//! and then atomically moved over the destination. `config.json` additionally
//! keeps `config.json.bak`, the last version that parsed successfully, and a
//! corrupt file is set aside as `*.corrupt-<unix-ts>` for inspection.

use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::Config;

/// Moves `src` over `dst`, replacing it atomically.
///
/// The default implementation uses `std::fs::rename`, which on Windows is
/// `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`. It is a trait so tests can
/// simulate failures.
pub trait FileReplacer {
    fn replace(&self, src: &Path, dst: &Path) -> io::Result<()>;
}

/// `std::fs::rename` based replacer.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdReplacer;

impl FileReplacer for StdReplacer {
    fn replace(&self, src: &Path, dst: &Path) -> io::Result<()> {
        fs::rename(src, dst)
    }
}

fn tmp_path(dst: &Path) -> PathBuf {
    let mut name = dst.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".tmp-{}", std::process::id()));
    dst.with_file_name(name)
}

/// Atomically writes `bytes` to `dst` using `replacer`.
pub fn write_atomic_with(replacer: &dyn FileReplacer, dst: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = dst.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = tmp_path(dst);
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        replacer.replace(&tmp, dst)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Atomically writes `bytes` to `dst`.
pub fn write_atomic(dst: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_with(&StdReplacer, dst, bytes)
}

/// Serializes `value` as pretty JSON and writes it atomically.
pub fn write_json_atomic<T: Serialize>(dst: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    write_atomic(dst, &bytes)
}

/// Writes `value` only if its serialization differs from the file content.
/// Returns `true` if the file was written.
pub fn write_json_if_changed<T: Serialize>(dst: &Path, value: &T) -> io::Result<bool> {
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    if let Ok(existing) = fs::read(dst) {
        if existing == bytes {
            return Ok(false);
        }
    }
    write_atomic(dst, &bytes)?;
    Ok(true)
}

/// Reads and parses a JSON file. `Ok(None)` if the file does not exist.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, ReadError> {
    match fs::read(path) {
        // Tolerate the UTF-8 BOM that Notepad and PowerShell 5.1 write.
        Ok(bytes) => serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
            .map(Some)
            .map_err(ReadError::Parse),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ReadError::Io(e)),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("invalid JSON: {0}")]
    Parse(serde_json::Error),
}

/// Store for `config.json` inside the application data directory.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    dir: PathBuf,
}

/// What happened while loading the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// `config.json` was valid.
    Loaded,
    /// No configuration existed: first run.
    FirstRun,
    /// `config.json` was unreadable; the backup was loaded instead.
    RecoveredFromBackup { corrupt_copy: PathBuf },
    /// `config.json` was unreadable and no valid backup existed: defaults loaded.
    ResetToDefaults { corrupt_copy: PathBuf },
}

impl ConfigStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    pub fn backup_path(&self) -> PathBuf {
        self.dir.join("config.json.bak")
    }

    /// Loads the configuration, recovering from a corrupt file if needed.
    pub fn load(&self) -> io::Result<(Config, LoadOutcome)> {
        let path = self.path();
        match read_json::<Config>(&path) {
            Ok(Some(c)) => Ok((c, LoadOutcome::Loaded)),
            Ok(None) => Ok((Config::default(), LoadOutcome::FirstRun)),
            Err(ReadError::Io(e)) => Err(e),
            Err(ReadError::Parse(err)) => {
                log::warn!("config.json is corrupt: {err}");
                let corrupt_copy = self.set_aside(&path)?;
                match read_json::<Config>(&self.backup_path()) {
                    Ok(Some(c)) => {
                        // Put the good copy back in place right away.
                        write_json_atomic(&path, &c)?;
                        Ok((c, LoadOutcome::RecoveredFromBackup { corrupt_copy }))
                    }
                    _ => Ok((
                        Config::default(),
                        LoadOutcome::ResetToDefaults { corrupt_copy },
                    )),
                }
            }
        }
    }

    /// Saves the configuration atomically, first rotating the current valid
    /// file to `config.json.bak`.
    pub fn save(&self, config: &Config) -> io::Result<()> {
        let path = self.path();
        if let Ok(bytes) = fs::read(&path) {
            if serde_json::from_slice::<Config>(&bytes).is_ok() {
                write_atomic(&self.backup_path(), &bytes)?;
            }
        }
        write_json_atomic(&path, config)
    }

    fn set_aside(&self, path: &Path) -> io::Result<PathBuf> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".corrupt-{ts}"));
        let dst = path.with_file_name(name);
        fs::rename(path, &dst)?;
        Ok(dst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, ResumeStrategy};

    fn cfg_with(title: &str) -> Config {
        let mut c = Config::default();
        c.projects.push(Project {
            id: "id1".into(),
            title: title.into(),
            path: r"D:\x".into(),
            enabled: true,
            color: None,
            profile_id: "personal".into(),
            extra_args: vec![],
            resume: ResumeStrategy::Last,
        });
        c
    }
    #[test]
    fn read_json_accepts_utf8_bom() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.json");
        std::fs::write(&p, b"\xEF\xBB\xBF{\"a\": 1}").unwrap();
        let v: serde_json::Value = read_json(&p).unwrap().unwrap();
        assert_eq!(v["a"], 1);
    }

    #[test]
    fn first_run_returns_defaults() {
        let d = tempfile::tempdir().unwrap();
        let (c, o) = ConfigStore::new(d.path()).load().unwrap();
        assert_eq!(o, LoadOutcome::FirstRun);
        assert_eq!(c, Config::default());
    }

    #[test]
    fn save_then_load_is_identical() {
        let d = tempfile::tempdir().unwrap();
        let s = ConfigStore::new(d.path());
        let c = cfg_with("a");
        s.save(&c).unwrap();
        let (back, o) = s.load().unwrap();
        assert_eq!(o, LoadOutcome::Loaded);
        assert_eq!(back, c);
    }

    #[test]
    fn save_rotates_previous_valid_file_to_backup() {
        let d = tempfile::tempdir().unwrap();
        let s = ConfigStore::new(d.path());
        s.save(&cfg_with("v1")).unwrap();
        s.save(&cfg_with("v2")).unwrap();
        let bak: Config = read_json(&s.backup_path()).unwrap().unwrap();
        assert_eq!(bak.projects[0].title, "v1");
    }

    #[test]
    fn truncated_file_recovers_from_backup_and_keeps_corrupt_copy() {
        let d = tempfile::tempdir().unwrap();
        let s = ConfigStore::new(d.path());
        s.save(&cfg_with("v1")).unwrap();
        s.save(&cfg_with("v2")).unwrap();
        // Simulate a torn write.
        let full = fs::read(s.path()).unwrap();
        fs::write(s.path(), &full[..full.len() / 2]).unwrap();

        let (c, o) = s.load().unwrap();
        assert_eq!(c.projects[0].title, "v1");
        let LoadOutcome::RecoveredFromBackup { corrupt_copy } = o else {
            panic!("unexpected outcome {o:?}")
        };
        assert!(corrupt_copy.exists());
        assert!(corrupt_copy
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("config.json.corrupt-"));
        // The good copy is back in place.
        let (again, o2) = s.load().unwrap();
        assert_eq!(o2, LoadOutcome::Loaded);
        assert_eq!(again.projects[0].title, "v1");
    }

    #[test]
    fn invalid_json_without_backup_resets_to_defaults() {
        let d = tempfile::tempdir().unwrap();
        let s = ConfigStore::new(d.path());
        fs::write(s.path(), b"{not json").unwrap();
        let (c, o) = s.load().unwrap();
        assert_eq!(c, Config::default());
        assert!(matches!(o, LoadOutcome::ResetToDefaults { .. }));
    }

    #[test]
    fn corrupt_file_is_not_rotated_into_backup() {
        let d = tempfile::tempdir().unwrap();
        let s = ConfigStore::new(d.path());
        s.save(&cfg_with("good")).unwrap();
        s.save(&cfg_with("good2")).unwrap();
        fs::write(s.path(), b"garbage").unwrap();
        s.save(&cfg_with("new")).unwrap();
        let bak: Config = read_json(&s.backup_path()).unwrap().unwrap();
        assert_eq!(bak.projects[0].title, "good");
    }

    struct FailingReplacer;
    impl FileReplacer for FailingReplacer {
        fn replace(&self, _: &Path, _: &Path) -> io::Result<()> {
            Err(io::Error::other("disk yanked"))
        }
    }

    #[test]
    fn failed_replace_leaves_destination_untouched_and_no_temp_file() {
        let d = tempfile::tempdir().unwrap();
        let dst = d.path().join("f.json");
        fs::write(&dst, b"old").unwrap();
        assert!(write_atomic_with(&FailingReplacer, &dst, b"new").is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"old");
        let leftovers: Vec<_> = fs::read_dir(d.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1);
    }

    #[test]
    fn write_if_changed_skips_identical_content() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("l.json");
        assert!(write_json_if_changed(&p, &vec![1, 2]).unwrap());
        assert!(!write_json_if_changed(&p, &vec![1, 2]).unwrap());
        assert!(write_json_if_changed(&p, &vec![1, 3]).unwrap());
    }
}
