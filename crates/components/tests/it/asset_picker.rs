//! Behaviour of the asset picker, driven through its accessibility tree by role and label. The
//! harness state stands in for the owner's loader: it answers each search and page at once from
//! a fixed catalog.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{AssetPicker, AssetPickerItem, AssetSearchState};

const PAGE: usize = 4;

#[derive(Default)]
struct Owner {
    catalog: Vec<AssetPickerItem>,
    results: Vec<AssetPickerItem>,
    state: AssetSearchState,
    cursor: Option<usize>,
    query: String,
    searches: Vec<String>,
    pages: usize,
    fail_next_page: bool,
    more_failed: bool,
    folder: String,
    delay: f64,
    inserted: Vec<AssetPickerItem>,
    cancelled: usize,
    /// Answer searches on the next pass instead of at once.
    slow: bool,
    waiting: Option<String>,
}

impl Owner {
    fn search(&mut self, query: &str) {
        query.clone_into(&mut self.query);
        let found: Vec<_> = self.matching();
        self.results = found.into_iter().take(PAGE).collect();
        self.cursor = Some(PAGE);
        self.state = AssetSearchState::Ready;
        self.more_failed = false;
    }

    fn matching(&self) -> Vec<AssetPickerItem> {
        self.catalog
            .iter()
            .filter(|item| {
                item.name
                    .to_lowercase()
                    .contains(&self.query.to_lowercase())
            })
            .cloned()
            .collect()
    }

    fn next_page(&mut self) {
        self.pages += 1;
        if std::mem::take(&mut self.fail_next_page) {
            self.more_failed = true;
            return;
        }
        let from = self.cursor.unwrap_or(0);
        let found = self.matching();
        self.results
            .extend(found.iter().skip(from).take(PAGE).cloned());
        self.cursor = Some(from + PAGE);
        self.more_failed = false;
    }

    fn has_more(&self) -> bool {
        self.cursor
            .is_some_and(|cursor| cursor < self.matching().len())
    }
}

fn catalog() -> Vec<AssetPickerItem> {
    let names = [
        "Harbor at dawn",
        "Harbor at dusk",
        "Forest trail",
        "Mountain lake",
        "City skyline",
        "Desert road",
        "Harbor crane",
    ];
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            AssetPickerItem::new(format!("a{index}"), *name, format!("lab://asset/{index}"))
        })
        .collect()
}

fn picker(owner: Owner) -> Harness<'static, Owner> {
    Harness::new_ui_state(
        |ui, owner: &mut Owner| {
            if let Some(query) = owner.waiting.take() {
                owner.search(&query);
            }
            let has_more = owner.has_more();
            let response = AssetPicker::new("Insert an image")
                .results(&owner.results)
                .state(owner.state)
                .has_more(has_more)
                .more_failed(owner.more_failed)
                .search_key(owner.folder.clone())
                .search_delay(owner.delay)
                .cancellable(true)
                .show(ui);
            if let Some(query) = response.search {
                owner.searches.push(query.clone());
                if owner.slow {
                    owner.state = AssetSearchState::Loading;
                    owner.waiting = Some(query);
                    // The host answers on the next pass and wakes the window to show it.
                    ui.ctx().request_repaint();
                } else {
                    owner.search(&query);
                }
            }
            if response.load_more {
                owner.next_page();
            }
            if let Some(item) = response.inserted {
                owner.inserted.push(item);
            }
            owner.cancelled += usize::from(response.cancelled);
        },
        owner,
    )
}

fn owner() -> Owner {
    Owner {
        catalog: catalog(),
        ..Owner::default()
    }
}

fn insert_enabled(harness: &Harness<'_, Owner>) -> bool {
    !harness
        .get_by_role_and_label(Role::Button, "Insert")
        .accesskit_node()
        .is_disabled()
}

#[test]
fn the_picker_browses_at_once_and_names_its_parts() {
    // RC-ASSET-PICKER-1.1
    let mut harness = picker(Owner {
        delay: 5.0,
        ..owner()
    });
    harness.run();
    assert_eq!(harness.state().searches, vec![String::new()]);
    harness.get_by_role_and_label(Role::Group, "Insert an image");
    harness.get_by_label("Search images");
    harness.get_by_role_and_label(Role::Row, "Harbor at dawn");
    harness.get_by_role_and_label(Role::Row, "Mountain lake");
    assert!(!insert_enabled(&harness));
}

