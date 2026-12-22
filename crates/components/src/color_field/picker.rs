//! The color field's picker: the format choice, a saturation and brightness area, the hue and
//! alpha sliders, the format's inputs, preset swatches and Clear (RC-COLOR-FIELD-1.3).

use egui::{
    Color32, Id, Key, Mesh, Modifiers, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::value::{Channel, ColorFormat, Hsba};
use crate::{
    Button, ColorSwatchPicker, Input, SegmentedChoice, SwatchItem, SwatchSize, Variant,
    color_swatch::paint_checkerboard,
    common::{access::Adjustable, focus_visible, galley},
    strings,
};

/// `.ui-color-field__dialog { width: 192px; gap: 10px }`.
const WIDTH: f32 = 192.0;
const GAP: f32 = 10.0;
/// `.ui-color-field__area { height: 160px }`.
const AREA_HEIGHT: f32 = 160.0;
/// `.ui-color-field__track { height: 16px }`, `.ui-color-field__thumb { width: 16px }`.
const TRACK_HEIGHT: f32 = 16.0;
const THUMB: f32 = 16.0;
/// The hex input's key in the drafts; the channels use their index after it.
const HEX: u8 = 0;

/// What the picker changed this pass.
#[derive(Default)]
pub(super) struct PanelReport {
    pub color: Option<Hsba>,
    pub format: Option<ColorFormat>,
    pub cleared: bool,
}

/// The picker as the field hands it over for a pass.
pub(super) struct Panel {
    pub id: Id,
    pub label: String,
    pub color: Hsba,
    pub format: ColorFormat,
    pub formats: Vec<ColorFormat>,
    pub opacity: bool,
    pub swatches: Vec<String>,
    pub clearable: bool,
    pub can_clear: bool,
    pub focus_now: bool,
    pub draft: Option<(u8, String)>,
    pub hex_issue: bool,
}

impl Panel {
    pub fn show(&mut self, ui: &mut Ui) -> PanelReport {
        let mut report = PanelReport::default();
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let dialog_id = self.id.with("dialog");
        let label = self.label.clone();
        ui.ctx().accesskit_node_builder(dialog_id, |node| {
            node.set_role(Role::Dialog);
            node.set_label(label);
        });

        // The format choice, with two formats or more (RC-COLOR-FIELD-3.2).
        if self.formats.len() >= 2 {
            let mut format = self.format;
            let response = ui.add(
                SegmentedChoice::new(
                    &mut format,
                    self.formats.iter().map(|format| (*format, format.name())),
                )
                .size(Size::Sm),
            );
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_label(strings::COLOR_FORMAT);
            });
            if format != self.format {
                report.format = Some(format);
            }
        }

        let mut color = self.color;
        let area = area(ui, &mut color);
        if self.focus_now {
            area.request_focus();
        }
        slider(ui, Channel::Hue, &mut color);
        if self.opacity {
            slider(ui, Channel::Alpha, &mut color);
        }
        self.inputs(ui, &mut color);

        // Preset swatches (RC-COLOR-FIELD-3.1); without opacity they keep the alpha.
        if !self.swatches.is_empty() {
            let mut current = Some(super::write_color(
                color,
                ColorFormat::Hex,
                false,
                super::Writing::Stored,
            ));
            let mut picker = ColorSwatchPicker::new(&mut current)
                .label(strings::COLOR_SWATCHES)
                .size(SwatchSize::Sm)
                .id_salt(self.id.with("swatches"));
            for swatch in &self.swatches {
                picker = picker.item(SwatchItem::new(swatch.clone()));
            }
            if let Some(picked) = picker.show(ui).picked
                && let Some(mut next) = super::parse_hsba(&picked)
            {
                if !self.opacity {
                    next.alpha = color.alpha;
                }
                color = next;
            }
        }

        // Clear, unless the field is required (RC-COLOR-FIELD-2.2).
        if self.clearable {
            let clear = ui.add(
                Button::new(strings::CLEAR)
                    .variant(Variant::Ghost)
                    .size(Size::Sm)
                    .enabled(self.can_clear),
            );
            if clear.clicked() && self.can_clear {
                report.cleared = true;
            }
        }
        if color != self.color {
            report.color = Some(color);
        }
        report
    }
}

/// What assistive technology moves a slider of 0 to `max` by.
fn reach(max: f64) -> Adjustable {
    Adjustable {
        min: 0.0,
        max,
        step: 1.0,
    }
}

