//! Images in a comment's stored text: how an image is written into the text and read back out of
//! it, with its size word (`specs/COMMENT-COMPOSER.md`, RC-COMMENT-COMPOSER-3, after
//! ui-components' `comment-images.ts`).
//!
//! An image is written `![alt|size](source)`: Markdown's image syntax with the size word after a
//! bar in the alt text. The source is the host's name for the stored image, never an address the
//! writer chose; the host resolves it to something egui can load. Offsets are byte offsets; every
//! character the format looks at is ASCII.

/// How wide an image alone on its line, or in a row of images, shows. An image inside a sentence
/// shows at the text's height whatever its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommentImageSize {
    /// A thumbnail: 96 px wide at most.
    Small,
    /// Half the comment's width.
    Medium,
    /// The comment's full width.
    Full,
}

impl CommentImageSize {
    /// The sizes, in the order a menu offers them.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Full];

    /// The word the text writes after the bar.
    pub fn word(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Full => "full",
        }
    }

    /// The size a word names, if it is one of the size words.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.word() == word)
    }
}

/// An image as a comment's text names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentImageData {
    /// The host's name for the stored image, such as `asset:7f3a`: a nonblank run of up to 2048
    /// UTF-16 units without spaces or line breaks.
    pub source: String,
    /// The text alternative, read by assistive technology. May be empty.
    pub alt: String,
    /// The image's width when it stands alone or in a row; left out, it takes the row's share.
    pub size: Option<CommentImageSize>,
}

impl CommentImageData {
    /// The image `source`, described by `alt`, at no particular size.
    pub fn new(source: impl Into<String>, alt: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            alt: alt.into(),
            size: None,
        }
    }

    /// The image's width when it stands alone or in a row.
    #[must_use]
    pub fn size(mut self, size: CommentImageSize) -> Self {
        self.size = Some(size);
        self
    }
}

/// A run of a comment's text: plain text, or an image with the raw text it was written as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommentImageSegment {
    /// Plain text.
    Text(String),
    /// An image.
    Image {
        /// The raw token, as it stands in the text.
        text: String,
        /// What it names.
        image: CommentImageData,
    },
}

impl CommentImageSegment {
    /// The raw text of the run; the runs of a text join back into it.
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Image { text, .. } => text,
        }
    }
}

/// Why an image cannot be written into the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidImageSource;

impl std::fmt::Display for InvalidImageSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "an image source must be a nonblank run of up to 2048 UTF-16 units without spaces",
        )
    }
}

impl std::error::Error for InvalidImageSource {}

const MAX_ALT_LENGTH: usize = 1000;
const MAX_SOURCE_LENGTH: usize = 2048;
const PENDING_PREFIX: &str = "pending-upload:";

/// Whether a source names an upload still on its way, which only this composer knows.
pub fn is_pending_image_source(source: &str) -> bool {
    source.starts_with(PENDING_PREFIX)
}

/// The source standing for upload `id` until the host stores it.
pub fn pending_image_source(id: &str) -> String {
    format!("{PENDING_PREFIX}{id}")
}

/// The upload id a pending source names.
pub fn pending_image_id(source: &str) -> Option<&str> {
    source.strip_prefix(PENDING_PREFIX)
}

