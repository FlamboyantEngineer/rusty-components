//! Which offered files a file upload accepts: by type, size, count and the owner's own check
//! (after ui-components' `file-rules.ts`), and how its refusals and limits read.

use std::{path::PathBuf, sync::Arc};

use crate::common::part::slice_part;
use crate::{Glyph, content::format_meta_line, strings};

/// A file offered to an upload: chosen in the owner's file chooser, or dropped on the drop zone.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct OfferedFile {
    /// The file's name, with its extension.
    pub name: String,
    /// The MIME type the system reports; empty when it reports none.
    pub mime: String,
    /// The size in bytes.
    pub size: u64,
    /// Where the file is, on a system that gives paths.
    pub path: Option<PathBuf>,
    /// The file's bytes, where the system hands them over (on the web).
    pub bytes: Option<Arc<[u8]>>,
    /// The system does not tell the size: `size` is 0 and the size limits are not checked.
    pub size_unknown: bool,
    /// egui's handle of a dropped file, which reads its contents (`bytes`, or `bytes_async` on the
    /// web, where a file has no path to read).
    pub handle: Option<egui::DroppedFileHandle>,
}

impl PartialEq for OfferedFile {
    fn eq(&self, other: &Self) -> bool {
        let same_handle = match (&self.handle, &other.handle) {
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            (None, None) => true,
            _ => false,
        };
        self.name == other.name
            && self.mime == other.mime
            && self.size == other.size
            && self.path == other.path
            && self.bytes == other.bytes
            && self.size_unknown == other.size_unknown
            && same_handle
    }
}

impl Eq for OfferedFile {}

impl OfferedFile {
    /// A file named `name` of MIME type `mime` (empty when unknown), `size` bytes long.
    pub fn new(name: impl Into<String>, mime: impl Into<String>, size: u64) -> Self {
        Self {
            name: name.into(),
            mime: mime.into(),
            size,
            path: None,
            bytes: None,
            size_unknown: false,
            handle: None,
        }
    }

    /// The file's path.
    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// The file's bytes, which also give its size.
    pub fn bytes(mut self, bytes: Arc<[u8]>) -> Self {
        self.size = bytes.len() as u64;
        self.size_unknown = false;
        self.bytes = Some(bytes);
        self
    }

    /// A file egui reports dropped: its name, its MIME type as its extension gives it, and its
    /// size: from the system where it gives paths, from the browser on the web. A size neither
    /// tells is reported as [`OfferedFile::size_unknown`].
    pub fn from_dropped(dropped: &dyn egui::DroppedFile) -> Self {
        let path = dropped.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mime = mime_of(&name);
        let size = dropped_size(dropped);
        let mut file = Self::new(name, mime, size.unwrap_or(0)).path(path.to_path_buf());
        file.size_unknown = size.is_none();
        file
    }
}

/// The MIME type of a file name's extension, for the common kinds; empty for the rest.
pub fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        "tif" | "tiff" => "image/tiff",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "rtf" => "application/rtf",
        "epub" => "application/epub+zip",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "md" => "text/markdown",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "xml" => "text/xml",
        "yaml" | "yml" => "text/yaml",
        "json" => "application/json",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "mp4" | "m4v" => "video/mp4",
        "mpeg" | "mpg" => "video/mpeg",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "opus" | "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "",
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn dropped_size(dropped: &dyn egui::DroppedFile) -> Option<u64> {
    std::fs::metadata(dropped.path())
        .ok()
        .map(|metadata| metadata.len())
}

#[cfg(target_arch = "wasm32")]
fn dropped_size(dropped: &dyn egui::DroppedFile) -> Option<u64> {
    dropped.web_file().map(|file| file.size() as u64)
}

/// Why an offered file was refused (RC-FILE-UPLOAD-2.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectionReason {
    /// Not among the accepted types.
    Type,
    /// Larger than the size limit.
    Size,
    /// Smaller than the minimum size.
    MinSize,
    /// Over the file limit.
    Count,
    /// The owner's check refused it, with a message.
    Invalid,
    /// The owner's check could not decide.
    Unchecked,
}

/// An offered file the upload refused, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRejection {
    /// The refused file.
    pub file: OfferedFile,
    /// Why.
    pub reason: RejectionReason,
    /// The owner's message, for a file its check refused.
    pub message: Option<String>,
}

/// The owner's answer about one offered file (`validateFile`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileVerdict {
    /// The file passes.
    Accept,
    /// The file is refused with this message.
    Refuse(String),
    /// The check could not decide: the file is refused as unchecked.
    Unchecked,
}