/// The saturation and brightness area, with its thumb.
fn area(ui: &mut Ui, color: &mut Hsba) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(WIDTH, AREA_HEIGHT), Sense::click_and_drag());
    let id = response.id;
    if let Some(pos) = response.interact_pointer_pos()
        && (response.is_pointer_button_down_on() || response.clicked())
    {
        color.saturation = f64::from(fraction(pos.x, rect.left(), rect.right())) * 100.0;
        color.brightness = f64::from(1.0 - fraction(pos.y, rect.top(), rect.bottom())) * 100.0;
        response.request_focus();
    }
    if response.has_focus() {
        crate::fit::hold_arrows_of(ui, id);
        let (x, y) = ui.input_mut(|input| {
            let mut x = 0.0;
            let mut y = 0.0;
            for (modifiers, step) in [(Modifiers::NONE, 1.0), (Modifiers::SHIFT, 10.0)] {
                if input.consume_key(modifiers, Key::ArrowLeft) {
                    x -= step;
                }
                if input.consume_key(modifiers, Key::ArrowRight) {
                    x += step;
                }
                if input.consume_key(modifiers, Key::ArrowDown) {
                    y -= step;
                }
                if input.consume_key(modifiers, Key::ArrowUp) {
                    y += step;
                }
            }
            if input.consume_key(Modifiers::NONE, Key::PageUp) {
                y += 10.0;
            }
            if input.consume_key(Modifiers::NONE, Key::PageDown) {
                y -= 10.0;
            }
            if input.consume_key(Modifiers::NONE, Key::Home) {
                x = -100.0;
            }
            if input.consume_key(Modifiers::NONE, Key::End) {
                x = 100.0;
            }
            (x, y)
        });
        color.saturation = (color.saturation + x).clamp(0.0, 100.0);
        color.brightness = (color.brightness + y).clamp(0.0, 100.0);
    }
    if let Some(saturation) = reach(100.0).asked(&response, color.saturation) {
        color.saturation = saturation;
    }
    // The area: white to the hue across, to black down (`colorSpace="hsb"`).
    let hue = Hsba {
        hue: color.hue,
        saturation: 100.0,
        brightness: 100.0,
        alpha: 1.0,
    }
    .to_rgba()
    .color32();
    let mut mesh = Mesh::default();
    let steps = 16;
    for row in 0..=steps {
        for column in 0..=steps {
            let s = column as f32 / steps as f32;
            let v = 1.0 - row as f32 / steps as f32;
            let mix = |white: u8, tint: u8| {
                ((f32::from(white) * (1.0 - s) + f32::from(tint) * s) * v).round() as u8
            };
            mesh.colored_vertex(
                pos2(
                    rect.left() + s * rect.width(),
                    rect.top() + (1.0 - v) * rect.height(),
                ),
                Color32::from_rgb(mix(255, hue.r()), mix(255, hue.g()), mix(255, hue.b())),
            );
        }
    }
    add_grid(&mut mesh, steps, steps);
    ui.painter().add(mesh);
    let thumb = pos2(
        rect.left() + color.saturation as f32 / 100.0 * rect.width(),
        rect.top() + (1.0 - color.brightness as f32 / 100.0) * rect.height(),
    );
    paint_thumb(ui, thumb, color.to_rgba().color32(), &response);
    let (saturation, brightness) = (color.saturation, color.brightness);
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Slider, true, strings::SATURATION_BRIGHTNESS);
        info.value = Some(saturation);
        info
    });
    reach(100.0).describe(&response, saturation);
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role_description("2D slider");
        node.set_value(format!(
            "Saturation {}%, Brightness {}%",
            super::value::number_text(saturation, 0),
            super::value::number_text(brightness, 0)
        ));
    });
    response
}

