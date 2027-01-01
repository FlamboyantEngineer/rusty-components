//! Linked line chart (RC-CHART-15): channels of a capture on one shared, zoomable x axis, with
//! measuring cursors, markers and a readout of their readings.

mod channel;
mod draw;
mod range;
mod readout;
mod state;
mod stream;

use std::hash::Hash;
use std::sync::Arc;

use egui::{Response, Ui};

pub use channel::LinkedChannel;
use channel::next_id;
pub use state::{BusValue, ChannelState, ClockEdge, Radix, SampleMark, SampleShape, StateStyle};
pub use stream::ChannelStream;

use super::frame::{self, Parts, Table};
use super::viewport::{self, AxisScale, ViewOptions, ViewResponse, ViewState, viewport_options};
use super::{Options, Reference, XValue, frame_options};
use crate::common::memory;
use crate::menu::context_menu;
use crate::{MenuItem, common::setters};

/// A movable vertical line: a measuring cursor or a marker (RC-CHART-15.2, 15.3).
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ChartCursor {
    id: String,
    value: f64,
    label: Option<String>,
    permanent: bool,
}

impl ChartCursor {
    /// A line keyed by `id` at `value`, in source x units.
    pub fn new(id: impl Into<String>, value: f64) -> Self {
        Self {
            id: id.into(),
            value,
            label: None,
            permanent: false,
        }
    }

    setters! {
        /// Names the line; by default its id names it.
        label(label: impl Into<String>) = Some(label.into());
        /// Keeps the line from being deleted; it still moves.
        permanent(permanent: bool) = permanent;
    }

    /// The line's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Where the line sits, in source x units.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// The line's name: its label, else its id.
    pub fn name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }
}

/// How a linked chart lays out its channels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkedLayout {
    /// One plot per channel, stacked, sharing the x axis. The default.
    #[default]
    Stacked,
    /// Every channel in one plot, each with its own y axis and color, beside a legend of layers
    /// (RC-CHART-15.5).
    Overlay,
    /// Every channel a compact row in one plot, like a logic analyzer: amplitude rows fitted to
    /// what is visible, state rows as steps or segments (RC-CHART-17.5).
    Rows,
}

/// A layer a channel draws, which the legend toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layer {
    Trace,
    Reference,
    Band,
    Baseline,
    Threshold,
}

/// What a linked chart reports besides the viewport's response.
#[derive(Debug)]
pub struct LinkedResponse {
    /// The frame and viewport response.
    pub view: ViewResponse,
    /// The cursors as they are now.
    pub cursors: Vec<ChartCursor>,
    /// The markers as they are now.
    pub markers: Vec<ChartCursor>,
    /// The y ranges the reader zoomed or moved, by channel id.
    pub y_ranges: Vec<(String, (f64, f64))>,
    /// The selected readout row: `cursor:<id>`, `marker:<id>`, `reference:<id>`,
    /// `point:<channel>:<id>`, `delta` or `peak`.
    pub selected: Option<String>,
    /// Whether a cursor, marker or y range changed this frame.
    pub changed: bool,
}

/// A drag that moves a y axis.
/// Keyed by channel id, so rows added or removed mid-drag leave it on its channel.
#[derive(Clone, Debug)]
pub(crate) struct YDrag {
    pub channel: String,
    /// The axis's visible range, in its displayed scale, when the drag started.
    pub start: (f64, f64),
    pub from: f32,
}

/// Which of the two lists a movable line is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkKind {
    Cursor,
    Marker,
}

impl MarkKind {
    pub const ALL: [Self; 2] = [Self::Cursor, Self::Marker];

    /// The key `selected` names line `id` by: `cursor:<id>` or `marker:<id>`.
    pub fn key(self, id: &str) -> String {
        match self {
            Self::Cursor => format!("cursor:{id}"),
            Self::Marker => format!("marker:{id}"),
        }
    }