#[test]
fn typing_searches_once_typing_pauses() {
    // RC-ASSET-PICKER-1.1
    let mut harness = picker(Owner {
        delay: 1.0,
        ..owner()
    });
    harness.run();
    harness.get_by_label("Search images").focus();
    harness.run();
    harness.get_by_label("Search images").type_text("harbor");
    harness.step();
    assert_eq!(
        harness.state().searches.len(),
        1,
        "no search before the pause"
    );
    harness.run_steps(6);
    assert_eq!(
        harness.state().searches,
        vec![String::new(), "harbor".to_owned()]
    );
    harness.get_by_role_and_label(Role::Row, "Harbor crane");
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "Forest trail")
            .is_none()
    );
}

#[test]
fn choosing_a_result_enables_insert_which_returns_it() {
    // RC-ASSET-PICKER-1.2
    let mut harness = picker(owner());
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Forest trail")
        .click();
    harness.run();
    assert!(insert_enabled(&harness));
    // Pressing the chosen result again keeps it.
    harness
        .get_by_role_and_label(Role::Row, "Forest trail")
        .click();
    harness.run();
    assert!(insert_enabled(&harness));
    harness
        .get_by_role_and_label(Role::Row, "Mountain lake")
        .click();
    harness.run();
    // The owner's details are the latest ones.
    harness.state_mut().results[3].alt = Some("A lake below peaks".to_owned());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Insert")
        .click();
    harness.run();
    let inserted = &harness.state().inserted;
    assert_eq!(inserted.len(), 1);
    assert_eq!(inserted[0].name, "Mountain lake");
    assert_eq!(inserted[0].alt.as_deref(), Some("A lake below peaks"));
}

#[test]
fn a_search_that_drops_the_choice_disables_insert_and_pages_keep_it() {
    // RC-ASSET-PICKER-1.2
    let mut harness = picker(Owner {
        delay: 0.0,
        ..owner()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Harbor at dawn")
        .click();
    harness.run();
    // The next page only adds results.
    harness.state_mut().next_page();
    harness.run();
    assert!(insert_enabled(&harness));

    harness.get_by_label("Search images").focus();
    harness.run();
    harness.get_by_label("Search images").type_text("forest");
    harness.run_steps(3);
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "Harbor at dawn")
            .is_none()
    );
    assert!(!insert_enabled(&harness));
}

#[test]
fn the_end_of_the_results_asks_for_the_next_page_and_a_failure_offers_retry() {
    // RC-ASSET-PICKER-1.1
    let mut harness = picker(Owner {
        fail_next_page: true,
        ..owner()
    });
    harness.run();
    assert_eq!(harness.state().pages, 1, "the visible end asked once");
    harness.get_by_role_and_label(Role::Status, "Search is unavailable.");
    harness.get_by_role_and_label(Role::Row, "Harbor at dawn");

    harness.get_by_role_and_label(Role::Button, "Retry").click();
    harness.run();
    assert_eq!(harness.state().pages, 2);
    harness.get_by_role_and_label(Role::Row, "Harbor crane");
    assert!(harness.query_by_role(Role::Status).is_none());
}

#[test]
fn the_grid_says_when_it_is_loading_empty_or_failed() {
    // RC-ASSET-PICKER-1.1
    let mut harness = picker(owner());
    harness.run();
    harness.state_mut().results.clear();
    harness.run();
    harness.get_by_role_and_label(Role::Status, "No images found");
    harness.state_mut().state = AssetSearchState::Failed;
    harness.run();
    harness.get_by_role_and_label(Role::Status, "Search is unavailable.");
    harness.state_mut().state = AssetSearchState::Loading;
    // The spinner keeps repainting.
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Status, "Loading");
}

#[test]
fn a_new_search_key_clears_the_choice_and_searches_again() {
    // RC-ASSET-PICKER-1.3, 1.4
    let mut harness = picker(Owner {
        slow: true,
        ..owner()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "City skyline")
        .click();
    harness.run();
    assert!(insert_enabled(&harness));
    let searches = harness.state().searches.len();
    harness.state_mut().folder = "Archive".to_owned();
    harness.run();
    assert_eq!(harness.state().searches.len(), searches + 1);
    // The same asset in the new source still waits for a choice.
    harness.get_by_role_and_label(Role::Row, "City skyline");
    assert!(!insert_enabled(&harness));

    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    harness.run();
    assert_eq!(harness.state().cancelled, 1);
}

#[test]
fn the_picker_draws_at_any_width() {
    // RC-ASSET-PICKER-1.1: also in a side panel dragged closed.
    let results = catalog();
    let mut harness = Harness::new_ui_state(
        move |ui, width: &mut u8| {
            let size = egui::vec2(f32::from(*width), 300.0);
            let area = egui::Rect::from_min_size(egui::pos2(8.0, 8.0), size);
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                let _ = AssetPicker::new("Insert an image")
                    .results(&results)
                    .state(AssetSearchState::Ready)
                    .show(ui);
            });
        },
        60_u8,
    );
    for width in (0..60).rev() {
        *harness.state_mut() = width;
        harness.run_steps(2);
    }
    harness.get_by_role_and_label(Role::Group, "Insert an image");
}