/// The hue or alpha slider, with its thumb.
fn slider(ui: &mut Ui, channel: Channel, color: &mut Hsba) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(WIDTH, TRACK_HEIGHT), Sense::click_and_drag());
    let id = response.id;
    let max = channel.max();
    let read = |color: &Hsba| color.channel(ColorFormat::Hsb, channel);
    let mut value = read(color);
    if let Some(pos) = response.interact_pointer_pos()
        && (response.is_pointer_button_down_on() || response.clicked())
    {
        value = f64::from(fraction(pos.x, rect.left(), rect.right())) * max;
        response.request_focus();
    }
    if response.has_focus() {
        crate::fit::hold_arrows_of(ui, id);
        ui.input_mut(|input| {
            for (key, step) in [
                (Key::ArrowRight, 1.0),
                (Key::ArrowUp, 1.0),
                (Key::ArrowLeft, -1.0),
                (Key::ArrowDown, -1.0),
                (Key::PageUp, 10.0),
                (Key::PageDown, -10.0),
            ] {
                if input.consume_key(Modifiers::NONE, key) {
                    value += step;
                }
            }
            if input.consume_key(Modifiers::NONE, Key::Home) {
                value = 0.0;
            }
            if input.consume_key(Modifiers::NONE, Key::End) {
                value = max;
            }
        });
    }
    let value = reach(max)
        .asked(&response, value)
        .unwrap_or(value)
        .clamp(0.0, max);
    if (value - read(color)).abs() > f64::EPSILON {
        *color = color.with_channel(ColorFormat::Hsb, channel, value);
    }
    let theme = Theme::of(ui);
    let painter = ui.painter();
    let corner = theme.tokens.radius_sm;
    let mut mesh = Mesh::default();
    let steps = 24;
    let opaque = Hsba {
        alpha: 1.0,
        ..*color
    };
    if channel == Channel::Alpha {
        // A checkerboard under the alpha gradient, so transparency shows against it.
        paint_checkerboard(painter, rect, corner, 8.0, &theme);
    }
    for column in 0..=steps {
        let t = column as f32 / steps as f32;
        let tint = if channel == Channel::Hue {
            Hsba {
                hue: f64::from(t) * 360.0,
                saturation: 100.0,
                brightness: 100.0,
                alpha: 1.0,
            }
            .to_rgba()
            .color32()
        } else {
            opaque.to_rgba().color32().gamma_multiply(t)
        };
        let x = rect.left() + t * rect.width();
        mesh.colored_vertex(pos2(x, rect.top()), tint);
        mesh.colored_vertex(pos2(x, rect.bottom()), tint);
    }
    for column in 0..steps {
        let at = column * 2;
        mesh.add_triangle(at, at + 1, at + 2);
        mesh.add_triangle(at + 1, at + 3, at + 2);
    }
    painter.add(mesh);
    let thumb = pos2(
        rect.left() + (value / max) as f32 * rect.width(),
        rect.center().y,
    );
    let thumb_color = if channel == Channel::Hue {
        Hsba {
            hue: value,
            saturation: 100.0,
            brightness: 100.0,
            alpha: 1.0,
        }
        .to_rgba()
        .color32()
    } else {
        color.to_rgba().color32()
    };
    paint_thumb(ui, thumb, thumb_color, &response);
    let name = channel.name();
    let text = if channel == Channel::Hue {
        format!("{}°", super::value::number_text(value, 0))
    } else {
        channel.text(value)
    };
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Slider, true, name);
        info.value = Some(value);
        info
    });
    reach(max).describe(&response, value);
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_value(text);
    });
    response
}

