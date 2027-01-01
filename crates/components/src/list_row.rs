//! List row: a list of rows with one tab stop, and the row text they share with the list view
//! (`specs/LIST-ROW.md`).

use std::borrow::Cow;

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, CursorIcon, Galley, Id, IdSalt, Painter, Pos2, Rect, Response, Role,
    Sense, Stroke, StrokeKind, TextureId, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::memory;
use crate::{
    Glyph, Tone,
    common::{focus_visible, forward_setters, paint_focus_inset, setters},
    fit::{Arrows, Step, hold_arrows, nearest_remaining, one_line, step_pressed, step_target},
};

/// A row's chrome (`data-variant`, RC-LIST-ROW-2.10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RowVariant {
    /// A plain row. The default.
    #[default]
    Default,
    /// A bordered row with rounded corners.
    Outline,
    /// A row on the muted fill.
    Muted,
}

/// What a row's leading media is (`data-variant` on the leading slot, RC-LIST-ROW-2.12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LeadingVariant {
    /// The media as given. The default.
    #[default]
    Default,
    /// A small glyph in a framed 32 pixel square.
    Icon,
    /// A cropped square thumbnail sized with the row.
    Image,
}

/// Decorative media drawn before a row's text, hidden from assistive technology.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leading {
    /// A glyph.
    Glyph(Glyph),
    /// A picture, cropped to a square.
    Image(TextureId),
}

/// A list's pending state (`loadingState`, RC-LIST-ROW-1.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListLoading {
    /// The rows are loading.
    Loading,
    /// More rows are loading after the ones shown.
    LoadingMore,
}

/// The text of a row: leading media or a glyph, a title and a meta line (RC-LIST-ROW-2.4). Draw
/// it alone with [`ListRowContent::show`] inside a widget that is itself the link or button
/// (RC-LIST-ROW-2.2).
#[must_use = "show it with `content.show(ui)`"]
#[derive(Clone, Debug)]
pub struct ListRowContent<'a> {
    title: Cow<'a, str>,
    meta: Cow<'a, str>,
    spoken_meta: Option<Cow<'a, str>>,
    glyph: Option<Glyph>,
    leading: Option<Leading>,
    leading_variant: LeadingVariant,
    size: Size,
    tone: Tone,
}

/// The laid out row text.
pub(crate) struct ContentLayout {
    title: Arc<Galley>,
    meta: Option<Arc<Galley>>,
    lead: Option<(Lead, Vec2)>,
    pub(crate) size: Vec2,
}

/// What the leading place holds once laid out.
#[derive(Clone, Copy)]
enum Lead {
    Glyph(Glyph),
    Framed(Glyph),
    Image(TextureId),
}

impl<'a> ListRowContent<'a> {
    /// Row text titled `title`, owned or borrowed.
    pub fn new(title: impl Into<Cow<'a, str>>) -> Self {
        Self {
            title: title.into(),
            meta: Cow::Borrowed(""),
            spoken_meta: None,
            glyph: None,
            leading: None,
            leading_variant: LeadingVariant::Default,
            size: Size::Md,
            tone: Tone::Neutral,
        }
    }