/// The owner's check of one offered file, given the files of the same offer accepted before it.
pub type FileValidator<'a> = Box<dyn Fn(&OfferedFile, &[OfferedFile]) -> FileVerdict + 'a>;

/// What several offered files at once do in single-file mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MultipleFileBehavior {
    /// Only the first offered file is considered: the default.
    #[default]
    First,
    /// The whole offer is refused as over the file limit.
    Reject,
}

/// An upload's checks (`FileRules`).
#[derive(Default)]
pub(crate) struct FileRules<'a> {
    pub accepted: Vec<String>,
    pub max_size: Option<u64>,
    pub min_size: Option<u64>,
    pub max_files: Option<usize>,
    pub validate: Option<FileValidator<'a>>,
    pub multiple: bool,
    pub behavior: MultipleFileBehavior,
}

/// Other names systems and lists of accepted types use for the types [`mime_of`] gives.
const TYPE_ALIASES: [(&str, &str); 13] = [
    ("application/x-zip-compressed", "application/zip"),
    ("application/x-gzip", "application/gzip"),
    ("application/x-rar-compressed", "application/vnd.rar"),
    ("application/xml", "text/xml"),
    ("application/yaml", "text/yaml"),
    ("application/x-yaml", "text/yaml"),
    ("text/rtf", "application/rtf"),
    ("image/vnd.microsoft.icon", "image/x-icon"),
    ("audio/x-m4a", "audio/mp4"),
    ("audio/mp3", "audio/mpeg"),
    ("audio/x-wav", "audio/wav"),
    ("audio/x-flac", "audio/flac"),
    ("audio/opus", "audio/ogg"),
];

/// The one name of a lowercase MIME type that has several.
fn canonical_type(mime: &str) -> &str {
    TYPE_ALIASES
        .iter()
        .find(|(alias, _)| *alias == mime)
        .map_or(mime, |(_, name)| name)
}

/// The accept entry that takes any file.
const ANY_TYPE: &str = "*/*";

fn matches_type(name: &str, mime: &str, entry: &str) -> bool {
    let entry = entry.trim().to_lowercase();
    if entry.is_empty() {
        false
    } else if entry == ANY_TYPE {
        true
    } else if entry.starts_with('.') {
        name.to_lowercase().ends_with(&entry)
    } else if let Some(family) = entry.strip_suffix('*') {
        entry.ends_with("/*") && mime.to_lowercase().starts_with(family)
    } else {
        canonical_type(&mime.to_lowercase()) == canonical_type(&entry)
    }
}

/// Whether a file's extension or MIME type is among `accepted`; any file when it is empty
/// (RC-FILE-UPLOAD-2.1).
pub fn is_file_type_accepted(name: &str, mime: &str, accepted: &[String]) -> bool {
    accepted.is_empty() || accepted.iter().any(|entry| matches_type(name, mime, entry))
}