impl Panel {
    /// The format's inputs: hex, or one per channel, then alpha while opacity is offered
    /// (RC-COLOR-FIELD-2.4).
    fn inputs(&mut self, ui: &mut Ui, color: &mut Hsba) {
        let theme = Theme::of(ui);
        let mut keys: Vec<(u8, Option<Channel>)> = Vec::new();
        if self.format == ColorFormat::Hex {
            keys.push((HEX, None));
        }
        let mut channels: Vec<Channel> = self.format.channels().to_vec();
        if self.opacity {
            channels.push(Channel::Alpha);
        }
        for (index, channel) in channels.iter().enumerate() {
            keys.push((index as u8 + 1, Some(*channel)));
        }
        // `.ui-color-field__channels { gap: 4px }`; the hex input takes two shares.
        let shares: f32 = keys
            .iter()
            .map(|(key, _)| if *key == HEX { 2.0 } else { 1.0 })
            .sum();
        let room = WIDTH - 4.0 * (keys.len() as f32 - 1.0);
        let labelled = self.format != ColorFormat::Hex || self.opacity;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            for (key, channel) in keys {
                let width = room * if key == HEX { 2.0 } else { 1.0 } / shares;
                ui.vertical(|ui| {
                    ui.set_width(width);
                    if labelled {
                        // `.ui-color-field__channel-label`: the channel's initial.
                        let letter = match channel {
                            Some(channel) => &channel.name()[..1],
                            None => "#",
                        };
                        let text = galley(
                            ui,
                            letter,
                            theme.font(theme.tokens.font_size_xs, Weight::Strong),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(width, text.size().y), Sense::hover());
                        ui.painter().galley(
                            pos2(rect.center().x - text.size().x / 2.0, rect.top()),
                            text,
                            theme.muted(),
                        );
                    }
                    self.input(ui, key, channel, width, color);
                });
            }
        });
    }

    fn input(
        &mut self,
        ui: &mut Ui,
        key: u8,
        channel: Option<Channel>,
        width: f32,
        color: &mut Hsba,
    ) {
        let formatted = match channel {
            Some(channel) => channel.text(color.channel(self.format, channel)),
            None => super::write_color(
                Hsba {
                    alpha: 1.0,
                    ..*color
                },
                ColorFormat::Hex,
                false,
                super::Writing::Display,
            ),
        };
        let mut text = match &self.draft {
            Some((draft, text)) if *draft == key => text.clone(),
            _ => formatted.clone(),
        };
        let name = channel.map_or(strings::HEX_COLOR, Channel::name);
        let invalid = key == HEX && self.hex_issue;
        let response = ui.add(
            Input::new(&mut text)
                .label(name)
                .id_salt(self.id.with(("input", key)))
                .size(Size::Md)
                .width(width)
                .invalid(invalid),
        );
        let commit = |text: &str, color: &mut Hsba, hex_issue: &mut bool| -> bool {
            match channel {
                None => {
                    if text.trim().is_empty() {
                        *hex_issue = false;
                        return true;
                    }
                    // The hex input never changes the alpha.
                    if let Some(next) = super::parse_hsba(text) {
                        *color = Hsba {
                            alpha: color.alpha,
                            ..next
                        };
                        *hex_issue = false;
                        true
                    } else {
                        *hex_issue = true;
                        false
                    }
                }
                Some(channel) => {
                    if let Some(value) = channel.read(text) {
                        *color = color.with_channel(self.format, channel, value);
                    }
                    true
                }
            }
        };
        if response.has_focus() {
            if channel.is_some() {
                crate::fit::hold_arrows_of(ui, response.id);
            }
            let (enter, step) = ui.input_mut(|input| {
                let mut step = 0.0;
                if channel.is_some() {
                    if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        step += 1.0;
                    }
                    if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        step -= 1.0;
                    }
                }
                (input.key_pressed(Key::Enter), step)
            });
            if let Some(channel) = channel
                && step != 0.0
            {
                let value = color.channel(self.format, channel) + step;
                *color = color.with_channel(self.format, channel, value);
                self.draft = None;
            } else if enter {
                let mut issue = self.hex_issue;
                if commit(&text, color, &mut issue) {
                    self.draft = None;
                } else {
                    self.draft = Some((key, text));
                }
                self.hex_issue = issue;
            } else {
                self.draft = Some((key, text));
            }
        } else if response.lost_focus() {
            let mut issue = self.hex_issue;
            if commit(&text, color, &mut issue) {
                self.draft = None;
            } else {
                self.draft = Some((key, text));
            }
            self.hex_issue = issue;
        } else if self.draft.as_ref().is_some_and(|(draft, _)| *draft == key) {
            // Text that is no color stays in the hex input until it is corrected.
            self.draft = Some((key, text));
        }
    }
}

/// Where `at` falls between `start` and `end`, from 0 to 1.
fn fraction(at: f32, start: f32, end: f32) -> f32 {
    ((at - start) / (end - start)).clamp(0.0, 1.0)
}

/// Indexes a mesh of `rows + 1` rows of `columns + 1` vertices into triangles.
fn add_grid(mesh: &mut Mesh, columns: u32, rows: u32) {
    let stride = columns + 1;
    for row in 0..rows {
        for column in 0..columns {
            let at = row * stride + column;
            mesh.add_triangle(at, at + 1, at + stride);
            mesh.add_triangle(at + 1, at + stride + 1, at + stride);
        }
    }
}

/// A thumb: the color in a white ring with a dark edge, larger while it shows focus
/// (`.ui-color-field__thumb`).
fn paint_thumb(ui: &Ui, center: Pos2, color: Color32, response: &Response) {
    let grown = focus_visible(response) && response.has_focus();
    let radius = THUMB / 2.0 * if grown { 1.25 } else { 1.0 };
    let painter = ui.painter();
    let rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
    painter.circle_filled(center, radius, color);
    // `border: 2px solid #ffffff; box-shadow: 0 0 0 1px rgb(0 0 0 / 0.6), inset 0 0 0 1px
    // rgb(0 0 0 / 0.3)`: a ring that reads over any color.
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(2.0, Color32::WHITE),
        StrokeKind::Inside,
    );
    painter.circle_stroke(
        center,
        radius + 0.5,
        Stroke::new(1.0, Color32::from_black_alpha(153)),
    );
    painter.circle_stroke(
        center,
        radius - 2.5,
        Stroke::new(1.0, Color32::from_black_alpha(77)),
    );
}
