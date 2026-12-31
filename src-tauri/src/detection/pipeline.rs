use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::detection::model::{self, DetectionResult};

/// The window that was in the foreground when the shortcut was pressed.
///
/// The raw window handle stays inside Rust. It is never sent to the frontend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForegroundTarget {
    /// File Explorer window with this raw window handle value.
    Explorer(i64),
    /// Any other window, including ConvertIt itself.
    Other,
}

/// Why File Explorer could not provide selected items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionError {
    /// The foreground window is not File Explorer.
    NotExplorer,
    /// The Explorer window closed or changed while the selection was read.
    ExplorerClosed,
    /// Another Windows Shell error.
    Unavailable(String),
}

impl SelectionError {
    /// Readable error text for the user and the log.
    pub fn message(&self) -> String {
        match self {
            SelectionError::NotExplorer => {
                "No File Explorer window is active. Open File Explorer, select files, then press the shortcut."
                    .to_string()
            }
            SelectionError::ExplorerClosed => {
                "File Explorer closed or changed before the selection could be read.".to_string()
            }
            SelectionError::Unavailable(detail) => {
                format!("Windows could not read the Explorer selection. {detail}")
            }
        }
    }
}

/// Paths returned by the Explorer integration, before validation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawSelection {
    pub paths: Vec<PathBuf>,
    /// Selected items that had no file path on disk (for example virtual items).
    pub skipped_count: usize,
}

/// Reads the selected items for a captured foreground window.
///
/// The real implementation uses Windows Shell COM (see `explorer.rs`).
/// Tests use a fake implementation, so the pipeline can be tested without Windows.
pub trait SelectionProvider {
    fn selected_paths(
        &self,
        foreground: ForegroundTarget,
    ) -> Result<RawSelection, SelectionError>;
}

/// Run one detection: read the selection, validate the paths, build the result.
///
/// A panic inside the provider is turned into a `failed` result, so a worker
/// failure is never silent and an old successful result is never kept. (The
/// release profile uses `panic = "abort"`, where a panic ends the process.)
pub fn detect(provider: &dyn SelectionProvider, foreground: ForegroundTarget) -> DetectionResult {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match provider.selected_paths(foreground) {
            Ok(raw) => model::assemble(raw.paths, raw.skipped_count),
            Err(SelectionError::NotExplorer) => model::no_explorer(),
            Err(error) => model::failed(&error.message()),
        }
    }));
    match outcome {
        Ok(result) => result,
        Err(_) => {
            crate::logging::error("detection: the selection provider panicked; reporting failed");
            model::failed("File detection stopped with an internal error.")
        }
    }
}

/// Stops a second detection while one is still running.
///
/// The shortcut callback enters the gate before it starts a worker thread.
/// `None` means a detection is in progress, so the new press is ignored.
#[derive(Debug, Default)]
pub struct DetectionGate {
    busy: AtomicBool,
}

impl DetectionGate {
    pub fn new() -> Self {
        Self {
            busy: AtomicBool::new(false),
        }
    }

    /// Enter the gate. The returned permit releases the gate when dropped.
    pub fn enter(self: &Arc<Self>) -> Option<DetectionPermit> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            Some(DetectionPermit {
                gate: Arc::clone(self),
            })
        } else {
            None
        }
    }

    /// True while a detection is running.
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
}

/// Keeps the gate closed until the detection ends or the thread stops.
#[derive(Debug)]
pub struct DetectionPermit {
    gate: Arc<DetectionGate>,
}