impl FileRules<'_> {
    fn check(&self, file: &OfferedFile) -> Option<RejectionReason> {
        if !is_file_type_accepted(&file.name, &file.mime, &self.accepted) {
            Some(RejectionReason::Type)
        } else if file.size_unknown {
            None
        } else if self.max_size.is_some_and(|max| max > 0 && file.size > max) {
            Some(RejectionReason::Size)
        } else if self.min_size.is_some_and(|min| file.size < min) {
            Some(RejectionReason::MinSize)
        } else {
            None
        }
    }

    /// Splits an offer into the accepted files and the refusals, in order, `places` being how
    /// many more files the upload holds (RC-FILE-UPLOAD-2.1 to 2.7): type, size, the owner's
    /// check, then count.
    pub fn partition(
        &self,
        offer: Vec<OfferedFile>,
        places: Option<usize>,
    ) -> (Vec<OfferedFile>, Vec<FileRejection>) {
        let mut accepted = Vec::new();
        let mut rejections = Vec::new();
        let refuse = |file, reason| FileRejection {
            file,
            reason,
            message: None,
        };
        if !self.multiple && offer.len() > 1 && self.behavior == MultipleFileBehavior::Reject {
            let refused = offer
                .into_iter()
                .map(|file| refuse(file, RejectionReason::Count))
                .collect();
            return (accepted, refused);
        }
        let considered = if self.multiple {
            offer
        } else {
            offer.into_iter().take(1).collect()
        };
        for file in considered {
            if let Some(reason) = self.check(&file) {
                rejections.push(refuse(file, reason));
                continue;
            }
            let full = places.is_some_and(|places| accepted.len() >= places);
            if !full && let Some(validate) = &self.validate {
                match validate(&file, &accepted) {
                    FileVerdict::Accept => {}
                    FileVerdict::Refuse(message) => {
                        rejections.push(FileRejection {
                            file,
                            reason: RejectionReason::Invalid,
                            message: Some(message),
                        });
                        continue;
                    }
                    FileVerdict::Unchecked => {
                        rejections.push(refuse(file, RejectionReason::Unchecked));
                        continue;
                    }
                }
            }
            if full {
                rejections.push(refuse(file, RejectionReason::Count));
            } else {
                accepted.push(file);
            }
        }
        (accepted, rejections)
    }

    /// Whether a drag of files of these MIME types would pass what a drag can tell: their count
    /// and the MIME rules; extensions and sizes wait for the drop (RC-FILE-UPLOAD-2.8).
    pub fn drag_acceptable(&self, mimes: &[String], places: Option<usize>) -> bool {
        if mimes.is_empty() {
            return false;
        }
        if !self.multiple && mimes.len() > 1 && self.behavior == MultipleFileBehavior::Reject {
            return false;
        }
        let considered = if self.multiple {
            mimes
        } else {
            slice_part(mimes, ..1)
        };
        if places.is_some_and(|places| considered.len() > places) {
            return false;
        }
        let has_extensions = self
            .accepted
            .iter()
            .any(|entry| entry.trim().starts_with('.'));
        let mime_rules: Vec<String> = self
            .accepted
            .iter()
            .filter(|entry| !entry.trim().starts_with('.'))
            .cloned()
            .collect();
        considered.iter().all(|mime| {
            self.accepted.is_empty()
                || mime.is_empty()
                || has_extensions
                || is_file_type_accepted("", mime, &mime_rules)
        })
    }

    /// The default description: the accepted kinds, the size limit and the count limit on one
    /// meta line (RC-FILE-UPLOAD-1.2).
    pub fn description(&self) -> String {
        let size = self
            .max_size
            .filter(|max| *max > 0)
            .map(|max| strings::file_size_limit(&format_bytes(max)))
            .unwrap_or_default();
        let count = self
            .max_files
            .map(strings::file_count_limit)
            .unwrap_or_default();
        format_meta_line([name_file_kinds(&self.accepted), size, count])
    }
}

/// MIME types whose subtype does not read as the short name readers know.
const KNOWN_TYPES: [(&str, &str); 12] = [
    ("application/msword", "DOC"),
    ("application/vnd.ms-excel", "XLS"),
    ("application/vnd.ms-powerpoint", "PPT"),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "DOCX",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "XLSX",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "PPTX",
    ),
    ("application/vnd.oasis.opendocument.text", "ODT"),
    ("application/vnd.oasis.opendocument.spreadsheet", "ODS"),
    ("application/x-zip-compressed", "ZIP"),
    ("image/svg+xml", "SVG"),
    ("text/plain", "TXT"),
    ("text/markdown", "MD"),
];

/// One accepted type as a reader's kind: `.pdf` and `application/pdf` read `PDF`.
fn name_file_kind(entry: &str) -> String {
    let kind = entry.trim().to_lowercase();
    if let Some(extension) = kind.strip_prefix('.') {
        return extension.to_uppercase();
    }
    let (family, subtype) = kind.split_once('/').unwrap_or((&kind, ""));
    if subtype == "*" {
        return strings::file_kind_family(family);
    }
    if let Some((_, known)) = KNOWN_TYPES.iter().find(|(mime, _)| *mime == kind) {
        return (*known).to_owned();
    }
    // A subtype short and plain enough to read as a name: `csv`, `pdf`, `x-tar`.
    let plain = subtype.strip_prefix("x-").unwrap_or(subtype);
    if (2..=5).contains(&plain.len()) && plain.chars().all(|c| c.is_ascii_alphanumeric()) {
        plain.to_uppercase()
    } else {
        entry.trim().to_owned()
    }
}

/// The accepted types as distinct kinds, in order, joined as `A, B, or C`; none when any file is
/// accepted.
pub(crate) fn name_file_kinds(types: &[String]) -> String {
    if types.iter().any(|entry| entry.trim() == ANY_TYPE) {
        return String::new();
    }
    let mut kinds: Vec<String> = Vec::new();
    for entry in types.iter().filter(|entry| !entry.trim().is_empty()) {
        let kind = name_file_kind(entry);
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    item_list(&kinds, "or")
}

/// Items as a sentence list: `A`, `A and B`, `A, B, and C` (or `or`).
pub(crate) fn item_list(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} {word} {second}"),
        [rest @ .., last] => format!("{}, {word} {last}", rest.join(", ")),
    }
}