    setters! {
        /// The muted line under the title; an empty one draws nothing.
        meta(meta: impl Into<Cow<'a, str>>) = meta.into();
        /// What assistive technology reads for the meta line in place of its drawn text, as a count
        /// drawn as digits is read as words (RC-LIST-ROW-2.4).
        spoken_meta(spoken: impl Into<Cow<'a, str>>) = Some(spoken.into());
        /// A glyph beside both lines, sized to the text; it takes precedence over `leading`
        /// (RC-LIST-ROW-2.4).
        glyph(glyph: Glyph) = Some(glyph);
        /// Decorative media before the text.
        leading(leading: Leading) = Some(leading);
        /// How the leading media is framed (RC-LIST-ROW-2.12).
        leading_variant(variant: LeadingVariant) = variant;
        /// `Xs`, `Sm` or `Md` (the default): the text size (RC-LIST-ROW-2.10).
        size(size: Size) = match size {
            Size::Lg => Size::Md,
            other @ (Size::Xs | Size::Sm | Size::Md) => other,
        };
        /// `Danger` draws the meta line in the danger color (RC-LIST-ROW-2.7).
        tone(tone: Tone) = tone;
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    /// The accessible name: the title and the meta line.
    pub(crate) fn name(&self) -> String {
        let meta = self.spoken_meta.as_deref().unwrap_or(&self.meta);
        if meta.is_empty() {
            self.title.to_string()
        } else {
            format!("{}, {meta}", self.title)
        }
    }

    /// Lays the text out in `width`, with `color` for the title.
    pub(crate) fn layout(&self, ui: &Ui, width: f32, color: Color32) -> ContentLayout {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let title_size = match self.size {
            Size::Xs => tokens.font_size_xs,
            Size::Sm => tokens.font_size_sm,
            // `.ui-list-row { font: inherit }`: the page's text.
            Size::Md | Size::Lg => tokens.font_size,
        };
        let lead = self.lead().map(|lead| {
            let side = match lead {
                // A glyph sized to the text (the Label icon).
                Lead::Glyph(_) => self.size.icon_size(tokens),
                // .ui-list-row-content__leading[data-variant='icon'] { width: 32px; height: 32px }
                Lead::Framed(_) => 32.0,
                // [data-variant='image'] { 40px }, 32px in sm rows, 24px in xs rows
                Lead::Image(_) => match self.size {
                    Size::Xs => 24.0,
                    Size::Sm => 32.0,
                    Size::Md | Size::Lg => 40.0,
                },
            };
            (lead, Vec2::splat(side))
        });
        // .ui-list-row-content { gap: 8px }
        let text_width = (width - lead.map_or(0.0, |(_, side)| side.x + 8.0)).max(0.0);
        let (title, _) = one_line(
            ui,
            &self.title,
            theme.font(title_size, Weight::Strong),
            color,
            text_width,
        );
        let meta_color = if self.tone == Tone::Danger {
            tokens.danger.color()
        } else {
            theme.muted()
        };
        let meta = (!self.meta.is_empty()).then(|| {
            one_line(
                ui,
                &self.meta,
                theme.font(tokens.font_size_sm, Weight::Regular),
                meta_color,
                text_width,
            )
            .0
        });
        let text_height = title.size().y + meta.as_ref().map_or(0.0, |meta| meta.size().y);
        let text_width_used = title
            .size()
            .x
            .max(meta.as_ref().map_or(0.0, |meta| meta.size().x));
        let lead_width = lead.map_or(0.0, |(_, side)| side.x + 8.0);
        let height = text_height.max(lead.map_or(0.0, |(_, side)| side.y));
        ContentLayout {
            title,
            meta,
            lead,
            size: vec2(lead_width + text_width_used, height),
        }
    }

    fn lead(&self) -> Option<Lead> {
        if let Some(glyph) = self.glyph {
            return Some(Lead::Glyph(glyph));
        }
        match (self.leading?, self.leading_variant) {
            (Leading::Glyph(glyph), LeadingVariant::Icon) => Some(Lead::Framed(glyph)),
            (Leading::Glyph(glyph), _) => Some(Lead::Glyph(glyph)),
            (Leading::Image(texture), _) => Some(Lead::Image(texture)),
        }
    }

    /// Paints laid out text with its left edge at `left`, centred on `center_y`.
    pub(crate) fn paint(
        layout: &ContentLayout,
        painter: &Painter,
        left: f32,
        center_y: f32,
        color: Color32,
        theme: &Theme,
    ) {
        let tokens = theme.tokens;
        let mut x = left;
        if let Some((lead, side)) = layout.lead {
            let rect = Rect::from_min_size(pos2(x, center_y - side.y / 2.0), side);
            match lead {
                Lead::Glyph(glyph) => glyph.paint(painter, rect, color),
                Lead::Framed(glyph) => {
                    painter.rect(
                        rect,
                        rusty_theme::radius(tokens.radius),
                        theme.surface(),
                        Stroke::new(1.0, theme.border()),
                        StrokeKind::Inside,
                    );
                    let inner = Rect::from_center_size(
                        rect.center(),
                        Vec2::splat(Size::Sm.icon_size(tokens)),
                    );
                    glyph.paint(painter, inner, color);
                }
                Lead::Image(texture) => {
                    let corner = rusty_theme::radius(tokens.radius);
                    painter.add(
                        egui::epaint::RectShape::filled(rect, corner, Color32::WHITE)
                            .with_texture(texture, square_crop(painter, texture)),
                    );
                }
            }
            x += side.x + 8.0;
        }
        let text_height =
            layout.title.size().y + layout.meta.as_ref().map_or(0.0, |meta| meta.size().y);
        let mut y = center_y - text_height / 2.0;
        painter.galley(pos2(x, y), layout.title.clone(), color);
        y += layout.title.size().y;
        if let Some(meta) = &layout.meta {
            painter.galley(pos2(x, y), meta.clone(), color);
        }
    }

    /// Draws the text alone, taking the available width, with no control (RC-LIST-ROW-2.2).
    pub fn show(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let color = theme.text();
        let layout = self.layout(ui, ui.available_width(), color);
        let (rect, response) = ui.allocate_exact_size(layout.size, Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, self.name())
        });
        if ui.is_rect_visible(rect) {
            Self::paint(
                &layout,
                ui.painter(),
                rect.left(),
                rect.center().y,
                color,
                &theme,
            );
        }
        response
    }
}

/// A short text at the end of a [`ListRow`], in a column that lines up with the same one of the
/// other rows (RC-LIST-ROW-2.15).
#[derive(Clone, Debug)]
pub struct ListColumn<'a> {
    text: Cow<'a, str>,
    width: f32,
    end: bool,
}