    /// The accessible name of the line shown as `name`.
    fn name(self, name: &str) -> String {
        match self {
            Self::Cursor => format!("Cursor {name}"),
            Self::Marker => format!("Marker {name}"),
        }
    }
}

/// A movable line: its list and its id there.
pub(crate) type MarkId = (MarkKind, String);

/// What the chart keeps between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct LinkedMemory {
    pub cursors: Option<Vec<ChartCursor>>,
    /// The cursors are the chart's own A and B, which no one has moved yet.
    pub automatic_cursors: bool,
    pub markers: Option<Vec<ChartCursor>>,
    pub y_ranges: Vec<(String, (f64, f64))>,
    pub hidden_layers: Vec<(String, Layer)>,
    pub selected: Option<String>,
    /// The mark being dragged.
    pub dragging: Option<MarkId>,
    pub y_drag: Option<YDrag>,
    /// The overlay channel drawn above the others while its legend item is hovered or focused,
    /// by id.
    pub front: Option<String>,
    /// The reader paused following a live stream by moving or zooming the view (RC-CHART-18.2).
    pub paused: bool,
    /// The visible range the chart set while following, to tell the reader's moves from its own.
    pub followed: Option<(f64, f64)>,
    /// The radix the reader chose for each bus channel, by id (RC-CHART-17.7).
    pub radixes: Vec<(String, state::Radix)>,
    /// The axis whose Set range dialog is open (RC-CHART-15.9).
    pub range_dialog: Option<range::RangeDraft>,
    /// The span the live view follows with: the reader's zoom, else the chart's `live` span.
    pub live_span: Option<f64>,
    /// The full range of each axis that several channels share, by its name (RC-CHART-15.10).
    pub shared: Vec<(String, (f64, f64))>,
    /// Each amplitude row's range fitted to what is visible, by channel id (RC-CHART-17.6).
    pub fitted: Vec<(String, (f64, f64))>,
    /// The rows' name column width: it only grows, so streaming ranges never shake the plot.
    pub row_gutter: f32,
}

impl LinkedMemory {
    pub fn cursors(&self) -> &[ChartCursor] {
        self.cursors.as_deref().unwrap_or_default()
    }

    pub fn markers(&self) -> &[ChartCursor] {
        self.markers.as_deref().unwrap_or_default()
    }

    pub fn lines(&self, kind: MarkKind) -> &[ChartCursor] {
        match kind {
            MarkKind::Cursor => self.cursors(),
            MarkKind::Marker => self.markers(),
        }
    }

    fn lines_mut(&mut self, kind: MarkKind) -> &mut Vec<ChartCursor> {
        match kind {
            MarkKind::Cursor => self.cursors.get_or_insert_default(),
            MarkKind::Marker => self.markers.get_or_insert_default(),
        }
    }

    pub fn cursor(&self, id: &str) -> Option<&ChartCursor> {
        self.cursors().iter().find(|cursor| cursor.id == id)
    }

    pub fn y_range(&self, channel: &str) -> Option<(f64, f64)> {
        self.y_ranges
            .iter()
            .find(|(key, _)| key == channel)
            .map(|(_, range)| *range)
    }

    /// The full range of a channel's y axis: its own, or of all the channels that share it.
    pub fn home(&self, channel: &LinkedChannel) -> (f64, f64) {
        let shared = self
            .shared
            .iter()
            .find(|(key, _)| key == channel.axis_key());
        match (&channel.axis, shared) {
            (Some(_), Some((_, range))) => *range,
            _ => channel.home(),
        }
    }

    /// A bus channel's radix: the reader's choice, else the channel's own.
    pub fn radix(&self, channel: &LinkedChannel) -> Option<state::Radix> {
        let own = channel.bus_radix()?;
        Some(
            self.radixes
                .iter()
                .find(|(key, _)| *key == channel.id)
                .map_or(own, |(_, radix)| *radix),
        )
    }

    pub fn set_radix(&mut self, channel: &str, radix: state::Radix) {
        self.radixes.retain(|(key, _)| key != channel);
        self.radixes.push((channel.to_owned(), radix));
    }

