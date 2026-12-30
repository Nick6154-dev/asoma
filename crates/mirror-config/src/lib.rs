//! Persistent settings, stored as TOML.
//!
//! Every section uses `#[serde(default)]`, so new versions can add fields
//! without breaking files written by older ones.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Its code is in the `relay` folder.
const PUBLIC_PAGE: &str = "https://asoma.kante.cc";
const FILE_NAME: &str = "config.toml";
const APP_DIR: &str = "Asoma";
/// A settings file is a few hundred bytes. Anything larger is not ours.
const MAX_FILE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub web: Web,
    pub log: Log,
}

/// How phones and tablets open the sharing page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    /// Public copy of the page, which avoids the certificate warning. If it is
    /// empty, only this computer serves the page.
    pub page: String,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            page: PUBLIC_PAGE.into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub level: LogLevel,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Off,
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("{path} is larger than {MAX_FILE_BYTES} bytes")]
    TooLarge { path: PathBuf },
    #[error("{path} is not valid: {source}")]
    Parse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("cannot encode settings: {0}")]
    Encode(#[from] toml::ser::Error),
    #[error("web.page must start with https://, got {0}")]
    Page(String),
}

impl Config {
    /// Reads `path`. `Ok(None)` means the file does not exist yet.
    pub fn load(path: &Path) -> Result<Option<Self>, ConfigError> {
        let read_error = |source| ConfigError::Read {
            path: path.to_owned(),
            source,
        };

        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(read_error(e)),
        };
        let mut text = String::new();
        // One extra byte tells "exactly at the limit" from "over it".
        file.take(MAX_FILE_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(read_error)?;
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(ConfigError::TooLarge {
                path: path.to_owned(),
            });
        }

        // Notepad on Windows 10 can prepend a byte order mark.
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let config: Self = toml::from_str(text).map_err(|source| ConfigError::Parse {
            path: path.to_owned(),
            source: Box::new(source),
        })?;
        config.validate()?;
        Ok(Some(config))
    }

    /// Replaces the settings file in one step. See [`write_atomically`].
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        self.validate()?;
        let text = toml::to_string_pretty(self)?;
        write_atomically(path, text.as_bytes()).map_err(|source| ConfigError::Write {
            path: path.to_owned(),
            source,
        })
    }

    fn validate(&self) -> Result<(), ConfigError> {
        // Browsers only capture the screen from secure pages. They trust
        // `localhost`, which is enough to develop the page.
        let page = &self.web.page;
        let is_secure = ["https://", "http://localhost:"]
            .iter()
            .any(|start| page.starts_with(start));
        if page.is_empty() || is_secure {
            Ok(())
        } else {
            Err(ConfigError::Page(page.clone()))
        }
    }
}

/// Writes to a temporary file and renames it over `path`, so a crash never
/// leaves a half-written file. Creates the folder if needed.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temporary: OsString = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);

    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

/// Where settings live when no path is given.
///
/// A `config.toml` beside the executable selects portable mode. Otherwise the
/// per-user roaming folder is used. `None` if neither location is known.
pub fn default_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    resolve_path(
        exe.as_deref().and_then(Path::parent),
        std::env::var_os("APPDATA").as_deref().map(Path::new),
    )
}

fn resolve_path(exe_dir: Option<&Path>, app_data: Option<&Path>) -> Option<PathBuf> {
    exe_dir
        .map(|dir| dir.join(FILE_NAME))
        .filter(|path| path.is_file())
        .or_else(|| app_data.map(|dir| dir.join(APP_DIR).join(FILE_NAME)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn missing_file_is_not_an_error() {
        let dir = dir();
        assert_eq!(Config::load(&dir.path().join("none.toml")).unwrap(), None);
    }

    #[test]
    fn round_trips_through_a_new_unicode_folder() {
        let dir = dir();
        let path = dir.path().join("Configuración ñ").join(FILE_NAME);
        let mut config = Config::default();
        config.web.page = "https://example.com/ñ".into();
        config.log.level = LogLevel::Debug;

        config.save(&path).unwrap();

        assert_eq!(Config::load(&path).unwrap(), Some(config));
    }

    #[test]
    fn saving_replaces_the_file_and_leaves_no_temporary() {
        let dir = dir();
        let path = dir.path().join(FILE_NAME);
        Config::default().save(&path).unwrap();
        let mut changed = Config::default();
        changed.log.level = LogLevel::Off;
        changed.save(&path).unwrap();

        assert_eq!(Config::load(&path).unwrap(), Some(changed));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn missing_and_unknown_fields_are_tolerated() {
        let dir = dir();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "[log]\nlevel = \"warn\"\n[future]\nx = 1\n").unwrap();

        let config = Config::load(&path).unwrap().unwrap();

        assert_eq!(config.log.level, LogLevel::Warn);
        assert_eq!(config.web, Web::default());
    }

    #[test]
    fn byte_order_mark_is_accepted() {
        let dir = dir();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "\u{feff}[log]\nlevel = \"warn\"\n").unwrap();
        let config = Config::load(&path).unwrap().unwrap();
        assert_eq!(config.log.level, LogLevel::Warn);
    }

    #[test]
    fn invalid_values_are_reported() {
        let dir = dir();
        let path = dir.path().join(FILE_NAME);
        for text in ["not toml", "[web]\npage = 1", "[log]\nlevel = \"loud\""] {
            fs::write(&path, text).unwrap();
            let result = Config::load(&path);
            assert!(
                matches!(result, Err(ConfigError::Parse { .. })),
                "{text:?} gave {result:?}"
            );
        }
    }

    #[test]
    fn oversized_file_is_refused() {
        let dir = dir();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "#".repeat(MAX_FILE_BYTES as usize)).unwrap();
        assert!(Config::load(&path).is_ok());
        fs::write(&path, "#".repeat(MAX_FILE_BYTES as usize + 1)).unwrap();
        assert!(matches!(
            Config::load(&path),
            Err(ConfigError::TooLarge { .. })
        ));
    }

    #[test]
    fn portable_file_wins_over_app_data() {
        let exe_dir = dir();
        let roaming = Path::new("roaming");
        let expected = roaming.join(APP_DIR).join(FILE_NAME);
        assert_eq!(
            resolve_path(Some(exe_dir.path()), Some(roaming)),
            Some(expected)
        );

        let portable = exe_dir.path().join(FILE_NAME);
        fs::write(&portable, "").unwrap();
        assert_eq!(
            resolve_path(Some(exe_dir.path()), Some(roaming)),
            Some(portable)
        );
        assert_eq!(resolve_path(None, None), None);
    }

    #[test]
    fn the_public_page_must_be_secure() {
        let page = |page: &str| Config {
            web: Web { page: page.into() },
            ..Config::default()
        };
        assert!(page("https://example.com").validate().is_ok());
        assert!(page("http://localhost:8787").validate().is_ok());
        assert!(page("").validate().is_ok());
        assert!(Config::default().validate().is_ok());
        for wrong in ["http://example.com", "http://localhost.example.com"] {
            assert!(page(wrong).validate().is_err(), "{wrong}");
        }
    }
}