impl Drop for DetectionPermit {
    fn drop(&mut self) {
        self.gate.busy.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::model::{DetectionStatus, FileCategory};
    use crate::detection::test_support::{file, TempDir};
    use std::collections::HashMap;
    use std::cell::RefCell;

    /// Fake provider with one entry per Explorer window handle.
    /// The requested handle chooses the window, never the first entry.
    struct FakeProvider {
        windows: HashMap<i64, RawSelection>,
        error: Option<SelectionError>,
        calls: RefCell<Vec<ForegroundTarget>>,
    }

    impl FakeProvider {
        fn new() -> Self {
            Self {
                windows: HashMap::new(),
                error: None,
                calls: RefCell::new(Vec::new()),
            }
        }

        fn with_window(mut self, handle: i64, raw: RawSelection) -> Self {
            self.windows.insert(handle, raw);
            self
        }

        fn failing(error: SelectionError) -> Self {
            Self {
                error: Some(error),
                ..Self::new()
            }
        }

        fn calls(&self) -> Vec<ForegroundTarget> {
            self.calls.borrow().clone()
        }
    }

    impl SelectionProvider for FakeProvider {
        fn selected_paths(
            &self,
            foreground: ForegroundTarget,
        ) -> Result<RawSelection, SelectionError> {
            self.calls.borrow_mut().push(foreground);
            match foreground {
                ForegroundTarget::Other => Err(SelectionError::NotExplorer),
                ForegroundTarget::Explorer(handle) => {
                    if let Some(error) = &self.error {
                        return Err(error.clone());
                    }
                    self.windows
                        .get(&handle)
                        .cloned()
                        .ok_or(SelectionError::ExplorerClosed)
                }
            }
        }
    }

    fn selection(paths: Vec<PathBuf>) -> RawSelection {
        RawSelection {
            paths,
            skipped_count: 0,
        }
    }

    #[test]
    fn shortcut_from_another_application_returns_no_explorer() {
        let dir = TempDir::new("other-app");
        let stale = file(&dir, "old-selection.png", 10);
        let provider = FakeProvider::new().with_window(100, selection(vec![stale]));

        let result = detect(&provider, ForegroundTarget::Other);

        assert_eq!(result.status, DetectionStatus::NoExplorer);
        assert_eq!(result.item_count, 0);
        assert!(result.files.is_empty(), "must not return a stale selection");
        assert!(result.message.contains("No File Explorer window is active"));
        assert_eq!(provider.calls(), vec![ForegroundTarget::Other]);
    }

    #[test]
    fn explorer_closing_during_detection_returns_failed() {
        let provider = FakeProvider::failing(SelectionError::ExplorerClosed);

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::Failed);
        assert!(result.message.contains("could not be read"));
        assert!(result
            .error
            .expect("error text")
            .contains("closed or changed"));
    }

