use std::fs::{DirBuilder, File, OpenOptions, TryLockError};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use stenogram::app::{App, needs_data};
use stenogram::approval::{Approver, Lang};
use stenogram::cli;
use stenogram::error::{Error, Result};
use stenogram::td::Transport;
use stenogram::term::Tty;
use stenogram::vault::VaultStore;

/// Shorter than the two minutes after which Claude Code stops a command by default.
#[cfg(target_os = "macos")]
const WINDOW_TIMEOUT: f64 = 90.0;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stenogram: {e}");
            ExitCode::from(e.kind as u8)
        }
    }
}

fn run() -> Result<()> {
    let args = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string().map_err(|_| Error::usage("the arguments are not valid UTF-8")))
        .collect::<Result<Vec<_>>>()?;
    let args = cli::parse(args.into_iter())?;
    let data = data_directory()?;
    let _lock = if needs_data(&args.command) { Some(lock(&data)?) } else { None };
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let (store, approver) = system();
    App {
        store: &*store,
        approver: &*approver,
        terminal: &mut Tty,
        connect: &connect,
        out: &mut std::io::stdout().lock(),
        data,
        lang: Lang::from_locale(&locale),
    }
    .run(args)
}

fn data_directory() -> Result<PathBuf> {
    let home = std::env::home_dir().ok_or_else(|| Error::failed("no home folder"))?;
    Ok(home.join(if cfg!(target_os = "macos") {
        "Library/Application Support/Stenogram"
    } else {
        ".local/share/stenogram"
    }))
}

/// TDLib's database takes one process at a time, so commands wait for each other.
fn lock(data: &Path) -> Result<File> {
    DirBuilder::new().recursive(true).mode(0o700).create(data)?;
    let file = OpenOptions::new().create(true).append(true).mode(0o600).open(data.join("lock"))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(e)) => return Err(e.into()),
            Err(TryLockError::WouldBlock) if Instant::now() > deadline => {
                return Err(Error::failed(
                    "another stenogram command is still running, perhaps waiting for an answer in its window",
                ));
            }
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[cfg(feature = "tdlib")]
fn connect() -> Result<Box<dyn Transport>> {
    Ok(Box::new(stenogram::td::ffi::TdJson::new()))
}

#[cfg(not(feature = "tdlib"))]
fn connect() -> Result<Box<dyn Transport>> {
    Err(Error::failed("this build has no TDLib inside"))
}

#[cfg(target_os = "macos")]
fn system() -> (Box<dyn VaultStore>, Box<dyn Approver>) {
    use stenogram::macos::{AlertWindow, Keychain};
    (
        Box::new(Keychain::new("stenogram")),
        Box::new(AlertWindow { timeout_seconds: WINDOW_TIMEOUT }),
    )
}

/// Other systems compile for the tests, but have nowhere safe to keep the keys yet.
#[cfg(not(target_os = "macos"))]
fn system() -> (Box<dyn VaultStore>, Box<dyn Approver>) {
    struct Unsupported;
    fn error<T>() -> Result<T> {
        Err(Error::failed("only macOS is supported so far"))
    }
    impl VaultStore for Unsupported {
        fn load(&self) -> Result<Option<String>> {
            error()
        }
        fn save(&self, _: &str) -> Result<()> {
            error()
        }
        fn delete(&self) -> Result<()> {
            error()
        }
    }
    impl Approver for Unsupported {
        fn ask(&self, _: &stenogram::approval::Question) -> Result<bool> {
            error()
        }
    }
    (Box::new(Unsupported), Box::new(Unsupported))
}