impl<'a> ListColumn<'a> {
    /// A column `width` wide that reads `text`, which an ellipsis cuts where it does not fit. An
    /// empty text keeps the room.
    pub fn new(text: impl Into<Cow<'a, str>>, width: f32) -> Self {
        Self {
            text: text.into(),
            width: if width.is_finite() {
                width.max(0.0)
            } else {
                0.0
            },
            end: false,
        }
    }

    /// Lines the text up with the end of the column, as numbers are.
    #[must_use]
    pub fn align_end(mut self, end: bool) -> Self {
        self.end = end;
        self
    }
}

/// `.ui-list-row { column-gap: 8px }`, between the title and the columns.
const COLUMN_GAP: f32 = 8.0;

/// One row of a [`List`] (RC-LIST-ROW-2): a primary control holding the row text, and trailing
/// controls beside it. With [`ListRow::url`] the primary control is a link, with
/// [`ListRow::action`] a button, and otherwise a focusable read-only body (RC-LIST-ROW-2.1).
#[must_use = "add it with `list.row(row)`"]
#[derive(Clone, Debug)]
pub struct ListRow<'a> {
    key: String,
    content: ListRowContent<'a>,
    url: Option<String>,
    action: bool,
    current: bool,
    enabled: bool,
    dimmed: bool,
    variant: RowVariant,
    header: String,
    footer: String,
    columns: Vec<ListColumn<'a>>,
}

/// What a row's primary control is (`data-kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Link,
    Action,
    Static,
}

impl<'a> ListRow<'a> {
    /// A read-only row keyed by `key` (unique in its list), titled `title`.
    pub fn new(key: impl Into<String>, title: impl Into<Cow<'a, str>>) -> Self {
        Self {
            key: key.into(),
            content: ListRowContent::new(title),
            url: None,
            action: false,
            current: false,
            enabled: true,
            dimmed: false,
            variant: RowVariant::Default,
            header: String::new(),
            footer: String::new(),
            columns: Vec::new(),
        }
    }

    forward_setters! {
        content:
        /// The muted line under the title.
        meta(meta: impl Into<Cow<'a, str>>);
        /// A glyph beside the title and meta (RC-LIST-ROW-2.4).
        glyph(glyph: Glyph);
        /// Decorative media before the text.
        leading(leading: Leading);
        /// How the leading media is framed (RC-LIST-ROW-2.12).
        leading_variant(variant: LeadingVariant);
        /// `Danger` for semantic emphasis, such as an overdue item (RC-LIST-ROW-2.7).
        tone(tone: Tone);
        /// `Xs`, `Sm` or `Md` (the default): padding and text size (RC-LIST-ROW-2.10).
        size(size: Size);
    }

    /// Makes the primary control a link to `url` (RC-LIST-ROW-2.1).
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Makes the primary control a button the list reports pressed (RC-LIST-ROW-2.1).
    pub fn action(mut self) -> Self {
        self.action = true;
        self
    }

    setters! {
        /// Marks the current row (RC-LIST-ROW-2.5).
        current(current: bool) = current;
        /// Disables the row (RC-LIST-ROW-2.6).
        enabled(enabled: bool) = enabled;
        /// Greys the title of a row that still works, for what is there but out of sight
        /// (RC-LIST-ROW-2.14).
        dimmed(dimmed: bool) = dimmed;
    }

    /// The row's chrome (RC-LIST-ROW-2.10).
    pub fn variant(mut self, variant: RowVariant) -> Self {
        self.variant = variant;
        self
    }

    setters! {
        /// A muted line before the primary control, across the row (RC-LIST-ROW-2.11).
        header(header: impl Into<String>) = header.into();
        /// A muted line after the trailing controls, across the row (RC-LIST-ROW-2.11).
        footer(footer: impl Into<String>) = footer.into();
    }

    /// Short muted texts at the end of the primary control, each in a column of its own width, such
    /// as a kind and a size (RC-LIST-ROW-2.15). They are part of the control: a press on one
    /// presses the row, and its name has them after the title.
    pub fn columns(mut self, columns: impl IntoIterator<Item = ListColumn<'a>>) -> Self {
        self.columns = columns.into_iter().collect();
        self
    }

    /// The room the columns take at the end of the primary control.
    fn columns_width(&self) -> f32 {
        self.columns.iter().map(|c| c.width + COLUMN_GAP).sum()
    }

    /// The accessible name: the title, the meta line and the columns that say something.
    fn name(&self) -> String {
        let mut name = self.content.name();
        for column in self.columns.iter().filter(|column| !column.text.is_empty()) {
            name.push_str(", ");
            name.push_str(&column.text);
        }
        name
    }

    /// Paints the columns up to `right`, centred on `center_y`.
    fn paint_columns(&self, ui: &Ui, right: f32, center_y: f32, theme: &Theme) {
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let mut left = right - self.columns_width();
        for column in &self.columns {
            left += COLUMN_GAP;
            let (galley, _) = one_line(ui, &column.text, font.clone(), theme.muted(), column.width);
            let size = galley.size();
            let x = if column.end {
                left + column.width - size.x
            } else {
                left
            };
            ui.painter()
                .galley(pos2(x, center_y - size.y / 2.0), galley, theme.muted());
            left += column.width;
        }
    }

    fn kind(&self) -> Kind {
        if self.url.is_some() {
            Kind::Link
        } else if self.action {
            Kind::Action
        } else {
            Kind::Static
        }
    }
}

/// What a list reported this frame.
#[derive(Debug)]
pub struct ListResponse<R> {
    /// The whole list.
    pub response: Response,
    /// What the content closure returned.
    pub inner: R,
    /// The key of the action row pressed, or of the link row followed.
    pub pressed: Option<String>,
    /// The key of the link row middle-clicked (`onAuxPress`).
    pub aux_pressed: Option<String>,
    /// Arrow Up was pressed on the first row (`onNavigatePastStart`, RC-LIST-ROW-1.4).
    pub navigated_past_start: bool,
}

/// What the list remembers between frames: its tab stop, and the rows and focus of last frame.
#[derive(Clone, Debug, Default)]
struct ListMemory {
    stop: Option<String>,
    keys: Vec<String>,
    focused: Option<String>,
}

/// A row drawn this frame.
struct Drawn {
    key: String,
    id: Id,
    enabled: bool,
}

/// Adds rows to a [`List`].
pub struct ListUi<'a> {
    ui: &'a mut Ui,
    id: Id,
    divided: bool,
    stop: Option<String>,
    drawn: Vec<Drawn>,
    step: Option<(usize, Step)>,
    pressed: Option<String>,
    aux_pressed: Option<String>,
    past_start: bool,
    focused: Option<String>,
    after_row: bool,
}