/// The most refused files the message names; more are counted by reason.
const NAMED_REFUSALS: usize = 3;

/// The refusal message: each reason's files by name when three or fewer were refused, else their
/// count (always the count for files over the file limit), then each file the owner's check
/// refused with its message (RC-FILE-UPLOAD-2.3).
pub(crate) fn rejection_message(rejections: &[FileRejection]) -> String {
    let by_name = rejections.len() <= NAMED_REFUSALS;
    let reasons = [
        (RejectionReason::Type, "type"),
        (RejectionReason::Size, "size"),
        (RejectionReason::MinSize, "small"),
        (RejectionReason::Count, "count"),
        (RejectionReason::Unchecked, "unchecked"),
    ];
    let mut parts: Vec<String> = Vec::new();
    for (reason, key) in reasons {
        let names: Vec<String> = rejections
            .iter()
            .filter(|rejection| rejection.reason == reason)
            .map(|rejection| rejection.file.name.clone())
            .collect();
        if names.is_empty() {
            continue;
        }
        parts.push(if by_name && reason != RejectionReason::Count {
            strings::rejected_files_named(key, &item_list(&names, "and"), names.len())
        } else {
            strings::rejected_files(key, names.len())
        });
    }
    parts.extend(
        rejections
            .iter()
            .filter(|rejection| rejection.reason == RejectionReason::Invalid)
            .map(|rejection| {
                strings::rejected_file_reason(
                    &rejection.file.name,
                    rejection.message.as_deref().unwrap_or_default(),
                )
            }),
    );
    parts.join(" ")
}

/// A byte count in the largest binary unit that keeps it at 1 or more: `512 B`, `1.5 KB`,
/// `20.0 MB`. Bytes are whole; larger units show one decimal, and a size that would round to
/// 1024 of a unit shows in the next (ui-components' `formatBytes`).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let size = bytes as f64;
    let scale = |exponent: usize| 1024_f64.powi(i32::try_from(exponent).unwrap_or(0));
    let mut exponent = 0;
    while exponent < UNITS.len() - 1 && size >= scale(exponent + 1) {
        exponent += 1;
    }
    let rounded = |exponent: usize| {
        let value = size / scale(exponent);
        if exponent == 0 {
            value.round()
        } else {
            (value * 10.0).round() / 10.0
        }
    };
    if exponent < UNITS.len() - 1 && rounded(exponent) >= 1024.0 {
        exponent += 1;
    }
    if exponent == 0 {
        // Fewer than 1024 bytes, so the number is exact.
        format!("{} B", crate::strings::grouped(rounded(0)))
    } else {
        let number = format!("{:.1}", rounded(exponent));
        let (whole, fraction) = number.split_once('.').unwrap_or((&number, "0"));
        format!(
            "{}.{fraction} {}",
            crate::strings::grouped(whole),
            UNITS.get(exponent).copied().unwrap_or_default()
        )
    }
}