    #[test]
    fn shell_error_returns_failed_with_details() {
        let provider = FakeProvider::failing(SelectionError::Unavailable("test detail".to_string()));

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::Failed);
        let error = result.error.expect("error text");
        assert!(error.contains("Windows could not read the Explorer selection"));
        assert!(error.contains("test detail"));
    }

    #[test]
    fn explorer_with_empty_selection_returns_empty_status() {
        let provider = FakeProvider::new().with_window(100, RawSelection::default());

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::EmptySelection);
        assert_eq!(result.item_count, 0);
    }

    #[test]
    fn one_selected_file_is_returned_with_full_information() {
        let dir = TempDir::new("single");
        let path = file(&dir, "photo.png", 1024);
        let provider = FakeProvider::new().with_window(100, selection(vec![path.clone()]));

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::Success);
        assert_eq!(result.item_count, 1);
        assert_eq!(result.files[0].path, path.to_string_lossy());
        assert_eq!(result.files[0].name, "photo.png");
        assert_eq!(result.files[0].extension.as_deref(), Some("png"));
        assert_eq!(result.files[0].size_bytes, Some(1024));
        assert_eq!(result.files[0].category, FileCategory::Image);
        assert_eq!(result.files[0].mime_type.as_deref(), Some("image/png"));
    }

    #[test]
    fn multiple_files_with_mixed_types_are_returned() {
        let dir = TempDir::new("multi");
        let png = file(&dir, "photo.png", 10);
        let pdf = file(&dir, "document.pdf", 20);
        let docx = file(&dir, "report.docx", 30);
        let provider = FakeProvider::new().with_window(
            100,
            selection(vec![png, pdf, docx]),
        );

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::Success);
        assert_eq!(result.item_count, 3);
        let categories: Vec<FileCategory> =
            result.files.iter().map(|item| item.category).collect();
        assert_eq!(
            categories,
            vec![
                FileCategory::Image,
                FileCategory::Pdf,
                FileCategory::Document
            ]
        );
    }

    #[test]
    fn selected_folder_is_returned_as_a_directory() {
        let dir = TempDir::new("folder");
        let folder = dir.join("My Folder");
        std::fs::create_dir(&folder).unwrap();
        let provider = FakeProvider::new().with_window(100, selection(vec![folder]));

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::Success);
        assert!(result.files[0].is_directory);
        assert_eq!(result.files[0].category, FileCategory::Folder);
        assert_eq!(result.files[0].size_bytes, None);
    }

    #[test]
    fn deleted_or_inaccessible_file_gives_partial_failure() {
        let dir = TempDir::new("deleted");
        let good = file(&dir, "photo.png", 10);
        let gone = file(&dir, "gone.pdf", 10);
        std::fs::remove_file(&gone).unwrap();
        let provider = FakeProvider::new().with_window(100, selection(vec![good, gone]));

        let result = detect(&provider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::PartialFailure);
        assert_eq!(result.available_count, 1);
        assert_eq!(result.unavailable_count, 1);
        assert_eq!(result.files[1].name, "gone.pdf");
        assert!(!result.files[1].available);
        assert_eq!(result.files[1].problem.as_deref(), Some("The file no longer exists."));
    }

    #[test]
    fn only_the_active_explorer_window_is_read() {
        let dir = TempDir::new("windows");
        let from_first = file(&dir, "first.png", 10);
        let from_second = file(&dir, "second.pdf", 20);
        let provider = FakeProvider::new()
            .with_window(100, selection(vec![from_first]))
            .with_window(200, selection(vec![from_second]));

        let result = detect(&provider, ForegroundTarget::Explorer(200));

        assert_eq!(result.item_count, 1);
        assert_eq!(result.files[0].name, "second.pdf");
    }

    #[test]
    fn a_window_that_disappeared_does_not_fall_back_to_another_window() {
        let dir = TempDir::new("gone-window");
        let other = file(&dir, "other.png", 10);
        let provider = FakeProvider::new().with_window(100, selection(vec![other]));

        let result = detect(&provider, ForegroundTarget::Explorer(999));

        assert_eq!(result.status, DetectionStatus::Failed);
        assert_eq!(result.item_count, 0);
    }

    #[test]
    fn panicking_provider_gives_failed_and_not_an_old_success() {
        struct PanickingProvider;
        impl SelectionProvider for PanickingProvider {
            fn selected_paths(
                &self,
                _foreground: ForegroundTarget,
            ) -> Result<RawSelection, SelectionError> {
                panic!("simulated provider failure");
            }
        }

        let result = detect(&PanickingProvider, ForegroundTarget::Explorer(100));

        assert_eq!(result.status, DetectionStatus::Failed);
        assert_eq!(result.item_count, 0);
        assert!(result.files.is_empty());
        assert!(result.error.unwrap().contains("internal error"));
    }

    #[test]
    fn gate_release_after_failure_allows_the_next_press() {
        let gate = Arc::new(DetectionGate::new());
        let permit = gate.enter().expect("first press");
        assert!(gate.enter().is_none());
        drop(permit);

        let next = gate.enter().expect("press after the failed detection");
        assert!(gate.is_busy());
        drop(next);
        assert!(!gate.is_busy());
    }

    #[test]
    fn repeated_shortcut_presses_are_ignored_while_detection_runs() {
        let gate = Arc::new(DetectionGate::new());

        let first = gate.enter().expect("first press starts detection");
        assert!(gate.is_busy());
        assert!(gate.enter().is_none(), "second press is ignored");
        assert!(gate.enter().is_none(), "third press is ignored");

        drop(first);
        assert!(!gate.is_busy());
        assert!(gate.enter().is_some(), "a new press works after detection ends");
    }

    #[test]
    fn dropping_the_permit_releases_a_panicking_worker() {
        let gate = Arc::new(DetectionGate::new());

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _permit = gate.enter().expect("enter");
            panic!("simulated worker failure");
        }));

        assert!(result.is_err());
        assert!(!gate.is_busy());
    }
}
