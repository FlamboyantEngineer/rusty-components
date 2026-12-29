//! The lab window: a bar to pick the lab, stylesheet and theme over the lab's page.

use std::sync::LazyLock;

use egui::{
    Align, CentralPanel, Frame, Layout, Margin, Panel, RichText, ScrollArea, Stroke,
    ThemePreference, Ui, vec2,
};
use rusty_components::{
    Density, Flavor, LabelLayout, Outline, OutlineHeading, PickerEntry, PickerOption,
    PickerSection, SegmentedChoice, SelectField, Size, Theme, scroll_spy, theme::Weight,
};

use crate::lab_groups::LabGroup;
use crate::labs::State;
use crate::registry::Lab;
use crate::section::{PageSection, begin_page_sections, take_page_sections};

/// The narrowest window that shows the outline beside the lab, as ui-components' labs do.
const OUTLINE_MIN_WIDTH: f32 = 960.0;
/// The page's widest content, as ui-components' labs lay theirs out.
const PAGE_MAX_WIDTH: f32 = 980.0;
/// The outline column's width.
const OUTLINE_WIDTH: f32 = 240.0;
/// The narrowest bar that holds its title and controls on one line, in the wider stylesheet.
const BAR_LINE_WIDTH: f32 = 800.0;
/// The lab picker's width: enough for the longest title, so picking never resizes the bar.
const PICKER_WIDTH: f32 = 260.0;
/// How far below the page's top a followed section's title lands.
const TITLE_GAP: f32 = 8.0;

/// The outline of the lab's sections beside the page (RC-LABS-1.6): what the page drew last
/// frame, where the page was scrolled, the current section and a pending jump.
#[derive(Debug, Default)]
struct PageOutline {
    lab: Option<Lab>,
    headings: Vec<OutlineHeading>,
    /// Each title's top in the page's content, in the order of `headings`.
    tops: Vec<f32>,
    offset: f32,
    range: f32,
    current: Option<String>,
    jump: Option<f32>,
}

impl PageOutline {
    /// Forgets the sections when another lab opens, which starts at its top (RC-LABS-1.9).
    fn open(&mut self, lab: Lab) {
        if self.lab != Some(lab) {
            *self = Self {
                lab: Some(lab),
                jump: Some(0.0),
                ..Self::default()
            };
        }
    }

    /// Whether the outline shows beside a page `width` wide.
    fn shows(&self, width: f32) -> bool {
        width >= OUTLINE_MIN_WIDTH && self.headings.len() >= 2
    }

    /// Takes in the sections the page drew and where it stands; returns whether they changed.
    fn update(
        &mut self,
        sections: Vec<PageSection>,
        content_top: f32,
        offset: f32,
        range: f32,
    ) -> bool {
        self.tops = sections
            .iter()
            .map(|section| section.top - content_top)
            .collect();
        self.offset = offset;
        self.range = range;
        let headings: Vec<OutlineHeading> = sections
            .into_iter()
            .map(|section| OutlineHeading::new(section.id, section.title, section.level))
            .collect();
        let changed = headings != self.headings;
        if changed {
            self.headings = headings;
        }
        changed
    }

    /// Draws the outline; a followed entry asks the page to scroll its title to the top.
    fn show(&mut self, ui: &mut Ui) {
        let tracked = scroll_spy(&self.tops, self.offset, self.range, TITLE_GAP + 1.0)
            .and_then(|index| self.headings.get(index))
            .map(|heading| heading.id.as_str());
        let response = Outline::new("lab-outline", &self.headings)
            .label("Lab sections")
            .current(&mut self.current)
            .tracked(tracked)
            .show(ui);
        if let Some(followed) = response.followed {
            let index = self
                .headings
                .iter()
                .position(|heading| heading.id == followed);
            self.jump = index
                .and_then(|index| self.tops.get(index))
                .map(|top| (top - TITLE_GAP).max(0.0));
        }
    }
}

/// The index is fixed, so group and sort it just once across all frames (RC-LABS-1.4).
static LAB_INDEX: LazyLock<Vec<PickerEntry>> = LazyLock::new(|| {
    LabGroup::ALL
        .iter()
        .map(|group| {
            let options = group
                .labs()
                .into_iter()
                .map(|lab| PickerOption::new(lab.id(), lab.title()));
            PickerSection::new(group.title(), options)
                .label(group.title())
                .into()
        })
        .collect()
});