#[test]
fn a_delay_without_end_never_searches() {
    // RC-ASSET-PICKER-1.1
    for delay in [f64::INFINITY, f64::MAX, f64::NAN] {
        let mut harness = picker(Owner { delay, ..owner() });
        harness.run_steps(2);
        harness.get_by_label("Search images").focus();
        harness.run_steps(2);
        harness.get_by_label("Search images").type_text("a");
        harness.run_steps(8);
        let searches = harness.state().searches.len();
        assert_eq!(searches, if delay.is_nan() { 2 } else { 1 }, "{delay}");
    }
}

// RC-ASSET-PICKER-1.2: the chosen item has the selected fill, and its border stays.
#[test]
fn the_chosen_result_takes_the_selected_fill() {
    let mut harness = picker(owner());
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Forest trail")
        .click();
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let borders = harness.output().shapes.iter().filter_map(|clipped| {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            Some((rect.fill == theme.selected(), rect.stroke.color))
        } else {
            None
        }
    });
    let borders: Vec<_> = borders.collect();
    assert!(borders.iter().any(|(selected, _)| *selected));
    assert!(
        borders
            .iter()
            .all(|(_, color)| *color != theme.accent_ink())
    );
}

/// Counts the thumbnails asked for, by address; each is a small picture at once.
#[derive(Default)]
struct Thumbnails(std::sync::Mutex<std::collections::BTreeSet<String>>);

impl Thumbnails {
    fn asked(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|asked| asked.iter().cloned().collect())
            .unwrap_or_default()
    }
}

impl egui::load::ImageLoader for Thumbnails {
    fn id(&self) -> &'static str {
        "asset-picker-test-thumbnails"
    }

    fn load(
        &self,
        _ctx: &egui::Context,
        uri: &str,
        _size_hint: egui::load::SizeHint,
    ) -> egui::load::ImageLoadResult {
        if !uri.starts_with("lab://") {
            return Err(egui::load::LoadError::NotSupported);
        }
        if let Ok(mut asked) = self.0.lock() {
            asked.insert(uri.to_owned());
        }
        Ok(egui::load::ImagePoll::Ready {
            image: std::sync::Arc::new(egui::ColorImage::filled([4, 3], egui::Color32::BLUE)),
        })
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

#[test]
fn only_the_results_in_view_draw_their_thumbnails() {
    // RC-ASSET-PICKER-1.5
    let thumbnails = std::sync::Arc::new(Thumbnails::default());
    let loader = std::sync::Arc::clone(&thumbnails);
    let results: Vec<_> = (0..300)
        .map(|at| {
            AssetPickerItem::new(
                format!("a{at:03}"),
                format!("Picture {at:03}"),
                format!("lab://asset/{at:03}"),
            )
        })
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 480.0))
        .build_ui(move |ui| {
            let shared: std::sync::Arc<dyn egui::load::ImageLoader + Send + Sync> = loader.clone();
            ui.ctx().add_image_loader(shared);
            let _ = AssetPicker::new("Insert an image")
                .results(&results)
                .show(ui);
        });
    harness.run_steps(4);
    let first = thumbnails.asked();
    assert!(
        first.contains(&"lab://asset/000".to_owned()) && first.len() <= 16,
        "{first:?}"
    );
    // Every result keeps its place, name and role, and the rows their height once drawn.
    let last = harness
        .get_by_role_and_label(Role::Row, "Picture 299")
        .rect();
    let end =
        |harness: &Harness<'_>, name: &str| harness.get_by_role_and_label(Role::Row, name).rect();
    let drawn = end(&harness, "Picture 000");
    assert!(
        (last.height() - drawn.height()).abs() < 0.1,
        "{last:?} {drawn:?}"
    );
    harness
        .get_by_role_and_label(Role::Row, "Picture 000")
        .focus();
    harness.run_steps(4);
    harness.key_press(egui::Key::End);
    harness.run_steps(60);
    let asked = thumbnails.asked();
    assert!(asked.contains(&"lab://asset/299".to_owned()), "{asked:?}");
    let far = end(&harness, "Picture 299");
    let top = end(&harness, "Picture 000");
    assert!(
        ((far.top() - top.top()) - (last.top() - drawn.top())).abs() < 0.5,
        "the rows keep their place"
    );
}