    pub fn set_y_range(&mut self, channel: &str, range: Option<(f64, f64)>) {
        self.y_ranges.retain(|(key, _)| key != channel);
        if let Some(range) = range {
            self.y_ranges.push((channel.to_owned(), range));
        }
    }

    pub fn shows(&self, channel: &str, layer: Layer) -> bool {
        !self
            .hidden_layers
            .iter()
            .any(|(key, hidden)| key == channel && *hidden == layer)
    }

    /// Leaves out the lines and ranges that are no number: they have no place, and never equal
    /// what they were, which would read as a move in every frame.
    fn drop_no_numbers(&mut self) {
        for lines in [&mut self.cursors, &mut self.markers].into_iter().flatten() {
            lines.retain(|line| !line.value.is_nan());
        }
        self.y_ranges
            .retain(|(_, (low, high))| !(low.is_nan() || high.is_nan()));
    }

    /// Moves a line to `value`.
    pub fn move_mark(&mut self, (kind, id): &MarkId, value: f64) {
        let mut lines = self.lines_mut(*kind).iter_mut();
        if let Some(line) = lines.find(|line| line.id == *id) {
            line.value = value;
        }
    }

    /// Places cursor `id` at `value`, adding it when it is missing.
    pub fn place_cursor(&mut self, id: &str, value: f64) {
        let cursors = self.cursors.get_or_insert_default();
        match cursors.iter_mut().find(|cursor| cursor.id == id) {
            Some(cursor) => cursor.value = value,
            None => cursors.push(ChartCursor::new(id, value)),
        }
        self.selected = Some(MarkKind::Cursor.key(id));
    }

    /// Adds a cursor at `value` with the first free alphabetic id.
    pub fn insert_cursor(&mut self, value: f64) {
        let taken: Vec<String> = self
            .cursors()
            .iter()
            .flat_map(|cursor| [cursor.id.clone(), cursor.name().to_owned()])
            .collect();
        let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
        let id = next_id(&taken);
        self.place_cursor(&id, value);
    }

    /// Adds a marker at `value`, named `M1`, `M2` and on.
    pub fn add_marker(&mut self, value: f64) {
        let markers = self.markers.get_or_insert_default();
        let id = (1..=markers.len() + 1)
            .map(|n| format!("M{n}"))
            .find(|id| !markers.iter().any(|marker| &marker.id == id))
            .unwrap_or_default();
        markers.push(ChartCursor::new(id.clone(), value));
        self.selected = Some(MarkKind::Marker.key(&id));
    }

    /// Deletes a line unless it is permanent.
    pub fn delete(&mut self, (kind, id): &MarkId) {
        self.lines_mut(*kind)
            .retain(|line| line.id != *id || line.permanent);
        if self.selected.as_ref() == Some(&kind.key(id)) {
            self.selected = None;
        }
    }

    /// The context menu of a line's handle and row: Delete, unless it is `permanent`.
    pub fn delete_menu(&mut self, response: &Response, mark: &MarkId, permanent: bool) {
        let label = match mark.0 {
            MarkKind::Cursor => "Delete cursor",
            MarkKind::Marker => "Delete marker",
        };
        context_menu(response, |menu| {
            if menu.add(MenuItem::new(label).enabled(!permanent)).clicked() {
                self.delete(mark);
            }
        });
    }

    /// Cursors A and B, when both exist.
    pub fn pair(&self) -> Option<(f64, f64)> {
        Some((self.cursor("A")?.value, self.cursor("B")?.value))
    }
}

/// Channels of a capture on one shared x axis, with measuring cursors (RC-CHART-15).
#[must_use]
pub struct LinkedLineChart {
    id_salt: egui::IdSalt,
    label: String,
    channels: Vec<Arc<LinkedChannel>>,
    layout: LinkedLayout,
    channel_height: Option<f32>,
    x_references: Vec<Reference>,
    cursors: Option<Vec<ChartCursor>>,
    default_cursors: Option<Vec<ChartCursor>>,
    markers: Option<Vec<ChartCursor>>,
    default_markers: Vec<ChartCursor>,
    y_ranges: Option<Vec<(String, (f64, f64))>>,
    allows_y_zoom: bool,
    allows_y_pan: bool,
    show_readings: bool,
    row_height: f32,
    live: Option<f64>,
    view: ViewOptions,
    options: Options,
}

