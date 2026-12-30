use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Folder name for app data. Same value as the app identifier in tauri.conf.json.
const APP_IDENTIFIER: &str = "com.convertit.app";
/// Rotate the log file when it grows past this size.
const LOG_FILE_MAX_BYTES: u64 = 1024 * 1024;

fn log_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))?;
    Some(base.join(APP_IDENTIFIER).join("logs").join("convertit.log"))
}

/// Write an error to stderr and to the log file. Never fails and never panics.
pub fn error(message: &str) {
    write("ERROR", message);
}

/// Write a warning to stderr and to the log file. Never fails and never panics.
pub fn warn(message: &str) {
    write("WARN", message);
}

fn write(level: &str, message: &str) {
    eprintln!("[convertit] {level}: {message}");

    // Unit tests must not write into the user's real log file.
    #[cfg(test)]
    {
        let _ = (level, message);
        return;
    }

    #[cfg(not(test))]
    let _ = level;

    let Some(path) = log_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            eprintln!("[convertit] WARN: could not create the log folder: {error}");
            return;
        }
    }

    if let Ok(metadata) = fs::metadata(&path) {
        if metadata.len() > LOG_FILE_MAX_BYTES {
            let old_path = path.with_extension("log.old");
            let _ = fs::remove_file(&old_path);
            let _ = fs::rename(&path, &old_path);
        }
    }

    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "[{seconds}] {level} {message}");
}