impl ListUi<'_> {
    /// Adds a row with no other controls; returns its primary control.
    pub fn row(&mut self, row: ListRow<'_>) -> Response {
        self.row_with(row, |_| ()).0
    }

    /// Adds a row with `trailing` controls after its primary control, as its sibling
    /// (RC-LIST-ROW-2.2); returns the primary control and what `trailing` returned.
    pub fn row_with<R>(
        &mut self,
        row: ListRow<'_>,
        trailing: impl FnOnce(&mut Ui) -> R,
    ) -> (Response, R) {
        let ((), response, inner) = self.row_between(row, |_| (), trailing);
        (response, inner)
    }

    /// Adds a row with `leading` controls before its primary control and `trailing` ones after it,
    /// as its siblings (RC-LIST-ROW-2.13); returns what `leading` returned, the primary control and
    /// what `trailing` returned. Decorative media goes in [`ListRow::leading`] instead.
    ///
    /// # Panics
    ///
    /// Never: the row calls `leading` and `trailing` exactly once.
    #[expect(
        clippy::expect_used,
        reason = "row_dyn calls the leading and the trailing closure exactly once"
    )]
    pub fn row_between<L, T>(
        &mut self,
        row: ListRow<'_>,
        leading: impl FnOnce(&mut Ui) -> L,
        trailing: impl FnOnce(&mut Ui) -> T,
    ) -> (L, Response, T) {
        let (mut leading, mut before) = (Some(leading), None);
        let (mut trailing, mut after) = (Some(trailing), None);
        let response = self.row_dyn(
            row,
            &mut |ui| before = leading.take().map(|draw| draw(ui)),
            &mut |ui| after = trailing.take().map(|draw| draw(ui)),
        );
        (
            before.expect("a row draws its leading controls once"),
            response,
            after.expect("a row draws its trailing controls once"),
        )
    }

    /// Tells assistive technology a row's header or footer, a text painted at `at`
    /// (RC-LIST-ROW-2.11).
    fn tell_line(&self, id: Id, at: Pos2, galley: &Galley, text: &str) {
        let rect = Rect::from_min_size(at, galley.size());
        let line = self.ui.interact(rect, id, Sense::hover());
        crate::common::access::widget_info(&line, &|| WidgetInfo::labeled(Role::Label, true, text));
    }

    /// Draws the controls at one side of a row's primary control into `rect` and keeps the width
    /// they took, `known` until now, for the next layout.
    fn side(&mut self, key: Id, rect: Rect, known: f32, controls: &mut dyn FnMut(&mut Ui)) {
        let mut ui = self.ui.new_child(
            crate::common::keyed(self.ui, key)
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        ui.spacing_mut().item_spacing.x = 4.0;
        controls(&mut ui);
        let used = ui.min_rect().width();
        let measured = if used > 0.5 { used } else { 0.0 };
        crate::common::keep_size(self.ui, key, known, measured, "a list row's controls");
    }

    /// Reports a press of an enabled row's primary control, and follows a link row's address.
    fn report_press(&mut self, row: &ListRow<'_>, kind: Kind, response: &Response) {
        if response.clicked() {
            match kind {
                Kind::Link => {
                    if let Some(url) = &row.url {
                        crate::common::press::follow(self.ui, url);
                    }
                    self.pressed = Some(row.key.clone());
                }
                Kind::Action => self.pressed = Some(row.key.clone()),
                Kind::Static => {}
            }
        }
        if kind == Kind::Link && response.middle_clicked() {
            if let Some(url) = &row.url {
                crate::common::press::open_link(self.ui.ctx(), url, true);
            }
            self.aux_pressed = Some(row.key.clone());
        }
    }

    /// [`ListUi::row_between`]'s body, compiled once for every caller's controls.
    fn row_dyn(
        &mut self,
        row: ListRow<'_>,
        leading: &mut dyn FnMut(&mut Ui),
        trailing: &mut dyn FnMut(&mut Ui),
    ) -> Response {
        let index = self.drawn.len();
        let theme = Theme::of(self.ui);
        let tokens = theme.tokens;
        let row_id = self.id.with(("row", &row.key));
        let primary_id = row_id.with("primary");
        let kind = row.kind();
        let enabled = row.enabled && self.ui.is_enabled();
        let is_stop = enabled && self.stop.as_deref() == Some(row.key.as_str());
        // .ui-list[data-divided] > .ui-list-row + .ui-list-row { border-top: 1px }
        if self.divided && self.after_row {
            let y = self.ui.cursor().min.y;
            let rect = self.ui.available_rect_before_wrap();
            self.ui
                .painter()
                .hline(rect.x_range(), y + 0.5, Stroke::new(1.0, theme.border()));
            self.ui.add_space(1.0);
        }
        let outer_top = self.ui.cursor().min.y;
        let width = self.ui.available_width();
        let chrome = row.variant != RowVariant::Default;
        // Variant rows carry a 1px border (outline) inside their rounded box.
        let inset = if chrome { 1.0 } else { 0.0 };
        let (min_height, pad_y, pad_x) = match row.content.size {
            // .ui-list-row[data-size='xs'] > .ui-list-row__primary { min-height: 24px; padding: 0 6px }
            Size::Xs => (24.0, 0.0, 6.0),
            // [data-size='sm'] { min-height: 32px; padding: 2px 8px }
            Size::Sm => (32.0, 2.0, 8.0),
            // .ui-list-row__primary { min-height: 40px; padding: 4px 8px }
            Size::Md | Size::Lg => (40.0, 4.0, 8.0),
        };
        let header_font = theme.font(tokens.font_size_sm, Weight::Regular);
        // The variant's fill goes under the controls, which draw before it is sized.
        let chrome_shape = self.ui.painter().add(egui::Shape::Noop);
        let mut cursor_y = outer_top + inset;
        let mut row_shapes = Vec::new();
        // .ui-list-row__header { padding-inline: 8px; padding-block-start: 4px }
        if !row.header.is_empty() {
            let (galley, _) = one_line(
                self.ui,
                &row.header,
                header_font.clone(),
                theme.muted(),
                width - 16.0,
            );
            cursor_y += 4.0;
            let at = pos2(self.ui.cursor().min.x + 8.0, cursor_y);
            self.tell_line(row_id.with("header"), at, &galley, &row.header);
            row_shapes.push((at, galley.clone()));
            cursor_y += galley.size().y + 4.0;
        }
        // The controls take last frame's width; the primary control takes the rest.
        let lead_key = row_id.with("lead");
        let lead_width: f32 = memory::load(self.ui.ctx(), lead_key).unwrap_or(0.0);
        let trail_key = row_id.with("trail");
        let trail_width: f32 = memory::load(self.ui.ctx(), trail_key).unwrap_or(0.0);
        let left = self.ui.cursor().min.x + inset;
        let right = left + width - 2.0 * inset;
        // .ui-list-row__leading-controls { padding-inline-start: 8px }, then the row's 8px gap.
        let lead_left = left + 8.0;
        let primary_left = if lead_width > 0.0 {
            lead_left + lead_width + 8.0
        } else {
            left
        };
        // .ui-list-row { gap: 4px 8px } .ui-list-row__trailing { padding-inline-end: 8px }
        let trail_room = if trail_width > 0.0 {
            trail_width + 8.0 + 8.0
        } else {
            0.0
        };
        let primary_width = (right - primary_left - trail_room).max(0.0);
        let color = match (enabled, row.dimmed) {
            (true, false) => theme.text(),
            (true, true) => theme.disabled(theme.text()),
            (false, _) => theme.muted(),
        };
        let layout = row.content.layout(
            self.ui,
            primary_width - 2.0 * pad_x - row.columns_width(),
            color,
        );
        let primary_height = (layout.size.y + 2.0 * pad_y).max(min_height);
        let primary_rect = Rect::from_min_size(
            pos2(primary_left, cursor_y),
            vec2(primary_width, primary_height),
        );
        // Leading controls, before the primary control in reading and tab order too.
        let lead_rect =
            Rect::from_min_size(pos2(lead_left, cursor_y), vec2(lead_width, primary_height));
        self.side(lead_key, lead_rect, lead_width, leading);
        let sense = match (enabled, kind) {
            (false, _) => Sense::hover(),
            (true, _) if is_stop => Sense::click(),
            (true, _) => Sense::CLICK,
        };
        let response =
            crate::common::press::once(self.ui.interact(primary_rect, primary_id, sense));
        crate::common::access::widget_info(&response, &|| {
            let name = row.name();
            let role = match kind {
                Kind::Link if enabled => Role::Link,
                Kind::Action => Role::Button,
                Kind::Link | Kind::Static => Role::ListItem,
            };
            WidgetInfo::labeled(role, enabled, name)
        });
        if row.current {
            crate::common::access::accesskit_node(self.ui.ctx(), response.id, &mut |node| {
                node.set_aria_current(egui::accesskit::AriaCurrent::True);
            });
        }
        if enabled && kind != Kind::Static {
            response.clone().on_hover_cursor(CursorIcon::PointingHand);
        }
        // Trailing controls, after the primary control.
        let trail_rect = Rect::from_min_max(
            pos2(primary_rect.right() + 8.0, cursor_y),
            pos2(right - 8.0, cursor_y + primary_height),
        );
        self.side(trail_key, trail_rect, trail_width, trailing);
        let side_focused = self
            .ui
            .ctx()
            .memory(egui::Memory::focused)
            .is_some_and(|focused| {
                focused != primary_id
                    && self.ui.ctx().read_response(focused).is_some_and(|other| {
                        let at = other.rect.center();
                        lead_rect.contains(at) || trail_rect.contains(at)
                    })
            });
        cursor_y += primary_height;
        // .ui-list-row__footer { padding-block-end: 4px }
        if !row.footer.is_empty() {
            let (galley, _) = one_line(
                self.ui,
                &row.footer,
                header_font,
                theme.muted(),
                width - 16.0,
            );
            let at = pos2(left + 8.0, cursor_y);
            self.tell_line(row_id.with("footer"), at, &galley, &row.footer);
            row_shapes.push((at, galley.clone()));
            cursor_y += galley.size().y + 4.0;
        }
        let outer = Rect::from_min_max(
            pos2(left - inset, outer_top),
            pos2(right + inset, cursor_y + inset),
        );
        self.ui.allocate_rect(outer, Sense::hover());
        if self.ui.is_rect_visible(outer) {
            let painter = self.ui.painter();
            let corner = rusty_theme::radius(tokens.radius);
            let frame = match row.variant {
                RowVariant::Default => None,
                RowVariant::Outline => Some(egui::epaint::RectShape::stroke(
                    outer,
                    corner,
                    Stroke::new(1.0, theme.border()),
                    StrokeKind::Inside,
                )),
                RowVariant::Muted => Some(egui::epaint::RectShape::filled(
                    outer,
                    corner,
                    Theme::mix(theme.surface(), theme.text(), tokens.tint_subtle),
                )),
            };
            if let Some(frame) = frame {
                painter.set(chrome_shape, frame);
            }
            paint_primary(painter, primary_rect, &response, &row, enabled, &theme);
            ListRowContent::paint(
                &layout,
                painter,
                primary_rect.left() + pad_x,
                primary_rect.center().y,
                color,
                &theme,
            );
            row.paint_columns(
                self.ui,
                primary_rect.right() - pad_x,
                primary_rect.center().y,
                &theme,
            );
            for (pos, galley) in row_shapes {
                painter.galley(pos, galley, theme.muted());
            }
        }
        // Reports and keys.
        if enabled {
            self.report_press(&row, kind, &response);
        }
        // A press or a focus request on another row makes it the tab stop and focuses it.
        let asked = crate::common::access::asked_focus(self.ui, primary_id);
        if enabled && !is_stop && (asked || response.clicked()) {
            self.ui
                .memory_mut(|memory| memory.request_focus(primary_id));
            self.stop = Some(row.key.clone());
            self.focused = Some(row.key.clone());
            self.ui.ctx().request_repaint();
        }
        if response.has_focus() {
            hold_arrows(self.ui, &response);
            if let Some(step) = step_pressed(self.ui, Arrows::Vertical, false) {
                self.step = Some((index, step));
            }
            self.focused = Some(row.key.clone());
        } else if side_focused && enabled {
            self.focused = Some(row.key.clone());
        }
        self.after_row = true;
        self.drawn.push(Drawn {
            key: row.key,
            id: primary_id,
            enabled,
        });
        response
    }

    /// Adds a decorative rule between rows (RC-LIST-ROW-1.8).
    pub fn separator(&mut self) {
        self.after_row = false;
        let theme = Theme::of(self.ui);
        // .ui-list__separator { height: 1px; margin-block: 4px }
        let (rect, _) = self
            .ui
            .allocate_exact_size(vec2(self.ui.available_width(), 9.0), Sense::hover());
        self.ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, theme.border()),
        );
    }

    /// The `Ui` the rows go into, for content between them.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }
}