fn is_break(c: char) -> bool {
    c.is_control() || c.is_whitespace()
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

fn is_source(source: &str) -> bool {
    !source.is_empty() && utf16_len(source) <= MAX_SOURCE_LENGTH && !source.chars().any(is_break)
}

/// Writes an image as `![alt|size](source)`. Backslashes quote `\`, `[`, `]` and `|` in the alt
/// text and `\`, `(` and `)` in the source; line breaks in the alt text become spaces
/// (RC-COMMENT-COMPOSER-3.1).
///
/// # Errors
///
/// [`InvalidImageSource`] for a source the reader cannot read back.
pub fn serialize_comment_image(image: &CommentImageData) -> Result<String, InvalidImageSource> {
    if !is_source(&image.source) {
        return Err(InvalidImageSource);
    }
    let mut out = String::from("![");
    let mut units = 0;
    let mut after_break = false;
    for c in image.alt.chars() {
        if c == '\r' || c == '\n' {
            if !after_break {
                out.push(' ');
                units += 1;
            }
            after_break = true;
            continue;
        }
        after_break = false;
        units += c.len_utf16();
        if units > MAX_ALT_LENGTH {
            break;
        }
        if matches!(c, '\\' | '[' | ']' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    if let Some(size) = image.size {
        out.push('|');
        out.push_str(size.word());
    }
    out.push_str("](");
    for c in image.source.chars() {
        if matches!(c, '\\' | '(' | ')') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push(')');
    Ok(out)
}

/// The alt text from `start` to its closing `]`, with its size word, and the byte after `]`.
fn read_alt(text: &str, start: usize) -> Option<(String, Option<CommentImageSize>, usize)> {
    let mut value = String::new();
    // Where the last unquoted bar sits in `value`.
    let mut bar = None;
    let mut chars = text
        .get(start..)
        .unwrap_or_default()
        .char_indices()
        .peekable();
    let mut units = 0;
    while let Some((offset, c)) = chars.next() {
        units += 1;
        if units > 2 * MAX_ALT_LENGTH + 32 {
            return None;
        }
        match c {
            ']' => {
                let end = start + offset + 1;
                if let Some(bar) = bar {
                    let word: &str = value.get(bar + 1..).unwrap_or_default();
                    if let Some(size) = CommentImageSize::from_word(word.trim()) {
                        return Some((
                            value.get(..bar).unwrap_or_default().trim().to_owned(),
                            Some(size),
                            end,
                        ));
                    }
                }
                return Some((value, None, end));
            }
            '[' | '\n' | '\r' => return None,
            '\\' if chars
                .peek()
                .is_some_and(|(_, next)| matches!(next, '\\' | '[' | ']' | '|')) =>
            {
                let (_, next) = chars.next()?;
                value.push(next);
            }
            '|' => {
                bar = Some(value.len());
                value.push(c);
            }
            _ => value.push(c),
        }
    }
    None
}

/// The source from `start` to its closing `)`, and the byte after `)`.
fn read_source(text: &str, start: usize) -> Option<(String, usize)> {
    let mut value = String::new();
    let mut chars = text
        .get(start..)
        .unwrap_or_default()
        .char_indices()
        .peekable();
    let mut units = 0;
    while let Some((offset, c)) = chars.next() {
        units += 1;
        if units > 2 * MAX_SOURCE_LENGTH + 1 {
            return None;
        }
        match c {
            ')' => return is_source(&value).then_some((value, start + offset + 1)),
            '(' => return None,
            c if is_break(c) => return None,
            '\\' if chars
                .peek()
                .is_some_and(|(_, next)| matches!(next, '\\' | '(' | ')')) =>
            {
                let (_, next) = chars.next()?;
                value.push(next);
            }
            _ => value.push(c),
        }
    }
    None
}

/// The image written at byte `at`, with the byte its token ends at, or `None` when the text there
/// is not a whole image token.
pub fn read_comment_image(text: &str, at: usize) -> Option<(CommentImageData, usize)> {
    if !text.get(at..)?.starts_with("![") {
        return None;
    }
    let (alt, size, alt_end) = read_alt(text, at + 2)?;
    if text.as_bytes().get(alt_end) != Some(&b'(') {
        return None;
    }
    let (source, end) = read_source(text, alt_end + 1)?;
    Some((CommentImageData { source, alt, size }, end))
}

/// Past the code span opening at `at`, or past its backticks when no run closes it on the line.
fn skip_code_span(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut run_end = at + 1;
    while bytes.get(run_end) == Some(&b'`') {
        run_end += 1;
    }
    let run = run_end - at;
    let line_end = text
        .get(run_end..)
        .unwrap_or_default()
        .find('\n')
        .map_or(text.len(), |i| run_end + i);
    let mut i = run_end;
    while i < line_end {
        if bytes.get(i) == Some(&b'`') {
            let start = i;
            while i < line_end && bytes.get(i) == Some(&b'`') {
                i += 1;
            }
            if i - start == run {
                return i;
            }
        } else {
            i += 1;
        }
    }
    run_end
}

/// Splits text into plain runs and images. An image inside a code span (between equal runs of
/// backticks on one line) or after a backslash stays text; the runs always join back into the
/// text (RC-COMMENT-COMPOSER-3.1).
pub fn parse_comment_images(text: &str) -> Vec<CommentImageSegment> {
    if !text.contains("![") {
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![CommentImageSegment::Text(text.to_owned())]
        };
    }
    let mut segments = Vec::new();
    let bytes = text.as_bytes();
    let mut plain = 0;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => {
                // Step over the quoted character whole.
                at += 1 + text
                    .get(at + 1..)
                    .unwrap_or_default()
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
            }
            b'`' => at = skip_code_span(text, at),
            b'!' => {
                if let Some((image, end)) = read_comment_image(text, at) {
                    if at > plain {
                        segments.push(CommentImageSegment::Text(
                            text.get(plain..at).unwrap_or_default().to_owned(),
                        ));
                    }
                    segments.push(CommentImageSegment::Image {
                        text: text.get(at..end).unwrap_or_default().to_owned(),
                        image,
                    });
                    at = end;
                    plain = end;
                } else {
                    at += 1;
                }
            }
            _ => at += 1,
        }
    }
    if plain < text.len() {
        segments.push(CommentImageSegment::Text(
            text.get(plain..).unwrap_or_default().to_owned(),
        ));
    }
    segments
}

/// Whether a line holds only images and spaces, so its images stand as a block or a row.
pub fn is_image_line(segments: &[CommentImageSegment]) -> bool {
    segments
        .iter()
        .any(|segment| matches!(segment, CommentImageSegment::Image { .. }))
        && segments.iter().all(|segment| match segment {
            CommentImageSegment::Image { .. } => true,
            CommentImageSegment::Text(text) => text.trim().is_empty(),
        })
}

/// Whether a draft holds an image whose upload is still on its way, which holds its submit back.
pub fn holds_pending_image(text: &str) -> bool {
    text.contains(PENDING_PREFIX)
        && parse_comment_images(text).iter().any(|segment| {
            matches!(segment, CommentImageSegment::Image { image, .. }
                if is_pending_image_source(&image.source))
        })
}

/// The draft with each pending image whose upload `stored` knows written with the host's source,
/// keeping the alt text and size the reader gave it (the host's alt text when the reader gave
/// none) (RC-COMMENT-COMPOSER-3.3).
pub fn settle_pending_images(
    text: &str,
    mut stored: impl FnMut(&str) -> Option<CommentImageData>,
) -> String {
    if !text.contains(PENDING_PREFIX) {
        return text.to_owned();
    }
    parse_comment_images(text)
        .into_iter()
        .map(|segment| match segment {
            CommentImageSegment::Image { text, image } => {
                let Some(found) = pending_image_id(&image.source).and_then(&mut stored) else {
                    return text;
                };
                let alt = if image.alt.is_empty() {
                    found.alt
                } else {
                    image.alt
                };
                serialize_comment_image(&CommentImageData {
                    source: found.source,
                    alt,
                    size: image.size,
                })
                .unwrap_or(text)
            }
            CommentImageSegment::Text(text) => text,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMENT-COMPOSER-3.1: what is written reads back, size word and quoting included.
    #[test]
    fn reads_back_what_it_writes() {
        let images = [
            CommentImageData::new("asset:7f3a", "Pump curve").size(CommentImageSize::Medium),
            CommentImageData::new("files/a(1).png", r"a [b] | c\d"),
            CommentImageData::new("disk:diagram-12", "Diagram, page 4")
                .size(CommentImageSize::Full),
            CommentImageData::new("asset:x", ""),
        ];
        for image in images {
            let text = serialize_comment_image(&image).expect("a valid source");
            let (read, end) = read_comment_image(&text, 0).expect("reads back");
            assert_eq!(read, image);
            assert_eq!(end, text.len());
        }
        assert_eq!(
            serialize_comment_image(
                &CommentImageData::new("asset:1", "Two\nlines").size(CommentImageSize::Small)
            ),
            Ok("![Two lines|small](asset:1)".to_owned())
        );
        assert_eq!(
            serialize_comment_image(&CommentImageData::new("has space", "")),
            Err(InvalidImageSource)
        );
    }

    // RC-COMMENT-COMPOSER-3.1: a bar not followed by a size word stays in the alt text.
    #[test]
    fn a_bar_without_a_size_word_is_alt_text() {
        let (image, _) = read_comment_image("![a|b](s)", 0).expect("an image");
        assert_eq!(image.alt, "a|b");
        assert_eq!(image.size, None);
    }

    // RC-COMMENT-COMPOSER-3.1: images in code spans or after a backslash stay text.
    #[test]
    fn splits_text_and_images() {
        let text = "See ![A](s:1) and `![B](s:2)` or \\![C](s:3)\n![D|small](s:4) ![E](s:5)";
        let segments = parse_comment_images(text);
        let joined: String = segments.iter().map(CommentImageSegment::text).collect();
        assert_eq!(joined, text);
        let sources: Vec<&str> = segments
            .iter()
            .filter_map(|segment| match segment {
                CommentImageSegment::Image { image, .. } => Some(image.source.as_str()),
                CommentImageSegment::Text(_) => None,
            })
            .collect();
        assert_eq!(sources, ["s:1", "s:4", "s:5"]);
        let lines: Vec<bool> = text
            .split('\n')
            .map(|line| is_image_line(&parse_comment_images(line)))
            .collect();
        assert_eq!(lines, [false, true]);
    }

    // RC-COMMENT-COMPOSER-3.3: a stored upload takes the host's source, keeping alt and size.
    #[test]
    fn settles_stored_uploads() {
        let pending = serialize_comment_image(
            &CommentImageData::new(pending_image_source("u1"), "").size(CommentImageSize::Small),
        )
        .expect("valid");
        let waiting =
            serialize_comment_image(&CommentImageData::new(pending_image_source("u2"), "Wait"))
                .expect("valid");
        let draft = format!("Look:\n{pending} {waiting}");
        assert!(holds_pending_image(&draft));
        let settled = settle_pending_images(&draft, |id| {
            (id == "u1").then(|| CommentImageData::new("asset:9", "Shot"))
        });
        assert_eq!(settled, format!("Look:\n![Shot|small](asset:9) {waiting}"));
        assert!(holds_pending_image(&settled));
    }
}