impl LinkedLineChart {
    /// The channel at `index` in the declared order.
    fn channel_at(&self, index: usize) -> Option<&LinkedChannel> {
        self.channels.get(index).map(Arc::as_ref)
    }

    /// A chart titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            channels: Vec::new(),
            layout: LinkedLayout::Stacked,
            channel_height: None,
            x_references: Vec::new(),
            cursors: None,
            default_cursors: None,
            markers: None,
            default_markers: Vec::new(),
            y_ranges: None,
            allows_y_zoom: false,
            allows_y_pan: false,
            show_readings: true,
            row_height: 32.0,
            live: None,
            view: ViewOptions::default(),
            options: Options::default(),
        }
    }

    /// Adds a channel: one built for this frame, or an `Arc` an app keeps across frames, so a
    /// large capture is read, sorted and fitted once instead of every frame (UIC-CHART-1.5).
    pub fn channel(mut self, channel: impl Into<Arc<LinkedChannel>>) -> Self {
        self.channels.push(channel.into());
        self
    }

    /// Stacked plots (the default) or one overlay plot.
    pub fn layout(mut self, layout: LinkedLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Each stacked plot's height, 160 by default; the overlay plot's, 320 by default. One that is
    /// not finite or is below zero is left out.
    pub fn channel_height(mut self, height: f32) -> Self {
        if height.is_finite() && height >= 0.0 {
            self.channel_height = Some(height);
        }
        self
    }

    /// Adds a fixed, named x position drawn across every channel.
    pub fn x_reference(mut self, reference: Reference) -> Self {
        self.x_references.push(reference);
        self
    }

    setters! {
        /// The cursors, held by the host: pass back [`LinkedResponse::cursors`] to follow the
        /// reader's moves, insertions and deletions.
        cursors(cursors: Vec<ChartCursor>) = Some(cursors);
        /// The cursors shown first; by default A and B at the ends of the capture.
        default_cursors(cursors: Vec<ChartCursor>) = Some(cursors);
        /// The markers, held by the host.
        markers(markers: Vec<ChartCursor>) = Some(markers);
        /// The markers shown first.
        default_markers(markers: Vec<ChartCursor>) = markers;
        /// The zoomed or moved y ranges by channel id, held by the host; an empty list resets them.
        y_ranges(ranges: Vec<(String, (f64, f64))>) = Some(ranges);
        /// Lets Ctrl+wheel over a y axis zoom it (RC-CHART-15.7).
        allows_y_zoom(allows: bool) = allows;
        /// Lets Ctrl+drag over a y axis move it, its zero snapping to the middle (RC-CHART-15.8).
        allows_y_pan(allows: bool) = allows;
        /// Shows the readings table under the plots (the default) or leaves it to the host.
        show_readings(show: bool) = show;
    }

    /// Each row's height in the rows layout, 32 by default.
    pub fn row_height(mut self, height: f32) -> Self {
        if height.is_finite() && height >= 16.0 {
            self.row_height = height;
        }
        self
    }

    /// Follows streaming data: the view shows the newest `span` of x until the reader moves or
    /// zooms it, and a Live button resumes following (RC-CHART-18.2).
    pub fn live(mut self, span: f64) -> Self {
        self.live = (span.is_finite() && span > 0.0).then_some(span);
        self
    }

    frame_options!();
    viewport_options!();

    /// The newest sample's x across the channels: where a live view's right edge follows.
    fn newest(&self) -> Option<f64> {
        self.channels
            .iter()
            .filter_map(|channel| channel.samples.last().map(|sample| sample.x))
            .reduce(f64::max)
    }

    /// The x extent of every channel's samples, reference and band.
    fn captured(&self) -> Option<(f64, f64)> {
        let scale = self.view.scale;
        let ends = self
            .channels
            .iter()
            .filter_map(|channel| channel.x_extent(scale))
            .flat_map(|(low, high)| [low, high]);
        viewport::extent(ends, scale)
    }

    /// The x range the view moves in: what was captured, or a live chart's window when that is
    /// wider.
    fn extent(&self) -> Option<(f64, f64)> {
        let scale = self.view.scale;
        let (low, high) = self.captured()?;
        // A live chart always spans at least its window: a new stream fills it from the left,
        // then scrolls, and the view never collapses to one sample (RC-CHART-18.2).
        match self.live {
            Some(span) if scale == AxisScale::Linear => Some((low, high.max(low + span))),
            _ => Some(viewport::widen((low, high), scale)),
        }
    }

    fn describe(&self) -> String {
        let names: Vec<String> = self.channels.iter().map(|c| c.label.clone()).collect();
        let mut parts = vec![super::join_list(&names)];
        parts.extend(self.x_references.iter().filter_map(|reference| {
            let XValue::Number(value) = reference.from else {
                return None;
            };
            Some(format!("{}: {}", reference.label, self.view.write(value)))
        }));
        parts.retain(|part| !part.is_empty());
        parts.join(". ")
    }

    /// Whether two channels read one y axis.
    fn shares_axis(&self, a: usize, b: usize) -> bool {
        let key = |index| {
            let channel = self.channel_at(index)?;
            Some((channel.axis.is_some(), channel.axis_key()))
        };
        a == b || key(a).is_some_and(|a| a.0 && Some(a) == key(b))
    }

    /// Whether the overlay draws an axis for the channel: the first one of a shared axis has it.
    fn owns_axis(&self, index: usize) -> bool {
        !(0..index).any(|before| self.shares_axis(before, index))
    }

    fn has_shared_axis(&self, index: usize) -> bool {
        (0..self.channels.len()).any(|other| other != index && self.shares_axis(other, index))
    }

    /// The range of each shared axis: what its channels have together.
    fn shared_ranges(&self) -> Vec<(String, (f64, f64))> {
        let mut shared: Vec<(String, (f64, f64))> = Vec::new();
        for channel in &self.channels {
            let Some(name) = &channel.axis else { continue };
            let own = channel.home();
            match shared.iter_mut().find(|(key, _)| key == name) {
                Some((_, range)) => *range = (range.0.min(own.0), range.1.max(own.1)),
                None => shared.push((name.clone(), own)),
            }
        }
        shared
    }

    /// The capture as a table: every sample, reference sample and limit at full resolution.
    fn table(&self) -> Table {
        let cell = |value: f64| {
            if value.is_finite() {
                value.to_string()
            } else {
                String::new()
            }
        };
        let mut rows = Vec::new();
        for channel in &self.channels {
            let name = channel.title();
            for sample in channel.samples.iter() {
                let (lower, upper) = sample.limits.unwrap_or((f64::NAN, f64::NAN));
                rows.push(vec![
                    name.clone(),
                    sample.x.to_string(),
                    cell(sample.y),
                    cell(lower),
                    cell(upper),
                ]);
            }
            for (x, y) in &channel.reference {
                rows.push(vec![
                    format!("{name} · Reference"),
                    x.to_string(),
                    cell(*y),
                    String::new(),
                    String::new(),
                ]);
            }
        }
        Table {
            columns: vec![
                "Series".to_owned(),
                self.view.label().to_owned(),
                "Value".to_owned(),
                "Lower bound".to_owned(),
                "Upper bound".to_owned(),
            ],
            rows,
        }
    }

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> LinkedResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let mut view = ViewState::load(ui, id, &self.view);
        let extent = self.extent();
        let mut linked: LinkedMemory =
            memory::load(ui.ctx(), id.with("linked")).unwrap_or_default();
        // Until the reader moves, adds or deletes one, A and B follow the capture's ends.
        let automatic = self.cursors.is_none()
            && self.default_cursors.is_none()
            && (linked.cursors.is_none() || linked.automatic_cursors);
        if let Some(cursors) = &self.cursors {
            linked.cursors = Some(cursors.clone());
        } else if automatic {
            let (low, high) = self.captured().unwrap_or((0.0, 1.0));
            linked.cursors = Some(vec![
                ChartCursor::new("A", low),
                ChartCursor::new("B", high),
            ]);
        } else if linked.cursors.is_none() {
            linked.cursors.clone_from(&self.default_cursors);
        }
        if let Some(markers) = &self.markers {
            linked.markers = Some(markers.clone());
        } else if linked.markers.is_none() {
            linked.markers = Some(self.default_markers.clone());
        }
        if let Some(ranges) = &self.y_ranges {
            linked.y_ranges.clone_from(ranges);
        }
        linked.drop_no_numbers();
        linked.shared = self.shared_ranges();
        let before = (
            linked.cursors.clone(),
            linked.markers.clone(),
            linked.y_ranges.clone(),
        );
        let paused_before = linked.paused;
        let newest = self.newest();
        if let (Some(span), Some(newest), Some(extent)) = (self.live, newest, extent) {
            if view.is_held(ui) {
                // Following would move the view from under the pointer.
                view.slide_inside(self.view.scale, extent);
            } else if !linked.paused {
                let span = linked.live_span.unwrap_or(span);
                // A stream younger than its window fills it from the left.
                let start = (newest - span).max(extent.0);
                view.range = Some((start, start + span));
            } else {
                // The stream drops samples under a paused view: it slides, never narrows.
                view.slide_inside(self.view.scale, extent);
            }
            linked.followed = view.range;
        }
        // Following the stream is the chart's move, not the reader's.
        let visible = |view: &ViewState| extent.map(|e| view.visible(self.view.scale, e));
        let visible_before = visible(&view);
        let table = || self.table();
        let parts = Parts {
            summary: &|| self.describe(),
            empty: extent.is_none() || self.channels.is_empty(),
            legend: None,
            table: &table,
        };
        let mut shown = extent.unwrap_or((0.0, 1.0));
        let chart = frame::show(
            ui,
            id,
            &self.label,
            &self.options,
            memory,
            &parts,
            |ui, _| {
                let extent = extent?;
                shown = draw::draw(&self, ui, id, extent, &mut view, &mut linked);
                if self.show_readings {
                    readout::show(&self, ui, id, shown, &mut linked);
                }
                range::dialog(ui, id, &mut linked);
                None
            },
        );
        linked.automatic_cursors = automatic && linked.cursors == before.0;
        let changed = (&before.0, &before.1, &before.2)
            != (&linked.cursors, &linked.markers, &linked.y_ranges);
        let range_changed = viewport::moved(visible_before, visible(&view));
        // The reader moved or zoomed the view: it follows the stream again when it reaches the
        // newest sample, at the reader's zoom, and stays where it is otherwise (RC-CHART-18.2).
        if let (Some(_), Some(newest), Some(extent)) = (self.live, newest, extent)
            && view.range != linked.followed
        {
            let (low, high) = view.visible(self.view.scale, extent);
            let span = high - low;
            linked.live_span = Some(span);
            linked.paused = high < newest - span * 0.005;
        }
        if changed || range_changed || paused_before != linked.paused {
            ui.ctx().request_repaint();
        }
        view.store(ui, id);
        let response = LinkedResponse {
            view: ViewResponse {
                chart,
                visible_range: shown,
                range_changed,
            },
            cursors: linked.cursors().to_vec(),
            markers: linked.markers().to_vec(),
            y_ranges: linked.y_ranges.clone(),
            selected: linked.selected.clone(),
            changed,
        };
        memory::store(ui.ctx(), id.with("linked"), linked);
        response
    }
}