/// The lab picker narrows the grouped index by title (RC-LABS-1.4).
fn lab_picker(ui: &mut Ui, lab: &mut Lab) {
    let mut id = Some(lab.id().to_owned());
    let response = SelectField::single("Lab", &mut id)
        .id_salt("lab-picker")
        .options_ref(&LAB_INDEX)
        .label_layout(LabelLayout::ControlOnly)
        // No reserved message line, so the field is as tall as the bar's other controls.
        .density(Density::Compact)
        .filterable(true)
        .size(Size::Sm)
        .width(PICKER_WIDTH)
        .show(ui);
    if response.changed
        && let Some(picked) = id.as_deref().and_then(Lab::from_id)
    {
        *lab = picked;
    }
}

/// The name of these labs at the bar's start.
fn bar_title(ui: &mut Ui, theme: &Theme) {
    ui.label(
        RichText::new("rusty-components")
            .font(theme.font(theme.tokens.font_size, Weight::Strong))
            .color(theme.text()),
    );
    ui.label(RichText::new("labs").color(theme.muted()));
}

/// How the labs open: which lab, theme and stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The lab shown first.
    pub lab: Lab,
    /// Light, dark, or the system's.
    pub theme: ThemePreference,
    /// The ui-components stylesheet the tokens come from.
    pub flavor: Flavor,
    /// A pixel parity case shown alone, without the lab bar (RC-LABS-1.5).
    pub parity: Option<&'static str>,
    /// Whether a lab with sections shows its outline (RC-LABS-1.6).
    pub outline: bool,
}

impl Options {
    /// Reads `[lab] [--theme light|dark|system] [--flavor reference|shadcn] [--parity <case>]
    /// [--outline on|off]`.
    pub fn from_args(args: impl Iterator<Item = String>) -> Self {
        let mut options = Self {
            lab: Lab::default(),
            theme: ThemePreference::Light,
            flavor: Flavor::Reference,
            parity: None,
            outline: true,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--theme" => {
                    options.theme = match args.next().as_deref() {
                        Some("dark") => ThemePreference::Dark,
                        Some("system") => ThemePreference::System,
                        _ => ThemePreference::Light,
                    };
                }
                "--flavor" => {
                    options.flavor = match args.next().as_deref() {
                        Some("shadcn") => Flavor::Shadcn,
                        _ => Flavor::Reference,
                    };
                }
                "--outline" => options.outline = args.next().as_deref() != Some("off"),
                "--parity" => {
                    options.parity = args.next().as_deref().and_then(crate::parity::find);
                }
                name => {
                    if let Some(found) = Lab::from_id(name) {
                        options.lab = found;
                    }
                }
            }
        }
        options
    }

    /// The parameters of the web labs' address that open what is shown now (RC-LABS-1.2).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn address(&self) -> [(&'static str, &'static str); 3] {
        let theme = match self.theme {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            ThemePreference::System => "system",
        };
        let flavor = match self.flavor {
            Flavor::Reference => "reference",
            Flavor::Shadcn => "shadcn",
        };
        [("lab", self.lab.id()), ("theme", theme), ("flavor", flavor)]
    }

    /// The title of the labs' window or browser tab.
    pub(crate) fn title(&self) -> String {
        format!("{} \u{b7} rusty-components labs", self.lab.title())
    }
}

/// The labs as an eframe app.
pub struct LabApp {
    options: Options,
    state: State,
    outline: PageOutline,
    /// What the window's title and the web's address last said.
    announced: Option<Options>,
}

impl LabApp {
    /// Installs the theme in `ctx` and opens the labs.
    pub fn new(ctx: &egui::Context, options: Options) -> Self {
        rusty_components::theme::install(ctx, options.flavor);
        ctx.set_theme(options.theme);
        Self {
            options,
            state: State::default(),
            outline: PageOutline::default(),
            announced: None,
        }
    }

