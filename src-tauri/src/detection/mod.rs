//! Phase 2: selected-file detection from Windows File Explorer.
//!
//! The global shortcut only reports that a key was pressed. It does not carry
//! Explorer's selected files. This module:
//! 1. Records which window is in the foreground at press time.
//! 2. Reads the selected items of that exact Explorer window through Windows
//!    Shell COM on a worker thread (see `explorer.rs`).
//! 3. Validates the paths, reads file information and builds a structured
//!    result (see `model.rs`).
//! 4. Stores the result and sends it to the frontend as `selection-detected`.
//!
//! Windows handles and COM objects never leave Rust.

pub mod model;
pub mod pipeline;

#[cfg(windows)]
mod explorer;

#[cfg(not(windows))]
mod explorer {
    //! Stub for non-Windows builds. The product targets Windows only; the stub
    //! keeps `cargo check` working on other systems.
    use crate::detection::pipeline::{
        ForegroundTarget, RawSelection, SelectionError, SelectionProvider,
    };

    pub fn capture_foreground() -> ForegroundTarget {
        ForegroundTarget::Other
    }

    pub struct WindowsSelectionProvider;

    impl SelectionProvider for WindowsSelectionProvider {
        fn selected_paths(
            &self,
            _foreground: ForegroundTarget,
        ) -> Result<RawSelection, SelectionError> {
            Err(SelectionError::NotExplorer)
        }
    }
}

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use crate::events;
use crate::logging;
use crate::AppState;
use pipeline::ForegroundTarget;

pub use model::DetectionResult;

/// Record the window that is in the foreground right now.
///
/// Call this on the shortcut thread before ConvertIt shows or focuses any
/// window, so the recorded window is the one the user was working in.
pub fn capture_foreground() -> ForegroundTarget {
    explorer::capture_foreground()
}

/// Start one detection on a worker thread.
///
/// Returns `false` when a detection is already running. In that case the press
/// is ignored, so repeated shortcut presses never start duplicate work.
/// The UI thread is not blocked: Windows calls, COM and file reads run here.
pub fn start_detection(app: &AppHandle, foreground: ForegroundTarget) -> bool {
    let gate = {
        let state = app.state::<AppState>();
        Arc::clone(&state.detection_gate)
    };
    let Some(permit) = gate.enter() else {
        return false;
    };

    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("convertit-detect".to_string())
        .spawn(move || {
            // The permit releases the gate when this worker ends, even on panic.
            let _permit = permit;
            let result = pipeline::detect(&explorer::WindowsSelectionProvider, foreground);

            let state = handle.state::<AppState>();
            match state.last_detection.lock() {
                Ok(mut slot) => *slot = Some(result.clone()),
                Err(_) => logging::warn("could not store the detection result: state lock failed"),
            }
            if let Err(error) = handle.emit(events::SELECTION_DETECTED, &result) {
                logging::warn(&format!(
                    "could not send the selection-detected event: {error}"
                ));
            }
        });

    match spawned {
        Ok(_) => true,
        Err(error) => {
            // On spawn failure the closure is dropped, so the permit releases the gate.
            logging::error(&format!("could not start the detection thread: {error}"));
            false
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Small temporary folder that is removed when the test ends.
    pub(crate) struct TempDir(pub PathBuf);

    impl TempDir {
        pub(crate) fn new(name: &str) -> Self {
            let id = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "convertit-detection-test-{name}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        pub(crate) fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Create a file with `bytes` zero bytes inside the temporary folder.
    pub(crate) fn file(dir: &TempDir, name: &str, bytes: usize) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, vec![0u8; bytes]).expect("write temp file");
        path
    }
}