/// The glyph that stands for a file of a MIME type: the image badge, the film or the speaker for
/// those families, else the plain document (RC-FILE-UPLOAD-3.7).
pub fn file_glyph(mime: &str) -> Glyph {
    let mime = mime.to_lowercase();
    if mime.starts_with("image/") {
        Glyph::FileBadgeImage
    } else if mime.starts_with("video/") {
        Glyph::Film
    } else if mime.starts_with("audio/") {
        Glyph::SpeakerWave
    } else {
        Glyph::Document
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(accepted: &[&str]) -> FileRules<'static> {
        FileRules {
            accepted: accepted.iter().map(|entry| (*entry).to_owned()).collect(),
            multiple: true,
            ..FileRules::default()
        }
    }

    /// RC-FILE-UPLOAD-2.1: a dropped file has only its name, so every type the description names
    /// has to come back from some extension.
    #[test]
    fn dropped_files_match_every_type_with_a_known_name() {
        for (mime, kind) in KNOWN_TYPES {
            let name = format!("report.{}", kind.to_lowercase());
            assert!(
                is_file_type_accepted(&name, mime_of(&name), &[mime.to_owned()]),
                "{name} is not {mime}"
            );
        }
        for (names, family) in [
            ("bmp heic heif avif tif tiff ico", "image/*"),
            ("m4a aac flac opus oga", "audio/*"),
            ("avi mkv m4v mpeg ogv", "video/*"),
            ("html htm xml log yaml yml css", "text/*"),
        ] {
            for extension in names.split(' ') {
                let name = format!("a.{extension}");
                assert!(
                    is_file_type_accepted(&name, mime_of(&name), &[family.to_owned()]),
                    "{name} is not {family}"
                );
            }
        }
    }

    // RC-FILE-UPLOAD-1.2, RC-FILE-UPLOAD-2.1: `*/*` takes any file, and names no kind.
    #[test]
    fn any_type_takes_every_file() {
        let rules = rules(&["image/*", " */* "]);
        for (name, mime) in [
            ("b.csv", "text/csv"),
            ("c.pdf", "application/pdf"),
            ("d", ""),
        ] {
            assert!(is_file_type_accepted(name, mime, &rules.accepted), "{name}");
        }
        assert_eq!(rules.description(), "");
    }

    #[test]
    fn matches_extensions_types_and_families() {
        let accepted = ["image/*".to_owned(), ".PDF".to_owned()];
        assert!(is_file_type_accepted("a.png", "image/png", &accepted));
        assert!(is_file_type_accepted("Report.pdf", "", &accepted));
        assert!(!is_file_type_accepted("notes.txt", "text/plain", &accepted));
        assert!(is_file_type_accepted("notes.txt", "text/plain", &[]));
    }

    #[test]
    fn checks_type_size_then_count() {
        let mut rules = rules(&[".pdf"]);
        rules.max_size = Some(1000);
        let offer = vec![
            OfferedFile::new("a.pdf", "application/pdf", 10),
            OfferedFile::new("b.txt", "text/plain", 10),
            OfferedFile::new("c.pdf", "application/pdf", 5000),
            OfferedFile::new("d.pdf", "application/pdf", 10),
        ];
        let (accepted, refused) = rules.partition(offer, Some(1));
        assert_eq!(accepted.len(), 1);
        let reasons: Vec<_> = refused.iter().map(|refusal| refusal.reason).collect();
        assert_eq!(
            reasons,
            [
                RejectionReason::Type,
                RejectionReason::Size,
                RejectionReason::Count
            ]
        );
    }

    // RC-FILE-UPLOAD-2.5: a file smaller than `min_size` is refused as too small; one of exactly
    // that size passes.
    #[test]
    fn refuses_files_under_the_least_size() {
        let mut rules = rules(&[]);
        rules.min_size = Some(10);
        let offer = vec![
            OfferedFile::new("tiny.txt", "text/plain", 9),
            OfferedFile::new("even.txt", "text/plain", 10),
        ];
        let (accepted, refused) = rules.partition(offer, None);
        assert_eq!(accepted.len(), 1);
        let refusals: Vec<_> = refused
            .iter()
            .map(|refusal| (refusal.file.name.as_str(), refusal.reason))
            .collect();
        assert_eq!(refusals, [("tiny.txt", RejectionReason::MinSize)]);
    }

    #[test]
    fn single_file_mode_takes_the_first_or_rejects_all() {
        let mut rules = rules(&[]);
        rules.multiple = false;
        let offer = || vec![OfferedFile::new("a", "", 1), OfferedFile::new("b", "", 1)];
        assert_eq!(rules.partition(offer(), None).0.len(), 1);
        rules.behavior = MultipleFileBehavior::Reject;
        let (accepted, refused) = rules.partition(offer(), None);
        assert_eq!(accepted, Vec::<OfferedFile>::new());
        assert_eq!(refused.len(), 2);
    }

    #[test]
    fn names_kinds_and_limits() {
        let mut rules = rules(&[".pdf", "application/pdf", "image/*", "text/csv"]);
        rules.max_size = Some(10 * 1024 * 1024);
        rules.max_files = Some(5);
        assert_eq!(
            rules.description(),
            "PDF, images, or CSV · Up to 10.0 MB · Up to 5 files"
        );
    }

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024 - 1), "1.0 MB");
        assert_eq!(format_bytes(0), "0 B");
    }

    #[test]
    fn writes_refusals_by_name_or_count() {
        let refused = |name: &str, reason| FileRejection {
            file: OfferedFile::new(name, "", 1),
            reason,
            message: None,
        };
        let few = [
            refused("notes.txt", RejectionReason::Type),
            refused("large.png", RejectionReason::Size),
            refused("huge.png", RejectionReason::Size),
        ];
        assert_eq!(
            rejection_message(&few),
            "notes.txt is not an accepted type. large.png and huge.png are too large."
        );
        let many: Vec<_> = (0..4)
            .map(|index| refused(&format!("{index}.txt"), RejectionReason::Type))
            .collect();
        assert_eq!(
            rejection_message(&many),
            "4 files are not an accepted type."
        );
    }
}