    /// Names the shown lab in the window's title and, on the web, writes it, the theme and the
    /// flavor into the page's address, when one of them changed (RC-LABS-1.2).
    fn announce(&mut self, ctx: &egui::Context) {
        if self.announced == Some(self.options) {
            return;
        }
        self.announced = Some(self.options);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.options.title()));
        #[cfg(target_arch = "wasm32")]
        crate::web_address::follow(&self.options);
    }

    /// The bar: its title and picker at the start and its switches at the end of one line, or, in
    /// a window too narrow for that, the switches under them, each over as many lines as they
    /// take (RC-LABS-1.2).
    fn bar(&mut self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        // As tall as its controls from the start: a row that grows when it meets the first of them
        // leaves the title above their middle.
        let size = vec2(ui.available_width(), Size::Sm.control_height(theme.tokens));
        let line = Layout::left_to_right(Align::Center);
        if size.x >= BAR_LINE_WIDTH {
            ui.allocate_ui_with_layout(size, line, |ui| {
                bar_title(ui, &theme);
                ui.add_space(12.0);
                self.bar_picker(ui, size.y);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.theme_choice(ui);
                    self.flavor_choice(ui);
                });
            });
        } else {
            ui.allocate_ui_with_layout(size, line.with_main_wrap(true), |ui| {
                ui.allocate_ui_with_layout(vec2(0.0, size.y), line, |ui| bar_title(ui, &theme));
                self.bar_picker(ui, size.y);
                ui.end_row();
                self.flavor_choice(ui);
                self.theme_choice(ui);
            });
        }
    }

    /// The lab picker in a bar whose lines are `height` tall.
    fn bar_picker(&mut self, ui: &mut Ui, height: f32) {
        // A field takes its height as it draws, so the row centres a box of the known height.
        ui.allocate_ui_with_layout(
            vec2(PICKER_WIDTH, height),
            Layout::top_down(Align::Min),
            |ui| lab_picker(ui, &mut self.options.lab),
        );
    }

    fn theme_choice(&mut self, ui: &mut Ui) {
        let mut preference = self.options.theme;
        let choice = SegmentedChoice::new(
            &mut preference,
            [
                (ThemePreference::Light, "Light"),
                (ThemePreference::Dark, "Dark"),
                (ThemePreference::System, "System"),
            ],
        );
        if ui.add(choice.size(Size::Sm)).changed() {
            self.options.theme = preference;
            ui.ctx().set_theme(preference);
        }
    }

    fn flavor_choice(&mut self, ui: &mut Ui) {
        let mut flavor = self.options.flavor;
        let choice = SegmentedChoice::new(
            &mut flavor,
            Flavor::ALL.map(|flavor| (flavor, flavor.name())),
        );
        if ui.add(choice.size(Size::Sm)).changed() {
            self.options.flavor = flavor;
            rusty_components::theme::set_flavor(ui.ctx(), flavor);
        }
    }
}

