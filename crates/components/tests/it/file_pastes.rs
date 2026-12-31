//! Files handed to the composer in focus as a paste (RC-MESSAGE-COMPOSER-3.13): they stay with the
//! draft they were pasted in. The web's own paste event ends in the same call.

use super::support::{Drive as _, window_of};
use egui::accesskit::Role;
use egui_kittest::Harness;
use rusty_components::{
    Chat, ChatFile, ChatMessageData, ChatParticipant, ComposerMessage, MessageComposer, paste_files,
};

const MESSAGE: (Role, &str) = (Role::MultilineTextInput, "Message");

struct Host {
    draft: ComposerMessage,
    conversation: &'static str,
    accepts: bool,
    /// Files to paste before the next pass draws, and the conversation to show then.
    paste: Vec<ChatFile>,
    taken: Option<bool>,
    then: Option<&'static str>,
    here: Vec<String>,
    elsewhere: Vec<(Option<String>, Vec<String>)>,
}

fn host() -> Host {
    Host {
        draft: ComposerMessage::default(),
        conversation: "first",
        accepts: true,
        paste: Vec::new(),
        taken: None,
        then: None,
        here: Vec::new(),
        elsewhere: Vec::new(),
    }
}

fn names(files: &[ChatFile]) -> Vec<String> {
    files.iter().map(|file| file.name.clone()).collect()
}

/// Pastes what waits, as the platform would between two passes, and switches after it.
fn between_passes(ui: &egui::Ui, host: &mut Host) {
    if !host.paste.is_empty() {
        host.taken = Some(paste_files(ui.ctx(), std::mem::take(&mut host.paste)));
        host.conversation = host.then.take().unwrap_or(host.conversation);
    }
}

fn composer() -> Harness<'static, Host> {
    let mut harness = window_of(egui::vec2(600.0, 300.0), host(), |ui, host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        between_passes(ui, host);
        let out = MessageComposer::new("composer")
            .value(&mut host.draft)
            .accepts_files(host.accepts)
            .pastes_original_files(true)
            .show(ui);
        host.here.extend(names(&out.pasted_files));
    });
    harness.run_steps(3);
    harness
}

fn files() -> Vec<ChatFile> {
    vec![ChatFile::new("notes.pdf"), ChatFile::new("photo.png")]
}

// RC-MESSAGE-COMPOSER-3.13: the composer in focus reports the files in order.
#[test]
fn the_focused_composer_takes_pasted_files_in_order() {
    let mut harness = composer();
    harness.click(MESSAGE.0, MESSAGE.1).run_steps(3);
    harness.state_mut().paste = files();
    harness.run_steps(3);
    assert_eq!(harness.state().taken, Some(true));
    assert_eq!(harness.state().here, ["notes.pdf", "photo.png"]);
}

// RC-MESSAGE-COMPOSER-3.13: without the focus, or while it takes no files, nobody takes them.
#[test]
fn no_composer_takes_files_without_focus_or_when_it_refuses_them() {
    let mut harness = composer();
    harness.state_mut().paste = files();
    harness.run_steps(3);
    assert_eq!(harness.state().taken, Some(false), "not in focus");
    harness.click(MESSAGE.0, MESSAGE.1).run_steps(3);
    harness.state_mut().accepts = false;
    harness.run_steps(3);
    harness.state_mut().paste = files();
    harness.run_steps(3);
    assert_eq!(harness.state().taken, Some(false), "takes no files");
    assert_eq!(harness.state().here, Vec::<String>::new());
}

// RC-CHAT-4.16, RC-MESSAGE-COMPOSER-3.13: files pasted just before the chat shows another
// conversation are reported with the one they belong to.
#[test]
fn files_stay_with_the_conversation_they_were_pasted_in() {
    let mut harness = window_of(egui::vec2(600.0, 500.0), host(), |ui, host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        between_passes(ui, host);
        let messages: [ChatMessageData; 0] = [];
        let people = [ChatParticipant::new("me", "Sam Rivera")];
        let out = Chat::new("chat", &messages, &people, "me")
            .conversation(host.conversation)
            .now(1_772_445_600.0)
            .composer(true)
            .accepts_files(true)
            .pastes_original_files(true)
            .show(ui);
        host.here.extend(names(&out.pasted_files));
        host.elsewhere.extend(
            out.pasted_elsewhere
                .map(|p| (p.conversation, names(&p.files))),
        );
    });
    harness.run_steps(3);
    harness.click(MESSAGE.0, MESSAGE.1).run_steps(3);
    harness.state_mut().paste = files();
    harness.state_mut().then = Some("second");
    harness.run_steps(4);
    assert_eq!(harness.state().here, Vec::<String>::new());
    assert_eq!(
        harness.state().elsewhere,
        [(
            Some("first".to_owned()),
            vec!["notes.pdf".to_owned(), "photo.png".to_owned()]
        )]
    );
}

// RC-MESSAGE-COMPOSER-3.13: with a text box of its own for each conversation, the composer drawn in
// place of the one the files were pasted in reports them.
#[test]
fn files_reach_the_composer_drawn_in_place_of_their_own() {
    let mut harness = window_of(egui::vec2(600.0, 500.0), host(), |ui, host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        between_passes(ui, host);
        let messages: [ChatMessageData; 0] = [];
        let people = [ChatParticipant::new("me", "Sam Rivera")];
        let out = Chat::new("chat", &messages, &people, "me")
            .conversation(host.conversation)
            .now(1_772_445_600.0)
            .composer(true)
            .composer_input_id(egui::Id::unique(("message", host.conversation)))
            .accepts_files(true)
            .pastes_original_files(true)
            .show(ui);
        host.here.extend(names(&out.pasted_files));
        host.elsewhere.extend(
            out.pasted_elsewhere
                .map(|p| (p.conversation, names(&p.files))),
        );
    });
    harness.run_steps(3);
    harness.click(MESSAGE.0, MESSAGE.1).run_steps(3);
    harness.state_mut().paste = files();
    harness.state_mut().then = Some("second");
    harness.run_steps(8);
    assert_eq!(harness.state().here, Vec::<String>::new());
    assert_eq!(
        harness.state().elsewhere,
        [(Some("first".to_owned()), names(&files()))]
    );
}
