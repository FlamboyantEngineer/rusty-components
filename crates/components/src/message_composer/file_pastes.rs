//! Files handed to the focused composer as a paste (RC-MESSAGE-COMPOSER-3.13), each batch with the
//! draft it was pasted in: a web page's own paste event comes between two passes, and the next one
//! may show another conversation.

use std::sync::{Arc, Mutex};

use egui::{Context, Id};

use crate::ChatFile;
use crate::common::memory;

/// Files pasted in the draft of a conversation the composer no longer shows
/// (RC-MESSAGE-COMPOSER-3.13).
#[derive(Clone, Debug)]
pub struct PastedElsewhere {
    /// The conversation whose draft they were pasted in; none for one without a name.
    pub conversation: Option<String>,
    /// The files, in the paste's order.
    pub files: Vec<ChatFile>,
}

/// The composer that takes the next paste, while its text box has the focus.
#[derive(Clone)]
struct Target {
    control: Id,
    conversation: Option<String>,
    /// It asks for a web page's files as the browser gave them.
    #[cfg_attr(
        not(target_arch = "wasm32"),
        expect(dead_code, reason = "only a web page's paste reads it")
    )]
    originals: bool,
}

/// One paste on its way to a composer.
struct Batch {
    target: Target,
    files: Vec<ChatFile>,
    /// The pass it came after.
    pass: u64,
}

type Queue = Arc<Mutex<Vec<Batch>>>;

/// A paste its composer did not draw to take within this many passes went nowhere.
const FRESH_PASSES: u64 = 60;

/// A composer that is still drawn takes its paste within this many passes; after them the paste
/// goes to the composer drawn in its place.
const OWN_PASSES: u64 = 2;

fn target_id() -> Id {
    Id::unique("rusty-components-file-paste-target")
}

fn queue_id() -> Id {
    Id::unique("rusty-components-file-pastes")
}

/// The composer in focus, if it takes files.
fn target(ctx: &Context) -> Option<Target> {
    let target: Target = memory::load(ctx, target_id())?;
    (ctx.memory(egui::Memory::focused) == Some(target.control)).then_some(target)
}

/// Whether the composer in focus asks for a web page's files as the browser gave them.
#[cfg(target_arch = "wasm32")]
pub(super) fn wants_originals(ctx: &Context) -> bool {
    target(ctx).is_some_and(|target| target.originals)
}

/// Makes the composer of text box `control` the one that takes pasted files, for the draft of
/// `conversation`, or no longer.
pub(super) fn aim(ctx: &Context, control: Id, takes: Option<(Option<String>, bool)>) {
    if let Some((conversation, originals)) = takes {
        let target = Target {
            control,
            conversation,
            originals,
        };
        memory::store(ctx, target_id(), target);
    } else if memory::load::<Target>(ctx, target_id()).is_some_and(|t| t.control == control) {
        ctx.data_mut(|data| data.remove::<Target>(target_id()));
    }
}

/// Hands `files` to the message composer in focus, as if the reader had pasted them there, and
/// tells whether one took them (RC-MESSAGE-COMPOSER-3.13): a composer with
/// [`MessageComposer::accepts_files`](crate::MessageComposer::accepts_files) that can be used and
/// neither edits a message nor waits for the host. It reports them in its next pass in
/// `pasted_files`; if it shows another conversation by then, in `pasted_elsewhere` with the one
/// they were pasted in. For a host with a Paste command, or that reads the clipboard itself.
pub fn paste_files(ctx: &Context, files: Vec<ChatFile>) -> bool {
    let Some(target) = target(ctx).filter(|_| !files.is_empty()) else {
        return false;
    };
    let queue: Queue = memory::load(ctx, queue_id()).unwrap_or_default();
    if let Ok(mut batches) = queue.lock() {
        batches.push(Batch {
            target,
            files,
            pass: ctx.cumulative_pass_nr(),
        });
    }
    memory::store(ctx, queue_id(), queue);
    ctx.request_repaint();
    true
}

/// The files pasted in the composer of text box `control`: those of `shown`, the conversation it
/// shows, and those of one other.
pub(super) fn take(
    ctx: &Context,
    control: Id,
    shown: Option<&str>,
) -> (Vec<ChatFile>, Option<PastedElsewhere>) {
    let mut here = Vec::new();
    let mut elsewhere: Option<PastedElsewhere> = None;
    let Some(queue) = memory::load::<Queue>(ctx, queue_id()) else {
        return (here, elsewhere);
    };
    let Ok(mut batches) = queue.lock() else {
        return (here, elsewhere);
    };
    let pass = ctx.cumulative_pass_nr();
    let mut waiting = Vec::new();
    for batch in batches.drain(..) {
        let conversation = &batch.target.conversation;
        let age = pass.saturating_sub(batch.pass);
        if batch.target.control != control && (age <= OWN_PASSES || conversation.is_none()) {
            // One without a name has no draft that another composer could tell its host.
            if age <= FRESH_PASSES {
                waiting.push(batch);
                ctx.request_repaint();
            }
        } else if conversation.as_deref() == shown {
            here.extend(batch.files);
        } else if let Some(other) = &mut elsewhere {
            if other.conversation == *conversation {
                other.files.extend(batch.files);
            } else {
                // One other conversation a pass.
                waiting.push(batch);
                ctx.request_repaint();
            }
        } else {
            elsewhere = Some(PastedElsewhere {
                conversation: batch.target.conversation,
                files: batch.files,
            });
        }
    }
    *batches = waiting;
    (here, elsewhere)
}

/// A pasted file's name: its own, else `pasted` with the extension its media type tells, since a
/// browser may give a file of the clipboard none.
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn file_name(name: &str, media_type: &str) -> String {
    if !name.is_empty() {
        return name.to_owned();
    }
    let kind = media_type.split_once('/').map_or("", |(_, kind)| kind);
    let kind = kind.split([';', ' ']).next().unwrap_or_default();
    let extension = match kind {
        "jpeg" => "jpg",
        "svg+xml" => "svg",
        "x-icon" | "vnd.microsoft.icon" => "ico",
        "plain" => "txt",
        "markdown" => "md",
        "tiff" => "tif",
        // Many a type's name is its extension: png, pdf, csv, json, webp.
        kind if (1..=4).contains(&kind.len())
            && kind.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            kind
        }
        _ => return "pasted".to_owned(),
    };
    format!("pasted.{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MESSAGE-COMPOSER-3.13: a file without a name takes one its media type tells.
    #[test]
    fn a_nameless_file_is_named_by_its_type() {
        for (name, media_type, expected) in [
            ("notes.pdf", "application/pdf", "notes.pdf"),
            ("", "application/pdf", "pasted.pdf"),
            ("", "image/png", "pasted.png"),
            ("", "image/jpeg", "pasted.jpg"),
            ("", "image/svg+xml", "pasted.svg"),
            ("", "text/plain;charset=utf-8", "pasted.txt"),
            ("", "application/octet-stream", "pasted"),
            ("", "", "pasted"),
        ] {
            assert_eq!(file_name(name, media_type), expected);
        }
    }
}
