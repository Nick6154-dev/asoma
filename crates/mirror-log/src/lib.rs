//! Log output: standard error, plus an optional file of bounded size.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use mirror_config::LogLevel;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::{SubscriberInitExt, TryInitError};

const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub fn init(level: LogLevel, file: Option<CappedFile>) -> Result<(), TryInitError> {
    let level = match level {
        LogLevel::Off => LevelFilter::OFF,
        LogLevel::Error => LevelFilter::ERROR,
        LogLevel::Warn => LevelFilter::WARN,
        LogLevel::Info => LevelFilter::INFO,
        LogLevel::Debug => LevelFilter::DEBUG,
        LogLevel::Trace => LevelFilter::TRACE,
    };
    let file = file.map(|file| fmt::layer().with_ansi(false).with_writer(Mutex::new(file)));
    tracing_subscriber::registry()
        .with(level)
        .with(fmt::layer().with_ansi(false).with_writer(io::stderr))
        .with(file)
        .try_init()
}

/// Appends to a file and, when it is full, keeps it as `<name>.1` and starts
/// again. Disk use never exceeds twice the limit.
#[derive(Debug)]
pub struct CappedFile {
    path: PathBuf,
    /// `None` only if reopening failed after a rotation.
    file: Option<File>,
    written: u64,
    limit: u64,
}

impl CappedFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::with_limit(path, MAX_FILE_BYTES)
    }

    fn with_limit(path: &Path, limit: u64) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = append(path)?;
        let written = file.metadata()?.len();
        Ok(Self {
            path: path.to_owned(),
            file: Some(file),
            written,
            limit,
        })
    }

    fn rotate(&mut self) -> io::Result<()> {
        // Windows cannot rename a file that is still open.
        self.file = None;
        let mut previous = self.path.clone().into_os_string();
        previous.push(".1");
        fs::rename(&self.path, previous)?;
        self.file = Some(append(&self.path)?);
        self.written = 0;
        Ok(())
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

impl Write for CappedFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let full = self.written > 0 && self.written + bytes.len() as u64 > self.limit;
        if full || self.file.is_none() {
            self.rotate()?;
        }
        let Some(file) = &mut self.file else {
            return Err(io::Error::other("the log file is not open"));
        };
        let n = file.write(bytes)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), File::flush)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_previous_file_and_stays_within_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("app.log");
        let mut log = CappedFile::with_limit(&path, 10).unwrap();
        for line in ["1111\n", "2222\n", "3333\n", "4444\n", "5555\n"] {
            log.write_all(line.as_bytes()).unwrap();
        }
        let previous = path.with_file_name("app.log.1");
        assert_eq!(fs::read_to_string(&previous).unwrap(), "3333\n4444\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "5555\n");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
    }

    #[test]
    fn reopening_continues_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        for _ in 0..2 {
            let mut log = CappedFile::with_limit(&path, 10).unwrap();
            log.write_all(b"1234\n").unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "1234\n1234\n");
        let mut log = CappedFile::with_limit(&path, 10).unwrap();
        log.write_all(b"x\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "x\n");
    }
}
