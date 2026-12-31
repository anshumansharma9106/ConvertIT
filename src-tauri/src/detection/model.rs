use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Overall outcome of one detection request.
///
/// Sent to the frontend as a lowercase string: `success`, `emptySelection`,
/// `partialFailure`, `failed`, `noExplorer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DetectionStatus {
    /// At least one item was retrieved and every item is readable.
    Success,
    /// File Explorer is in the foreground, but nothing is selected.
    EmptySelection,
    /// Some items were retrieved, but at least one could not be read.
    PartialFailure,
    /// The Explorer selection could not be read at all.
    Failed,
    /// The foreground window is not File Explorer.
    NoExplorer,
}

/// Broad file group, used later to choose the available operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileCategory {
    Image,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Video,
    Audio,
    Archive,
    Text,
    Code,
    Executable,
    Folder,
    Other,
}

/// One selected item from File Explorer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedFile {
    /// Full path on disk. Empty string is never produced for Windows Shell items.
    pub path: String,
    /// File or folder name without the folder part.
    pub name: String,
    /// Lowercase extension without the dot, for example `png`.
    pub extension: Option<String>,
    /// Size in bytes for files. `None` for folders or unreadable items.
    pub size_bytes: Option<u64>,
    /// Broad file group for later operations.
    pub category: FileCategory,
    /// MIME type from the extension, when known.
    pub mime_type: Option<String>,
    /// True for folders.
    pub is_directory: bool,
    /// True when the path passed validation and could be read.
    pub available: bool,
    /// Reason why the item is not available.
    pub problem: Option<String>,
}

/// Complete result of one detection request, sent to the frontend.
///
/// Contains only file information. No Windows handles or COM objects are exposed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionResult {
    pub status: DetectionStatus,
    /// Number of items in `files`.
    pub item_count: usize,
    /// Items that passed validation and could be read.
    pub available_count: usize,
    /// Items that could not be read (deleted, inaccessible, invalid path).
    pub unavailable_count: usize,
    /// Selected Explorer items that had no file path on disk (for example virtual items).
    pub skipped_count: usize,
    pub files: Vec<SelectedFile>,
    /// Short status text for the user.
    pub message: String,
    /// Error details for a failed or partial result.
    pub error: Option<String>,
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// Result when the foreground window is not File Explorer.
pub fn no_explorer() -> DetectionResult {
    DetectionResult {
        status: DetectionStatus::NoExplorer,
        item_count: 0,
        available_count: 0,
        unavailable_count: 0,
        skipped_count: 0,
        files: Vec::new(),
        message: "No File Explorer window is active. Open File Explorer, select files, then press the shortcut."
            .to_string(),
        error: None,
    }
}

/// Result when the selection could not be read at all.
pub fn failed(detail: &str) -> DetectionResult {
    DetectionResult {
        status: DetectionStatus::Failed,
        item_count: 0,
        available_count: 0,
        unavailable_count: 0,
        skipped_count: 0,
        files: Vec::new(),
        message: "The File Explorer selection could not be read.".to_string(),
        error: Some(detail.to_string()),
    }
}

/// True when the path is a full path and has no NUL character.
///
/// Only full paths are accepted. Relative paths and shell paths are rejected
/// before any file system call.
pub fn is_valid_absolute_path(path: &Path) -> bool {
    path.is_absolute() && !path.as_os_str().to_string_lossy().contains('\0')
}

fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .filter(|ext| !ext.is_empty())
}

/// Broad category for an extension. Directories are handled by `inspect_path`.
pub fn category_for(extension: Option<&str>) -> FileCategory {
    let Some(ext) = extension else {
        return FileCategory::Other;
    };
    let lower = ext.to_ascii_lowercase();
    match lower.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg" | "ico"
        | "heic" | "heif" | "avif" | "raw" | "cr2" | "nef" => FileCategory::Image,
        "pdf" => FileCategory::Pdf,
        "doc" | "docx" | "odt" | "rtf" | "pages" | "wps" => FileCategory::Document,
        "xls" | "xlsx" | "ods" | "csv" | "tsv" | "numbers" => FileCategory::Spreadsheet,
        "ppt" | "pptx" | "odp" | "key" => FileCategory::Presentation,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "3gp"
        | "flv" => FileCategory::Video,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "oga" | "m4a" | "wma" | "opus" | "aiff"
        | "aif" => FileCategory::Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "iso" | "cab" => {
            FileCategory::Archive
        }
        "txt" | "md" | "markdown" | "log" | "ini" | "cfg" | "conf" => FileCategory::Text,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "py" | "java" | "c" | "cc"
        | "cpp" | "h" | "hpp" | "cs" | "go" | "rb" | "php" | "swift" | "kt" | "html" | "htm"
        | "css" | "scss" | "less" | "sh" | "ps1" | "bat" | "cmd" | "sql" | "json" | "xml"
        | "yaml" | "yml" | "toml" => FileCategory::Code,
        "exe" | "dll" | "msi" | "com" | "scr" | "sys" | "ocx" | "drv" => FileCategory::Executable,
        _ => FileCategory::Other,
    }
}