impl eframe::App for LabApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let theme = Theme::of(ui);
        if let Some(case) = self.options.parity {
            // The tool's page puts the ui-components case 16 pixels from the top left.
            CentralPanel::no_frame()
                .frame(
                    Frame::new()
                        .fill(theme.canvas())
                        .inner_margin(Margin::same(16)),
                )
                .show(ui, |ui| crate::parity::show(ui, case));
            return;
        }
        Panel::top("lab-bar")
            .frame(
                Frame::new()
                    .fill(theme.surface())
                    .stroke(Stroke::new(1.0, theme.border()))
                    // The page's top stays where the scripts in `tools/` press and cut.
                    .inner_margin(Margin::symmetric(16, 15)),
            )
            .show(ui, |ui| self.bar(ui));
        self.announce(ui.ctx());
        self.outline.open(self.options.lab);
        if self.options.outline && self.outline.shows(ui.ctx().content_rect().width()) {
            Panel::left("lab-outline")
                .resizable(false)
                .exact_size(OUTLINE_WIDTH)
                .frame(
                    Frame::new()
                        .fill(theme.canvas())
                        .inner_margin(Margin::symmetric(8, 16)),
                )
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("lab-outline-scroll")
                        .auto_shrink(false)
                        .show(ui, |ui| self.outline.show(ui));
                });
        }
        let ctx = ui.ctx().clone();
        CentralPanel::no_frame()
            .frame(Frame::new().fill(theme.canvas()))
            .show(ui, |ui| {
                let mut page = ScrollArea::both().auto_shrink(false);
                if let Some(top) = self.outline.jump.take() {
                    page = page.vertical_scroll_offset(top);
                }
                let output = page.show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(24, 16))
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width().min(PAGE_MAX_WIDTH));
                            let lab = self.options.lab;
                            begin_page_sections(ui, lab);
                            ui.label(
                                RichText::new(lab.title())
                                    .font(theme.font(theme.tokens.font_size_2xl, Weight::Strong))
                                    .color(theme.text()),
                            );
                            ui.label(RichText::new(lab.description()).color(theme.muted()));
                            lab.show(ui, &mut self.state);
                            ui.add_space(24.0);
                        });
                });
                let offset = output.state.clamped_offset().y;
                let range = (output.content_size.y - output.inner_rect.height()).max(0.0);
                let content_top = output.inner_rect.top() - offset;
                if self
                    .outline
                    .update(take_page_sections(&ctx), content_top, offset, range)
                {
                    ctx.request_repaint();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Options {
        Options::from_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    // RC-LABS-1.1, RC-LABS-1.2: the lab, theme and stylesheet come from the command line.
    #[test]
    fn reads_the_lab_theme_and_flavor() {
        let options = read(&["select", "--theme", "dark", "--flavor", "shadcn"]);
        assert_eq!(options.lab, Lab::Select);
        assert_eq!(options.theme, ThemePreference::Dark);
        assert_eq!(options.flavor, Flavor::Shadcn);
    }

    // RC-LABS-1.2: the title names the lab picked last, and the address opens what is shown.
    #[test]
    fn the_title_and_address_follow_what_is_shown() {
        use egui_kittest::kittest::Queryable as _;

        let titles = |harness: &egui_kittest::Harness<'static, Option<LabApp>>| -> Vec<String> {
            let commands = harness
                .output()
                .viewport_output
                .values()
                .flat_map(|viewport| &viewport.commands);
            commands
                .filter_map(|command| {
                    if let egui::ViewportCommand::Title(title) = command {
                        Some(title.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };
        let mut harness = labs(Lab::Link, vec2(1280.0, 400.0));
        assert_eq!(titles(&harness), Vec::<String>::new());
        if let Some(app) = harness.state_mut() {
            app.options.lab = Lab::Button;
        }
        harness.step();
        assert_eq!(titles(&harness), ["Button \u{b7} rusty-components labs"]);
        harness.get_by_label("Dark").click();
        harness.run_steps(4);
        harness.get_by_label(Flavor::Shadcn.name()).click();
        harness.run_steps(4);
        let shown = harness.state().as_ref().map(|app| app.options);
        let address = shown.map(|options| options.address());
        assert_eq!(
            address,
            Some([("lab", "button"), ("theme", "dark"), ("flavor", "shadcn")])
        );
        let args = address.into_iter().flatten().flat_map(|(key, value)| {
            (key != "lab")
                .then(|| format!("--{key}"))
                .into_iter()
                .chain([value.to_owned()])
        });
        assert_eq!(Some(Options::from_args(args)), shown);
    }

    // RC-LABS-1.2: light and the reference stylesheet are the defaults.
    #[test]
    fn defaults_to_the_first_lab_in_light_reference() {
        let options = read(&[]);
        assert_eq!(options.lab, Lab::default());
        assert_eq!(options.theme, ThemePreference::Light);
        assert_eq!(options.flavor, Flavor::Reference);
    }

    // RC-LABS-1.1: an unknown lab name keeps the default lab.
    #[test]
    fn an_unknown_lab_keeps_the_default() {
        assert_eq!(
            read(&["no-such-lab", "--theme", "system"]).lab,
            Lab::default()
        );
        assert_eq!(read(&["--theme", "system"]).theme, ThemePreference::System);
    }

    // RC-LABS-1.2: the title and every control of the bar sit on one middle line.
    #[test]
    fn the_bar_centres_its_title_and_controls() {
        use egui::Role;
        use egui_kittest::{Harness, kittest::Queryable as _};

        let mut app = None;
        let mut harness = Harness::builder()
            .with_size(vec2(940.0, 60.0))
            .build_ui(move |ui| {
                app.get_or_insert_with(|| LabApp::new(ui.ctx(), read(&[])))
                    .bar(ui);
            });
        harness.run();
        let title = harness.get_by_label("rusty-components").rect().center().y;
        for middle in [
            harness.get_by_role_and_label(Role::ComboBox, "Lab").rect(),
            harness.get_by_label("Dark").rect(),
        ]
        .map(|rect| rect.center().y)
        {
            assert!((middle - title).abs() <= 1.0, "{middle} beside {title}");
        }
    }

    // RC-LABS-1.2: from 360 px on the bar's title and controls never lie on each other or leave the
    // window, in both stylesheets; a bar too narrow for one line takes more of them, above the page.
    #[test]
    fn the_bar_wraps_in_a_narrow_window() {
        use egui::Role;
        use egui_kittest::kittest::Queryable as _;

        for flavor in Flavor::ALL {
            let mut harness = labs(Lab::Link, vec2(360.0, 500.0));
            if let Some(app) = harness.state_mut() {
                app.options.flavor = flavor;
            }
            rusty_components::theme::set_flavor(&harness.ctx, flavor);
            for width in (360..=1100_u16).step_by(20) {
                let window = vec2(f32::from(width), 500.0);
                harness.set_size(window);
                harness.run_steps(4);
                let parts: Vec<(&str, egui::Rect)> = vec![
                    (
                        "title",
                        harness
                            .get_by_label("rusty-components")
                            .rect()
                            .union(harness.get_by_label("labs").rect()),
                    ),
                    (
                        "picker",
                        harness.get_by_role_and_label(Role::ComboBox, "Lab").rect(),
                    ),
                    (
                        "stylesheets",
                        harness
                            .get_by_label("Reference")
                            .rect()
                            .union(harness.get_by_label("shadcn/ui").rect()),
                    ),
                    (
                        "themes",
                        harness
                            .get_by_label("Light")
                            .rect()
                            .union(harness.get_by_label("System").rect()),
                    ),
                ];
                let inside = egui::Rect::from_min_size(egui::Pos2::ZERO, window);
                let page = harness.get_by_label(Lab::Link.description()).rect().top();
                for (index, (name, rect)) in parts.iter().enumerate() {
                    assert!(
                        inside.contains_rect(*rect) && rect.bottom() < page,
                        "{flavor:?} {width}: the {name} at {rect:?}, the page from {page}"
                    );
                    for (other, beside) in parts.iter().skip(index + 1) {
                        assert!(
                            !rect.intersects(*beside),
                            "{flavor:?} {width}: the {name} at {rect:?} and the {other} at {beside:?}"
                        );
                    }
                }
            }
        }
    }

    // RC-LABS-1.4: type immediately on each opening, without focusing the search box by hand.
    #[test]
    fn the_picker_reuses_the_full_index_after_a_search() {
        use egui::Role;
        use egui_kittest::{
            Harness,
            kittest::{AccessKitNode, NodeT as _, Queryable as _},
        };

        // The keyboard is in the search box, which names the highlighted lab as its active
        // descendant, so AccessKit reports that row as focused.
        fn expect_search_focused(harness: &Harness<'_, Lab>, active: &str) {
            let focused = harness.ctx.memory(egui::Memory::focused);
            let search = harness.get_by_label("Filter Lab");
            assert_eq!(
                focused.map(|id| id.accesskit_id()),
                Some(search.accesskit_node().locate().0)
            );
            assert!(
                harness
                    .get_by_role_and_label(Role::ListBoxOption, active)
                    .is_focused()
            );
        }

        let mut harness = Harness::new_ui_state(lab_picker, Lab::Button);
        harness.get_by_role_and_label(Role::ComboBox, "Lab").click();
        harness.run();
        expect_search_focused(&harness, "Button");
        harness.event(egui::Event::Text("GLYPH".into()));
        harness.run();
        assert_eq!(harness.query_all_by_role(Role::ListBoxOption).count(), 1);
        harness
            .get_by_role_and_label(Role::ListBoxOption, "Glyphs")
            .click();
        harness.run();
        assert_eq!(*harness.state(), Lab::Glyphs);

        harness.get_by_role_and_label(Role::ComboBox, "Lab").click();
        harness.run();
        expect_search_focused(&harness, "Glyphs");
        // Only the labs near the view are drawn; the list says how many it holds.
        let option = harness.get_by_role_and_label(Role::ListBoxOption, "Glyphs");
        let list = std::iter::successors(option.accesskit_node().parent(), AccessKitNode::parent)
            .find(|node| node.role() == Role::ListBox);
        assert_eq!(
            list.and_then(|list| list.size_of_set()),
            Some(Lab::ALL.len())
        );
    }

    fn sections(titles: &[(&str, u8, f32)]) -> Vec<PageSection> {
        titles
            .iter()
            .enumerate()
            .map(|(index, (title, level, top))| PageSection {
                id: format!("{index}:{title}"),
                title: (*title).to_owned(),
                level: *level,
                top: *top,
            })
            .collect()
    }

    // RC-LABS-1.6: the outline lists the sections the page drew, shows beside a wide page only
    // with two or more of them, and starts over when another lab opens.
    #[test]
    fn the_outline_follows_the_page_sections() {
        let mut outline = PageOutline::default();
        outline.open(Lab::Button);
        let drawn = sections(&[
            ("Variants", 1, 140.0),
            ("States", 1, 600.0),
            ("Inner", 2, 700.0),
        ]);
        assert!(outline.update(drawn.clone(), 100.0, 0.0, 900.0));
        assert!(!outline.update(drawn, 100.0, 0.0, 900.0));
        let labels: Vec<(&str, u8)> = outline
            .headings
            .iter()
            .map(|heading| (heading.label.as_str(), heading.level))
            .collect();
        assert_eq!(labels, [("Variants", 1), ("States", 1), ("Inner", 2)]);
        assert_eq!(outline.tops, [40.0, 500.0, 600.0]);
        assert!(outline.shows(1280.0));
        assert!(!outline.shows(900.0));

        assert!(outline.update(sections(&[("Only", 1, 140.0)]), 100.0, 0.0, 0.0));
        assert!(!outline.shows(1280.0));

        outline.current = Some("0:Only".to_owned());
        outline.open(Lab::Button);
        assert_eq!(outline.current.as_deref(), Some("0:Only"));
        outline.open(Lab::Link);
        assert_eq!(outline.headings, Vec::<OutlineHeading>::new());
        assert_eq!(outline.current, None);
    }

    // RC-LABS-1.6: a section records its title, in page order, one level deeper inside another.
    #[test]
    fn sections_record_their_titles_and_depth() {
        let ctx = egui::Context::default();
        let mut recorded = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            begin_page_sections(ui, Lab::Chat);
            crate::section::section(ui, "Outer", "", |ui| {
                crate::section::section(ui, "Inner", "", |_| {});
            });
            crate::section::section(ui, "Next", "", |_| {});
            recorded = take_page_sections(ui.ctx());
        });
        output.textures_delta.clear();
        let found: Vec<(&str, &str, u8)> = recorded
            .iter()
            .map(|section| (section.id.as_str(), section.title.as_str(), section.level))
            .collect();
        assert_eq!(
            found,
            [
                ("0:Outer", "Outer", 1),
                ("1:Inner", "Inner", 2),
                ("2:Next", "Next", 1)
            ]
        );
        assert!(recorded[0].top < recorded[1].top && recorded[1].top < recorded[2].top);
    }

    // RC-LABS-1.9, RC-FOCUS-1.3: a widget that takes focus as it is first drawn does not scroll the
    // page to itself.
    #[test]
    fn every_lab_opens_at_the_top_of_its_page() {
        use egui_kittest::Harness;

        /// `lab` and how far down its page opens, unless at the top.
        fn scrolled(lab: Lab) -> Option<(&'static str, f32)> {
            let mut harness = Harness::builder()
                .with_size(vec2(1280.0, 800.0))
                // Some samples hold bare egui controls, which have no name.
                .with_accessibility_check(false)
                .build_ui_state(
                    |ui, app: &mut Option<LabApp>| {
                        ui.ctx()
                            .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                        let options = Options { lab, ..read(&[]) };
                        let app = app.get_or_insert_with(|| LabApp::new(ui.ctx(), options));
                        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
                    },
                    None,
                );
            harness.run_steps(4);
            let offset = harness
                .state()
                .as_ref()
                .map_or(0.0, |app| app.outline.offset);
            // No sample of the chat lab opens with the keyboard in its composer.
            if lab == Lab::Chat {
                assert_eq!(harness.ctx.memory(egui::Memory::focused), None);
            }
            (offset != 0.0).then(|| (lab.id(), offset))
        }

        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let found = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for first in 0..threads {
                let part = Lab::ALL.iter().skip(first).step_by(threads);
                let found = &found;
                scope.spawn(move || {
                    let scrolled = part.filter_map(|&lab| scrolled(lab)).collect::<Vec<_>>();
                    found.lock().expect("no lab panics").extend(scrolled);
                });
            }
        });
        let scrolled = found.into_inner().expect("no lab panics");
        assert!(scrolled.is_empty(), "{scrolled:#?}");
    }

    /// The labs in a window `size` large, opened on `lab`.
    fn labs(lab: Lab, size: egui::Vec2) -> egui_kittest::Harness<'static, Option<LabApp>> {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(size)
            // Some samples hold bare egui controls, which have no name.
            .with_accessibility_check(false)
            .build_ui_state(
                move |ui, app: &mut Option<LabApp>| {
                    let options = Options { lab, ..read(&[]) };
                    let app = app.get_or_insert_with(|| LabApp::new(ui.ctx(), options));
                    eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
                },
                None,
            );
        harness.run_steps(4);
        harness
    }

    fn wheel(harness: &mut egui_kittest::Harness<'static, Option<LabApp>>, delta: egui::Vec2) {
        for _ in 0..10 {
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: delta / 10.0,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
        }
        harness.run_steps(20);
    }

    // RC-LABS-1.9: another lab opens at its top, however far the last one was read.
    #[test]
    fn picking_another_lab_opens_it_at_its_top() {
        use egui_kittest::kittest::Queryable as _;

        let mut harness = labs(Lab::Link, vec2(1280.0, 400.0));
        let title = |harness: &egui_kittest::Harness<'static, Option<LabApp>>, lab: Lab| {
            harness
                .get_all_by_label(lab.title())
                .map(|node| node.rect().top())
                .fold(f32::NEG_INFINITY, f32::max)
        };
        let top = title(&harness, Lab::Link);
        harness.hover_at(egui::pos2(700.0, 300.0));
        wheel(&mut harness, vec2(0.0, -300.0));
        assert!(
            harness
                .state()
                .as_ref()
                .is_some_and(|app| app.outline.offset > 100.0)
        );
        if let Some(app) = harness.state_mut() {
            app.options.lab = Lab::Button;
        }
        harness.run_steps(6);
        assert_eq!(title(&harness, Lab::Button), top);
    }

    // RC-LABS-1.10: in a narrow window a wide sample scrolls into view sideways, and the text
    // after it keeps to the window.
    #[test]
    fn a_narrow_page_reaches_its_wide_samples() {
        use egui::Role;
        use egui_kittest::kittest::{NodeT as _, Queryable as _};

        let mut harness = labs(Lab::Barcode, vec2(500.0, 800.0));
        let right = |harness: &egui_kittest::Harness<'static, Option<LabApp>>| {
            harness
                .query_all_by_role(Role::Image)
                .map(|node| node.rect().right())
                .fold(0.0, f32::max)
        };
        assert!(
            right(&harness) > 500.0,
            "no sample is wider than the window"
        );
        // The captions under the barcodes belong to the samples; the titles and notes do not.
        for text in [
            "Formats",
            "Each format with and without its human-readable value.",
            "Module width, height and quiet zone",
            "One-point modules, a short symbol, and a wider quiet zone than the format needs.",
            "Names and invalid values",
            "A caller's name, then a wrong check digit, a character Code 128 cannot hold and a length UPC-A does not take.",
        ] {
            let right = harness
                .query_all_by_role(Role::Label)
                .filter(|label| label.accesskit_node().value().as_deref() == Some(text))
                .map(|label| label.rect().right())
                .reduce(f32::max);
            assert!(
                right.is_some_and(|right| right <= 500.0),
                "{text}: {right:?}"
            );
        }
        harness.hover_at(egui::pos2(250.0, 400.0));
        wheel(&mut harness, vec2(-900.0, 0.0));
        assert!(right(&harness) <= 500.0, "{}", right(&harness));
    }

    // RC-LABS-1.6: `--outline off` hides the outline, which shows without it.
    #[test]
    fn reads_whether_the_outline_shows() {
        assert!(read(&["tabs"]).outline);
        assert!(!read(&["tabs", "--outline", "off"]).outline);
        assert!(read(&["tabs", "--outline", "on"]).outline);
    }

    // RC-LABS-1.5: `--parity` names a case of the pixel comparison; an unknown one is ignored.
    #[test]
    fn reads_a_parity_case() {
        assert_eq!(read(&["--parity", "tabs"]).parity, Some("tabs"));
        assert_eq!(read(&["--parity", "no-such-case"]).parity, None);
    }
}
