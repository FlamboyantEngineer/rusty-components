//! The files the composer holds for the next message, uploaded through the host's upload
//! function (`chat-uploads.ts`, RC-CHAT-CONTROLLER-3.1).

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;

use super::transport::{UploadAttempt, UploadReport};
use super::{ChatController, ChatFile, ChatUploadContext};
use crate::attachment::is_pasted;
use crate::{AttachmentData, AttachmentStatus, ChatPart};

/// A file the composer holds while its upload runs or after it failed, kept for Retry.
pub(super) struct Upload {
    file: ChatFile,
    pub(super) attempt: Arc<UploadAttempt>,
    /// The attempt settled: later reports of it change nothing.
    settled: bool,
}

/// The file as a sent or queued message carries it: without its upload status.
pub(super) fn to_uploaded(file: &AttachmentData) -> AttachmentData {
    AttachmentData {
        status: None,
        progress: None,
        error: None,
        ..file.clone()
    }
}

/// The address of the pasted picture `file` shows.
fn pasted_picture(file: &AttachmentData) -> Option<&str> {
    file.thumbnail_url.as_deref().filter(|url| is_pasted(url))
}

/// The addresses of the pasted pictures `files` show.
pub(super) fn pasted_pictures<'a>(
    files: impl IntoIterator<Item = &'a AttachmentData>,
) -> impl Iterator<Item = String> {
    files
        .into_iter()
        .filter_map(pasted_picture)
        .map(str::to_owned)
}

impl ChatController {
    /// Lets the loader free the released pictures that no file of the composer, the queue or the
    /// conversation shows any more (RC-CHAT-CONTROLLER-3.7).
    pub(super) fn forget_released_pictures(&mut self, ctx: &egui::Context) {
        for uri in std::mem::take(&mut self.released) {
            let sent = self.messages.iter().flat_map(|message| &message.parts);
            let sent = sent.filter_map(|part| {
                if let ChatPart::Files(part) = part {
                    Some(&part.attachments)
                } else {
                    None
                }
            });
            let queued = self.queue.iter().map(|message| &message.attachments);
            let mut files = sent.chain(queued).flatten().chain(&self.attachments);
            if !files.any(|file| pasted_picture(file) == Some(uri.as_str())) {
                ctx.forget_image(&uri);
            }
        }
    }

    fn patch_attachment(&mut self, id: &str, patch: impl FnOnce(&mut AttachmentData)) {
        if let Some(file) = self.attachments.iter_mut().find(|file| file.id == id) {
            patch(file);
        }
    }

    fn start_upload(&mut self, id: &str, file: ChatFile) {
        let Some(upload) = self.upload_fn.as_mut() else {
            return;
        };
        self.serial += 1;
        let attempt = UploadAttempt::new(
            id.to_owned(),
            self.serial,
            self.upload_sender.clone(),
            self.wake.clone(),
        );
        let context = ChatUploadContext::new(Arc::clone(&attempt));
        if let Some(previous) = self.uploads.insert(
            id.to_owned(),
            Upload {
                file: file.clone(),
                attempt,
                settled: false,
            },
        ) {
            previous.attempt.stop();
        }
        upload(file, context);
    }

    /// Adds the files to the composer, uploading, and uploads each one (`onAttach`). Without an
    /// upload function nothing is added.
    pub fn attach(&mut self, files: Vec<ChatFile>) {
        if self.upload_fn.is_none() {
            return;
        }
        let added: Vec<(String, ChatFile)> = files
            .into_iter()
            .map(|file| (self.new_id(), file))
            .collect();
        for (id, file) in &added {
            self.attachments.push(AttachmentData {
                status: Some(AttachmentStatus::Uploading),
                progress: Some(0.0),
                ..file.attachment(id.clone())
            });
        }
        for (id, file) in added {
            self.start_upload(&id, file);
        }
    }

    /// Removes the file from the composer, stopping its upload (`onRemoveAttachment`).
    pub fn remove_attachment(&mut self, id: &str) {
        if let Some(upload) = self.uploads.remove(id) {
            upload.attempt.stop();
        }
        let removed = self.attachments.extract_if(.., |file| file.id == id);
        let removed: Vec<AttachmentData> = removed.collect();
        self.released.extend(pasted_pictures(&removed));
    }

    /// Uploads a failed file again (`onRetryAttachment`).
    pub fn retry_attachment(&mut self, id: &str) {
        let failed = self
            .attachments
            .iter()
            .any(|file| file.id == id && file.status == Some(AttachmentStatus::Error));
        let Some(file) = self.uploads.get(id).map(|upload| upload.file.clone()) else {
            return;
        };
        if !failed {
            return;
        }
        self.patch_attachment(id, |file| {
            file.status = Some(AttachmentStatus::Uploading);
            file.progress = Some(0.0);
            file.error = None;
        });
        self.start_upload(id, file);
    }

    /// Applies what the uploads reported since the last poll; reports from a stopped or
    /// replaced attempt change nothing.
    pub(super) fn drain_uploads(&mut self) -> bool {
        let mut any = false;
        loop {
            let (id, serial, report) = match self.upload_reports.try_recv() {
                Ok(report) => report,
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return any,
            };
            let Some(upload) = self.uploads.get_mut(&id) else {
                continue;
            };
            if upload.attempt.serial != serial || upload.settled {
                continue;
            }
            any = true;
            match report {
                UploadReport::Progress(progress) => {
                    self.patch_attachment(&id, |file| file.progress = Some(progress));
                }
                UploadReport::Complete(result) => {
                    self.uploads.remove(&id);
                    let replaced = self.attachments.iter().filter(|file| file.id == id);
                    self.released.extend(pasted_pictures(replaced));
                    self.patch_attachment(&id, |file| {
                        result.merge_into(file);
                        file.status = Some(AttachmentStatus::Complete);
                        file.progress = None;
                        file.error = None;
                    });
                }
                UploadReport::Failed(reason) => {
                    upload.settled = true;
                    self.patch_attachment(&id, |file| {
                        file.status = Some(AttachmentStatus::Error);
                        file.progress = None;
                        file.error = reason;
                    });
                }
            }
        }
    }

    /// Whether the composer holds an uploaded file the next message can carry.
    pub(super) fn has_uploaded_files(&self) -> bool {
        self.attachments
            .iter()
            .any(|file| file.upload_status() == AttachmentStatus::Complete)
    }

    /// Takes the uploaded files out of the composer: those `ids` names for a queued edit, every
    /// one for a new message (RC-CHAT-CONTROLLER-3.2).
    pub(super) fn take_uploaded_files(
        &mut self,
        ids: Option<&HashSet<String>>,
    ) -> Vec<AttachmentData> {
        let takes = |file: &AttachmentData| {
            file.upload_status() == AttachmentStatus::Complete
                && ids.is_none_or(|ids| ids.contains(&file.id))
        };
        let moved: Vec<AttachmentData> = self
            .attachments
            .iter()
            .filter(|file| takes(file))
            .map(to_uploaded)
            .collect();
        if !moved.is_empty() {
            self.attachments.retain(|file| !takes(file));
        }
        moved
    }

    /// Stops every upload still running and forgets them, so no late result arrives.
    #[expect(
        clippy::iter_over_hash_type,
        reason = "every upload stops; the order they stop in is not observable"
    )]
    pub(super) fn abort_uploads(&mut self) {
        for (_, upload) in self.uploads.drain() {
            upload.attempt.stop();
        }
    }
}