/// MIME type for an extension, when known.
///
/// This is a small built-in table for common file types. It avoids a large
/// lookup crate for a test interface.
pub fn mime_for(extension: Option<&str>) -> Option<&'static str> {
    let lower = extension?.to_ascii_lowercase();
    let mime = match lower.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "heic" | "heif" => "image/heic",
        "avif" => "image/avif",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "odt" => "application/vnd.oasis.opendocument.text",
        "rtf" => "application/rtf",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "csv" => "text/csv",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "webm" => "video/webm",
        "mpg" | "mpeg" => "video/mpeg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "wma" => "audio/x-ms-wma",
        "opus" => "audio/opus",
        "zip" => "application/zip",
        "rar" => "application/vnd.rar",
        "7z" => "application/x-7z-compressed",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "bz2" => "application/x-bzip2",
        "xz" => "application/x-xz",
        "iso" => "application/x-iso9660-image",
        "txt" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "log" => "text/plain",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" | "cjs" => "text/javascript",
        "json" => "application/json",
        "xml" => "application/xml",
        "yaml" | "yml" => "application/yaml",
        "sql" => "application/sql",
        "exe" | "dll" => "application/vnd.microsoft.portable-executable",
        "msi" => "application/x-msi",
        _ => return None,
    };
    Some(mime)
}

fn problem_for(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "The file no longer exists.".to_string(),
        std::io::ErrorKind::PermissionDenied => "Access is denied.".to_string(),
        _ => format!("The item cannot be read. ({error})"),
    }
}

/// Validate one retrieved path and build its file information.
///
/// The path comes from Windows Shell, but it is still checked here: it must be
/// a full path, and the file system is read with metadata only. Nothing is written.
/// Symbolic links are followed; a broken link is reported as missing.
pub fn inspect_path(path: &Path) -> SelectedFile {
    let display = path.to_string_lossy().to_string();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| display.clone());
    let extension = extension_of(path);
    let mime_type = mime_for(extension.as_deref()).map(str::to_string);

    if !is_valid_absolute_path(path) {
        return SelectedFile {
            path: display,
            name,
            extension,
            size_bytes: None,
            category: FileCategory::Other,
            mime_type: None,
            is_directory: false,
            available: false,
            problem: Some("The path is not a full file path.".to_string()),
        };
    }

    match fs::metadata(path) {
        Ok(metadata) => {
            let is_directory = metadata.is_dir();
            let category = if is_directory {
                FileCategory::Folder
            } else {
                category_for(extension.as_deref())
            };
            // Folders have no size. Special file types report None as well.
            let size_bytes = if metadata.is_file() {
                Some(metadata.len())
            } else {
                None
            };
            SelectedFile {
                path: display,
                name,
                extension,
                size_bytes,
                category,
                mime_type,
                is_directory,
                available: true,
                problem: None,
            }
        }
        Err(error) => {
            let category = category_for(extension.as_deref());
            SelectedFile {
                path: display,
                name,
                extension,
                size_bytes: None,
                category,
                mime_type,
                is_directory: false,
                available: false,
                problem: Some(problem_for(&error)),
            }
        }
    }
}

