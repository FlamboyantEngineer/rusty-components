//! Lab of the measured list.

use egui::{Align, ScrollArea, Ui};
use rusty_components::{
    Button, Card, CommentAuthor, CommentThread, Heading, MeasuredItem, MeasuredList, Size,
    ThreadComment,
};

use crate::section::{caption, row, section};

/// What the lab keeps between frames.
#[derive(Debug)]
pub struct MeasuredState {
    notes: Vec<Note>,
    /// The note open; opening another closes it.
    open: Option<usize>,
    goal: Option<(String, Option<Align>)>,
    added: usize,
}

/// One note about a garden bed, a comment thread as long as its text.
#[derive(Debug)]
struct Note {
    key: String,
    comments: Vec<ThreadComment>,
}

/// Every this many notes a header starts a new bed.
const BED: usize = 40;
const WORDS: [&str; 4] = [
    "Water in the evening.",
    "The south side dries out first, so start there and come back for the rest after an hour.",
    "Seedlings came up in two rows out of three. Sow the third again, a little deeper, and cover it with straw until the nights are warm.",
    "Prune after the last frost.",
];

fn note(number: usize) -> Note {
    let words = WORDS.get(number % WORDS.len()).copied().unwrap_or_default();
    let author = CommentAuthor::new("Ana Lopez");
    Note {
        key: format!("note-{number}"),
        comments: vec![ThreadComment::new(
            format!("comment-{number}"),
            author,
            format!("Note {number}. {words}"),
        )],
    }
}

impl Default for MeasuredState {
    fn default() -> Self {
        Self {
            notes: (1..=600).map(note).collect(),
            open: None,
            goal: None,
            added: 0,
        }
    }
}

/// The measured list lab.
pub fn measured_list(ui: &mut Ui, state: &mut MeasuredState) {
    section(
        ui,
        "Six hundred threads",
        "Each thread is as tall as its text; only those near the view are drawn. Opening one closes the other and stays under the pointer, notes added at the top leave what you read in place, and a thread never drawn scrolls into view.",
        |ui| {
            row(ui, |ui| {
                if ui
                    .add(Button::new("Go to note 450").size(Size::Sm))
                    .clicked()
                {
                    state.goal = Some(("note-450".to_owned(), Some(Align::Center)));
                }
                if ui
                    .add(Button::new("Go to the top").size(Size::Sm))
                    .clicked()
                {
                    state.goal = Some(("bed-0".to_owned(), Some(Align::Min)));
                }
                if ui
                    .add(Button::new("Add 5 at the top").size(Size::Sm))
                    .clicked()
                {
                    let first = 1000 + state.added * 5;
                    state.added += 1;
                    state.notes.splice(0..0, (first..first + 5).map(note));
                }
            });
            // Headers and notes in one list: what each item draws.
            let mut items = Vec::new();
            let mut drawn = Vec::new();
            for (index, note) in state.notes.iter().enumerate() {
                if index % BED == 0 {
                    items.push(MeasuredItem::header(format!("bed-{}", index / BED)));
                    drawn.push(Err(index / BED + 1));
                }
                items.push(MeasuredItem::new(&note.key).kept(state.open == Some(index)));
                drawn.push(Ok((index, note)));
            }
            let (open, goal) = (&mut state.open, state.goal.take());
            let shown = ScrollArea::vertical()
                .id_salt("measured-list")
                .max_height(420.0)
                .show(ui, |ui| {
                    let mut list = MeasuredList::new("notes", &items).label("Garden notes");
                    if let Some((key, align)) = goal {
                        list = list.scroll_to(key, align);
                    }
                    list.show(ui, |ui, index| match drawn.get(index) {
                        Some(Ok((index, note))) => thread(ui, *index, note, open),
                        Some(Err(bed)) => {
                            ui.add(Heading::new(format!("Bed {bed}"), 3));
                        }
                        None => {}
                    })
                })
                .inner;
            caption(ui, &format!("Drawn: {} of {}", shown.drawn, items.len()));
        },
    );
}

/// One thread, with a reply box while it is open.
fn thread(ui: &mut Ui, index: usize, note: &Note, open: &mut Option<usize>) {
    Card::new(&note.key).show(ui, |ui| {
        let _ = CommentThread::new(&note.key, &note.comments).show(ui);
        ui.add_space(8.0);
        let is_open = *open == Some(index);
        let name = if is_open { "Close" } else { "Open" };
        if ui.add(Button::new(name).size(Size::Sm)).clicked() {
            *open = (!is_open).then_some(index);
        }
        if is_open {
            ui.label(

                "The gardener reads this on the way out. Write what to bring along, and where the key is.",
            );
        }
    });
}