fn paint_primary(
    painter: &Painter,
    rect: Rect,
    response: &Response,
    row: &ListRow,
    enabled: bool,
    theme: &Theme,
) {
    let corner: CornerRadius = rusty_theme::radius(theme.tokens.radius);
    let interactive = enabled && row.kind() != Kind::Static;
    let fill = if row.current {
        Some(theme.selected())
    } else if interactive && response.is_pointer_button_down_on() {
        Some(theme.pressed())
    } else if enabled && response.hovered() {
        Some(theme.hover())
    } else {
        None
    };
    if let Some(fill) = fill {
        painter.rect_filled(rect, corner, fill);
    }
    if focus_visible(response) {
        paint_focus_inset(painter, rect, corner, theme);
    }
}

/// A list of rows (`ui-list`, RC-LIST-ROW-1): one tab stop, the arrow keys moving between rows.
#[must_use = "show it with `list.show(ui, |list| ..)`"]
pub struct List {
    id_salt: IdSalt,
    label: String,
    divided: bool,
    loading: Option<ListLoading>,
}

impl List {
    /// A list keyed by `id_salt`, unique among its siblings.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: String::new(),
            divided: false,
            loading: None,
        }
    }

    setters! {
        /// The list's accessible name.
        label(label: impl Into<String>) = label.into();
        /// Draws dividers between rows (RC-LIST-ROW-1.6).
        divided(divided: bool) = divided;
        /// Marks the list busy while rows load (RC-LIST-ROW-1.6).
        loading(loading: Option<ListLoading>) = loading;
    }

    /// Moves focus to the first enabled row of the list keyed by `id_salt` in `ui`
    /// (`focusFirst`, RC-LIST-ROW-1.4); it lands when the list draws next.
    pub fn focus_first(ui: &Ui, id_salt: impl std::hash::Hash + std::fmt::Debug) {
        let id = ui.make_persistent_id(IdSalt::new(id_salt));
        memory::store(ui.ctx(), id.with("focus first"), true);
        ui.ctx().request_repaint();
    }

    /// Shows the list; `content` adds its rows.
    ///
    /// # Panics
    ///
    /// Never: the list calls `content` exactly once.
    #[expect(
        clippy::expect_used,
        reason = "show_dyn calls the content closure exactly once"
    )]
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut ListUi<'_>) -> R,
    ) -> ListResponse<R> {
        let (mut content, mut inner) = (Some(content), None);
        let response = self.show_dyn(ui, &mut |list| inner = content.take().map(|add| add(list)));
        ListResponse {
            response: response.response,
            inner: inner.expect("a list adds its rows once"),
            pressed: response.pressed,
            aux_pressed: response.aux_pressed,
            navigated_past_start: response.navigated_past_start,
        }
    }

    /// [`List::show`]'s body, compiled once for every caller's `content`.
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut ListUi<'_>)) -> ListResponse<()> {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, content))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut ListUi<'_>),
    ) -> ListResponse<()> {
        let id = ui.make_persistent_id(self.id_salt);
        let memory: ListMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let focus_first: bool = ui
            .data_mut(|data| data.remove_temp::<bool>(id.with("focus first")))
            .unwrap_or(false);
        let busy = self.loading.is_some();
        let inner = ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(id)
                .layout(egui::Layout::top_down_justified(egui::Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut list = ListUi {
                    ui,
                    id,
                    divided: self.divided,
                    stop: memory.stop.clone(),
                    drawn: Vec::new(),
                    step: None,
                    pressed: None,
                    aux_pressed: None,
                    past_start: false,
                    focused: None,
                    after_row: false,
                };
                // Rows added for the first time draw against a provisional stop: the first row.
                if list.stop.is_none() {
                    list.stop = memory.keys.first().cloned();
                }
                content(&mut list);
                let ListUi {
                    drawn,
                    step,
                    pressed,
                    aux_pressed,
                    mut past_start,
                    focused,
                    stop,
                    ..
                } = list;
                let mut next = ListMemory {
                    stop,
                    keys: drawn.iter().map(|row| row.key.clone()).collect(),
                    focused: focused.clone(),
                };
                let mut focus_to: Option<usize> = None;
                if let Some((from, step)) = step {
                    match step_target(step, from, drawn.len(), |index| {
                        drawn.get(index).is_some_and(|row| row.enabled)
                    }) {
                        Some(target) => focus_to = Some(target),
                        None => past_start |= matches!(step, Step::Previous),
                    }
                    if matches!(step, Step::Previous)
                        && drawn.iter().take(from).all(|row| !row.enabled)
                    {
                        past_start = true;
                    }
                }
                if focus_first {
                    focus_to = drawn.iter().position(|row| row.enabled);
                }
                // Focus recovery: the focused row went away while focus was in the list
                // (RC-LIST-ROW-1.5).
                let window_focused = ui.input(|input| input.focused);
                if focus_to.is_none()
                    && focused.is_none()
                    && window_focused
                    && let Some(lost) = &memory.focused
                    && !next.keys.contains(lost)
                    && ui.ctx().memory(|memory| {
                        memory
                            .focused()
                            .is_none_or(|focused| focused == id.with(("row", lost)).with("primary"))
                    })
                {
                    focus_to = nearest_remaining(&memory.keys, lost, &next.keys, |index| {
                        drawn.get(index).is_some_and(|row| row.enabled)
                    });
                }
                if let Some(row) = focus_to.and_then(|target| drawn.get(target)) {
                    ui.memory_mut(|memory| memory.request_focus(row.id));
                    next.stop = Some(row.key.clone());
                    next.focused = Some(row.key.clone());
                    ui.ctx().request_repaint();
                } else if let Some(key) = &focused {
                    next.stop = Some(key.clone());
                }
                // A stop on a disabled or removed row moves to a neighbouring enabled row
                // (RC-LIST-ROW-1.2).
                let stop_usable = next
                    .stop
                    .as_ref()
                    .is_some_and(|stop| drawn.iter().any(|row| row.enabled && &row.key == stop));
                if !stop_usable {
                    let fallback = next
                        .stop
                        .as_ref()
                        .and_then(|stop| {
                            nearest_remaining(&memory.keys, stop, &next.keys, |index| {
                                drawn.get(index).is_some_and(|row| row.enabled)
                            })
                        })
                        .or_else(|| drawn.iter().position(|row| row.enabled));
                    next.stop = fallback
                        .and_then(|index| drawn.get(index))
                        .map(|row| row.key.clone());
                    // With no enabled row there is no stop to find, now or next frame.
                    if next.stop != memory.stop {
                        ui.ctx().request_repaint();
                    }
                }
                if !window_focused {
                    next.focused = None;
                }
                memory::store(ui.ctx(), id, next);
                ((), pressed, aux_pressed, past_start)
            },
        );
        let (inner_value, pressed, aux_pressed, navigated_past_start) = inner.inner;
        let response = inner.response;
        // `.ui-list[aria-busy='true'] { cursor: progress }`, over what its rows ask for.
        if busy && ui.rect_contains_pointer(response.rect) {
            ui.ctx().set_cursor_icon(CursorIcon::Progress);
        }
        let label = self.label;
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(Role::List);
            if !label.is_empty() {
                node.set_label(label.as_str());
            }
            if busy {
                node.set_busy();
            }
        });
        ListResponse {
            response,
            inner: inner_value,
            pressed,
            aux_pressed,
            navigated_past_start,
        }
    }
}

/// The middle square of `texture`, as `object-fit: cover` shows a picture in a square: the
/// whole texture when its size is unknown.
fn square_crop(painter: &Painter, texture: TextureId) -> Rect {
    let resolution = painter
        .ctx()
        .tex_manager()
        .read()
        .meta(texture)
        .map(|meta| meta.resolution);
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    let Some([width, height]) = resolution else {
        return whole;
    };
    let (width, height) = (width as f32, height as f32);
    if width <= 0.0 || height <= 0.0 {
        return whole;
    }
    let square = width.min(height);
    let (x, y) = ((1.0 - square / width) / 2.0, (1.0 - square / height) / 2.0);
    Rect::from_min_max(pos2(x, y), pos2(1.0 - x, 1.0 - y))
}