/// Build the structured result from the raw paths returned by Explorer.
///
/// Duplicate paths (same path in different letter case) are removed.
pub fn assemble(paths: Vec<PathBuf>, skipped_count: usize) -> DetectionResult {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for path in paths {
        // Windows paths are case-insensitive. Compare them in one letter case.
        let key = path.to_string_lossy().to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        files.push(inspect_path(&path));
    }

    let item_count = files.len();
    let unavailable_count = files.iter().filter(|file| !file.available).count();
    let available_count = item_count - unavailable_count;

    if item_count == 0 {
        if skipped_count > 0 {
            return DetectionResult {
                status: DetectionStatus::Failed,
                item_count: 0,
                available_count: 0,
                unavailable_count: 0,
                skipped_count,
                files,
                message: "The selected items could not be read.".to_string(),
                error: Some(format!(
                    "{} had no file path on disk.",
                    plural(skipped_count, "selected item")
                )),
            };
        }
        return DetectionResult {
            status: DetectionStatus::EmptySelection,
            item_count: 0,
            available_count: 0,
            unavailable_count: 0,
            skipped_count: 0,
            files: Vec::new(),
            message: "File Explorer is open, but no files are selected.".to_string(),
            error: None,
        };
    }

    // Unreadable items are partial failures. The readable items stay in the list.
    if unavailable_count > 0 || skipped_count > 0 {
        let unreadable = unavailable_count + skipped_count;
        let total = item_count + skipped_count;
        let mut problems: Vec<String> = files
            .iter()
            .filter_map(|file| {
                file.problem
                    .as_ref()
                    .map(|problem| format!("{}: {problem}", file.name))
            })
            .collect();
        if skipped_count > 0 {
            problems.push(format!(
                "{} had no file path on disk.",
                plural(skipped_count, "selected item")
            ));
        }
        return DetectionResult {
            status: DetectionStatus::PartialFailure,
            item_count,
            available_count,
            unavailable_count,
            skipped_count,
            files,
            message: format!(
                "{} detected. {unreadable} of {total} could not be read.",
                plural(item_count, "item")
            ),
            error: Some(problems.join(" ")),
        };
    }

    DetectionResult {
        status: DetectionStatus::Success,
        item_count,
        available_count,
        unavailable_count: 0,
        skipped_count: 0,
        files,
        message: format!("{} detected.", plural(item_count, "item")),
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::test_support::{file, TempDir};

    #[test]
    fn common_extensions_get_a_category_and_mime_type() {
        assert_eq!(category_for(Some("png")), FileCategory::Image);
        assert_eq!(category_for(Some("PDF")), FileCategory::Pdf);
        assert_eq!(category_for(Some("docx")), FileCategory::Document);
        assert_eq!(category_for(Some("xlsx")), FileCategory::Spreadsheet);
        assert_eq!(category_for(Some("pptx")), FileCategory::Presentation);
        assert_eq!(category_for(Some("mp4")), FileCategory::Video);
        assert_eq!(category_for(Some("mp3")), FileCategory::Audio);
        assert_eq!(category_for(Some("zip")), FileCategory::Archive);
        assert_eq!(category_for(Some("txt")), FileCategory::Text);
        assert_eq!(category_for(Some("rs")), FileCategory::Code);
        assert_eq!(category_for(Some("exe")), FileCategory::Executable);
        assert_eq!(category_for(Some("unknown-ext")), FileCategory::Other);
        assert_eq!(category_for(None), FileCategory::Other);

        assert_eq!(mime_for(Some("png")), Some("image/png"));
        assert_eq!(mime_for(Some("pdf")), Some("application/pdf"));
        assert_eq!(mime_for(Some("docx")), Some(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        ));
        assert_eq!(mime_for(Some("unknown-ext")), None);
        assert_eq!(mime_for(None), None);
    }

    #[test]
    fn inspect_file_returns_name_extension_size_and_type() {
        let dir = TempDir::new("inspect-file");
        let path = file(&dir, "photo.PNG", 2048);

        let item = inspect_path(&path);

        assert!(item.available);
        assert!(!item.is_directory);
        assert_eq!(item.name, "photo.PNG");
        assert_eq!(item.extension.as_deref(), Some("png"));
        assert_eq!(item.size_bytes, Some(2048));
        assert_eq!(item.category, FileCategory::Image);
        assert_eq!(item.mime_type.as_deref(), Some("image/png"));
        assert_eq!(item.problem, None);
        assert_eq!(item.path, path.to_string_lossy());
    }

    #[test]
    fn inspect_directory_marks_it_as_a_folder_without_size() {
        let dir = TempDir::new("inspect-folder");
        let folder = dir.join("sub folder");
        fs::create_dir(&folder).unwrap();

        let item = inspect_path(&folder);

        assert!(item.available);
        assert!(item.is_directory);
        assert_eq!(item.category, FileCategory::Folder);
        assert_eq!(item.size_bytes, None);
        assert_eq!(item.mime_type, None);
        assert_eq!(item.name, "sub folder");
    }

    #[test]
    fn missing_file_is_unavailable_with_a_clear_problem() {
        let dir = TempDir::new("missing");
        let missing = dir.join("does-not-exist.pdf");

        let item = inspect_path(&missing);

        assert!(!item.available);
        assert_eq!(item.problem.as_deref(), Some("The file no longer exists."));
        assert_eq!(item.category, FileCategory::Pdf);
        assert_eq!(item.size_bytes, None);
    }

    #[test]
    fn deleted_file_after_selection_is_reported_as_missing() {
        let dir = TempDir::new("deleted");
        let path = file(&dir, "report.docx", 10);
        fs::remove_file(&path).unwrap();

        let item = inspect_path(&path);

        assert!(!item.available);
        assert_eq!(item.problem.as_deref(), Some("The file no longer exists."));
    }

    #[test]
    fn relative_and_invalid_paths_are_rejected() {
        assert!(!is_valid_absolute_path(Path::new("photo.png")));
        assert!(!is_valid_absolute_path(Path::new(".\\photo.png")));
        assert!(!is_valid_absolute_path(Path::new("C:\\bad\0name.png")));

        let item = inspect_path(Path::new("photo.png"));
        assert!(!item.available);
        assert_eq!(item.problem.as_deref(), Some("The path is not a full file path."));
        assert_eq!(item.size_bytes, None);
    }

    #[test]
    fn empty_selection_produces_the_empty_status() {
        let result = assemble(Vec::new(), 0);

        assert_eq!(result.status, DetectionStatus::EmptySelection);
        assert_eq!(result.item_count, 0);
        assert!(result.files.is_empty());
        assert_eq!(result.error, None);
        assert!(result.message.contains("no files are selected"));
    }

    #[test]
    fn multiple_mixed_files_produce_a_success_result() {
        let dir = TempDir::new("mixed");
        let png = file(&dir, "photo.png", 100);
        let pdf = file(&dir, "document.pdf", 200);
        let docx = file(&dir, "report.docx", 300);

        let result = assemble(vec![png, pdf, docx], 0);

        assert_eq!(result.status, DetectionStatus::Success);
        assert_eq!(result.item_count, 3);
        assert_eq!(result.available_count, 3);
        assert_eq!(result.unavailable_count, 0);
        assert_eq!(result.files[0].category, FileCategory::Image);
        assert_eq!(result.files[0].size_bytes, Some(100));
        assert_eq!(result.files[1].category, FileCategory::Pdf);
        assert_eq!(result.files[2].category, FileCategory::Document);
        assert_eq!(result.message, "3 items detected.");
        assert_eq!(result.error, None);
    }

    #[test]
    fn single_file_uses_singular_wording() {
        let dir = TempDir::new("single");
        let path = file(&dir, "note.txt", 5);

        let result = assemble(vec![path], 0);

        assert_eq!(result.status, DetectionStatus::Success);
        assert_eq!(result.message, "1 item detected.");
    }

    #[test]
    fn folder_and_file_mix_keeps_the_directory_flag() {
        let dir = TempDir::new("folder-mix");
        let documents = dir.join("Documents");
        fs::create_dir(&documents).unwrap();
        let path = file(&dir, "note.txt", 5);

        let result = assemble(vec![documents, path], 0);

        assert_eq!(result.status, DetectionStatus::Success);
        assert!(result.files[0].is_directory);
        assert_eq!(result.files[0].category, FileCategory::Folder);
        assert!(!result.files[1].is_directory);
    }

    #[test]
    fn unreadable_item_gives_partial_failure_and_keeps_good_items() {
        let dir = TempDir::new("partial");
        let good = file(&dir, "photo.png", 50);
        let missing = dir.join("deleted.pdf");

        let result = assemble(vec![good, missing], 0);

        assert_eq!(result.status, DetectionStatus::PartialFailure);
        assert_eq!(result.item_count, 2);
        assert_eq!(result.available_count, 1);
        assert_eq!(result.unavailable_count, 1);
        assert!(result.files[0].available);
        assert!(!result.files[1].available);
        assert!(result.message.contains("2 items detected"));
        assert!(result.message.contains("1 of 2 could not be read"));
        let error = result.error.expect("partial result has details");
        assert!(error.contains("deleted.pdf"));
        assert!(error.contains("no longer exists"));
    }

    #[test]
    fn items_without_a_path_are_counted_as_skipped() {
        let dir = TempDir::new("skipped");
        let good = file(&dir, "photo.png", 50);

        let result = assemble(vec![good], 1);

        assert_eq!(result.status, DetectionStatus::PartialFailure);
        assert_eq!(result.item_count, 1);
        assert_eq!(result.skipped_count, 1);
        assert!(result.message.contains("1 of 2 could not be read"));
        let error = result.error.expect("details");
        assert!(error.contains("had no file path"));
    }

    #[test]
    fn only_virtual_items_produce_a_failed_result() {
        let result = assemble(Vec::new(), 2);

        assert_eq!(result.status, DetectionStatus::Failed);
        assert_eq!(result.skipped_count, 2);
        assert!(result.error.unwrap().contains("no file path"));
    }

    #[test]
    fn duplicate_paths_are_removed_case_insensitively() {
        let dir = TempDir::new("duplicates");
        let path = file(&dir, "photo.png", 50);
        let same = PathBuf::from(path.to_string_lossy().to_uppercase());

        let result = assemble(vec![path, same], 0);

        assert_eq!(result.item_count, 1);
    }

    #[test]
    fn unicode_names_and_folders_are_read_without_loss() {
        let dir = TempDir::new("unicode");
        let folder = dir.join("फ़ाइलें");
        fs::create_dir(&folder).unwrap();
        let path = file(&dir, "रिपोर्ट-日本語-😀.txt", 7);

        let result = assemble(vec![folder.clone(), path.clone()], 0);

        assert_eq!(result.status, DetectionStatus::Success);
        assert_eq!(result.files[0].name, "फ़ाइलें");
        assert!(result.files[0].is_directory);
        assert_eq!(result.files[1].name, "रिपोर्ट-日本語-😀.txt");
        assert_eq!(result.files[1].path, path.to_string_lossy());
        assert_eq!(result.files[1].size_bytes, Some(7));
        assert_eq!(result.files[1].extension.as_deref(), Some("txt"));
    }

    #[test]
    fn unc_network_paths_pass_path_validation() {
        assert!(is_valid_absolute_path(Path::new("\\\\server\\share\\file.txt")));
        let item = inspect_path(Path::new("\\\\convertit-no-such-server\\share\\file.txt"));
        // Either the path is unavailable or the network answers; it must never panic.
        assert_eq!(item.path, "\\\\convertit-no-such-server\\share\\file.txt");
        assert_eq!(item.name, "file.txt");
        assert_eq!(item.extension.as_deref(), Some("txt"));
    }

    #[test]
    fn very_long_missing_path_is_reported_and_does_not_panic() {
        let mut long = String::from("C:\\");
        for index in 0..60 {
            long.push_str(&format!("segment-{index:02}-0123456789\\"));
        }
        long.push_str("missing.txt");
        assert!(long.len() > 1000);
        let path = PathBuf::from(&long);

        let item = inspect_path(&path);

        assert!(!item.available);
        assert!(item.problem.is_some());
        assert_eq!(item.size_bytes, None);
        assert_eq!(item.extension.as_deref(), Some("txt"));
    }

    #[test]
    fn file_without_extension_is_available_with_no_type() {
        let dir = TempDir::new("no-ext");
        let path = file(&dir, "README", 3);

        let item = inspect_path(&path);

        assert!(item.available);
        assert_eq!(item.name, "README");
        assert_eq!(item.extension, None);
        assert_eq!(item.category, FileCategory::Other);
        assert_eq!(item.mime_type, None);
    }

    #[test]
    fn result_fields_use_camel_case_for_the_frontend() {
        let value = serde_json::to_value(assemble(Vec::new(), 0)).unwrap();
        assert_eq!(value["status"], "emptySelection");
        assert_eq!(value["itemCount"], 0);
        assert!(value.get("item_count").is_none());
        assert_eq!(value["error"], serde_json::Value::Null);

        let file_value = serde_json::to_value(inspect_path(Path::new("photo.png"))).unwrap();
        assert_eq!(file_value["isDirectory"], false);
        assert_eq!(file_value["available"], false);
        assert_eq!(file_value["sizeBytes"], serde_json::Value::Null);
    }
}
