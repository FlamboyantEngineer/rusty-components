//! What an editor keeps once it is no longer shown: a file view or a form that walks through
//! records gives each editor an id of its own and leaves it behind.

use egui::{Event, Key, Modifiers, Role, Ui};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{CodeEditor, CodeField, EmojiPicker, RichTextDocument, RichTextEditor};

#[derive(Clone, Copy, Debug)]
enum Editor {
    Code,
    Field,
    RichText,
    Emoji,
}

struct Page {
    editor: Editor,
    text: String,
    doc: RichTextDocument,
    /// The record whose editor is shown, if any.
    record: Option<usize>,
}

impl Page {
    fn show(&mut self, ui: &mut Ui) {
        let Some(record) = self.record else {
            return;
        };
        match self.editor {
            Editor::Code => {
                CodeEditor::new(&mut self.text)
                    .label("Source")
                    .id_salt(record)
                    .language("rust")
                    .show(ui);
            }
            Editor::Field => {
                let _ = CodeField::new("Source", &mut self.text)
                    .id_salt(record)
                    .language("json")
                    .show(ui);
            }
            Editor::RichText => {
                let _ = RichTextEditor::new("Source", &mut self.doc)
                    .id_salt(record)
                    .show(ui);
            }
            Editor::Emoji => {
                let _ = EmojiPicker::new(record).show(ui);
            }
        }
    }

    fn content(&self) -> String {
        match self.editor {
            Editor::Code | Editor::Field | Editor::Emoji => self.text.clone(),
            Editor::RichText => self.doc.json().to_string(),
        }
    }
}

fn harness(editor: Editor) -> Harness<'static, Page> {
    Harness::new_ui_state(
        |ui, page: &mut Page| page.show(ui),
        Page {
            editor,
            text: "[1]".to_owned(),
            doc: RichTextDocument::empty(),
            record: Some(0),
        },
    )
}

fn frames(harness: &mut Harness<'_, Page>, count: usize) {
    for _ in 0..count {
        harness.step();
    }
}

fn focus(harness: &mut Harness<'_, Page>) {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Source")
        .focus();
    harness.run();
}

fn undo(harness: &mut Harness<'_, Page>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
}

/// Types into a fresh editor and leaves it for `away` frames, or keeps it in view as long; the
/// text typed and the text after focusing it again and undoing.
fn undone_after(editor: Editor, away: usize, hide: bool) -> (String, String) {
    let mut harness = harness(editor);
    focus(&mut harness);
    harness.event(Event::Text("7".to_owned()));
    harness.run();
    let typed = harness.state().content();
    assert!(typed.contains('7'), "{editor:?}: {typed}");
    if hide {
        harness.state_mut().record = None;
    }
    frames(&mut harness, away);
    harness.state_mut().record = Some(0);
    harness.run();
    focus(&mut harness);
    undo(&mut harness);
    (typed, harness.state().content())
}

// RC-CODE-EDITOR-1.13, RC-RICH-TEXT-EDITOR-3.8: an editor in view keeps its undo steps however
// long it rests, and one out of view for less than a second does too.
#[test]
fn a_visible_or_briefly_hidden_editor_keeps_its_undo_steps() {
    for editor in [Editor::Code, Editor::Field, Editor::RichText] {
        let (typed, undone) = undone_after(editor, 200, false);
        assert_ne!(typed, undone, "{editor:?} in view");
        let (typed, undone) = undone_after(editor, 40, true);
        assert_ne!(typed, undone, "{editor:?} hidden for a moment");
    }
}

// RC-CODE-EDITOR-1.13, RC-RICH-TEXT-EDITOR-3.8: an editor hidden for more than a second comes back
// with its text and nothing to undo.
#[test]
fn an_editor_hidden_for_long_gives_back_its_undo_steps() {
    for editor in [Editor::Code, Editor::Field, Editor::RichText] {
        let (typed, undone) = undone_after(editor, 70, true);
        assert_eq!(typed, undone, "{editor:?}");
    }
}

// RC-CODE-EDITOR-1.13, RC-RICH-TEXT-EDITOR-3.8, RC-EMOJI-PICKER-4.2, RC-FIELD-6.6: editors under
// ever new ids leave only what egui keeps for a text edit and a scroll area.
#[test]
fn editors_of_past_records_leave_nothing_of_their_own() {
    for (editor, most) in [
        (Editor::Code, 3),
        (Editor::Field, 3),
        (Editor::RichText, 0),
        (Editor::Emoji, 3),
    ] {
        let mut harness = harness(editor);
        let kept = |harness: &mut Harness<'_, Page>| {
            harness.state_mut().record = None;
            frames(harness, 200);
            harness.ctx.data(egui::util::IdTypeMap::len)
        };
        let before = kept(&mut harness);
        for record in 1..=10 {
            harness.state_mut().record = Some(record);
            frames(&mut harness, 3);
        }
        let left = kept(&mut harness) - before;
        assert!(left <= 10 * most, "{editor:?} left {left} values");
    }
}
