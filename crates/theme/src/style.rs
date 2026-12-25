//! The egui [`Style`] of a [`Theme`]: egui's own widgets (labels, text edits, scroll bars,
//! windows, egui's menus and combo boxes) drawn with the tokens (RC-THEME-2.2).

use egui::{
    Color32, CornerRadius, Margin, Stroke, Style, TextStyle, Vec2,
    style::{Selection, WidgetVisuals, Widgets},
};

use crate::{Size, Theme, Weight};

/// A corner radius in whole pixels, as egui stores it.
pub fn radius(value: f32) -> CornerRadius {
    CornerRadius::same(value.round().clamp(0.0, 255.0) as u8)
}

/// The first layer of a token shadow as an egui shadow, which has one layer.
pub fn shadow(theme: &Theme) -> egui::Shadow {
    theme
        .tokens
        .shadow
        .first()
        .map_or(egui::Shadow::NONE, |layer| egui::Shadow {
            offset: [
                layer.x.round().clamp(-128.0, 127.0) as i8,
                layer.y.round().clamp(-128.0, 127.0) as i8,
            ],
            blur: layer.blur.round().clamp(0.0, 255.0) as u8,
            spread: layer.spread.max(0.0).round().min(255.0) as u8,
            color: layer.color.color(),
        })
}

fn visuals_of(
    fill: Color32,
    stroke: Color32,
    text: Color32,
    corner: CornerRadius,
) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: corner,
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    }
}

/// Sets the text styles of `ctx` that draw in a weight of their own, buttons and headings, in that
/// weight's family or, without the families, in the proportional one.
#[cfg(feature = "geist")]
pub(crate) fn use_weights(ctx: &egui::Context, installed: bool) {
    ctx.all_styles_mut(|style| {
        for (text_style, weight) in [
            (TextStyle::Button, Weight::Medium),
            (TextStyle::Heading, Weight::Strong),
        ] {
            let (from, to) = if installed {
                (egui::FontFamily::Proportional, weight.family())
            } else {
                (weight.family(), egui::FontFamily::Proportional)
            };
            if let Some(font) = style.text_styles.get_mut(&text_style)
                && font.family == from
            {
                font.family = to;
            }
        }
    });
}

/// The style egui draws with under `theme`.
pub fn style(theme: &Theme) -> Style {
    let tokens = theme.tokens;
    let mut style = Style {
        visuals: if theme.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        },
        ..Style::default()
    };

    style.text_styles = [
        (
            TextStyle::Small,
            theme.font(tokens.font_size_sm, Weight::Regular),
        ),
        (
            TextStyle::Body,
            theme.font(tokens.font_size, Weight::Regular),
        ),
        (
            TextStyle::Button,
            theme.font(tokens.font_size_md, Weight::Medium),
        ),
        (
            TextStyle::Heading,
            theme.font(tokens.font_size_xl, Weight::Strong),
        ),
        (TextStyle::Monospace, theme.mono(tokens.font_size_md)),
    ]
    .into();
    style.animation_time = tokens.duration_fast;

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::new(8.0, 6.0);
    // Text lines are `line-height: 1.5` of the body size, as in the reference document.
    spacing.extra_text_line_spacing = theme.leading(tokens.font_size);
    spacing.button_padding = Vec2::new(10.0, 4.0);
    // Fades at the edges of a scrolling part are an option of its own, off by default
    // (UIC-SCROLL-REGION-4.6): egui's would wash out pinned columns and frames.
    spacing.scroll.fade.strength = 0.0;
    spacing.interact_size = Vec2::new(40.0, Size::Md.control_height(tokens));
    spacing.combo_height = 320.0;
    spacing.menu_margin = Margin::same(4);
    spacing.window_margin = Margin::same(12);
    spacing.indent = tokens.indent;
    spacing.icon_width = tokens.mark_size_md;
    spacing.icon_width_inner = tokens.mark_size_md - 6.0;
    spacing.icon_spacing = 6.0;
    spacing.menu_width = 180.0;
    spacing.tooltip_width = 280.0;

    let corner = radius(tokens.radius);
    let text = theme.text();
    let hovered_fill = Theme::mix(theme.surface(), text, tokens.tint_subtle);
    let visuals = &mut style.visuals;
    visuals.dark_mode = theme.dark;
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(theme.muted());
    visuals.hyperlink_color = theme.accent_ink();
    visuals.panel_fill = theme.canvas();
    visuals.window_fill = theme.raised();
    visuals.window_stroke = Stroke::new(1.0, theme.border());
    visuals.window_corner_radius = radius(tokens.radius_lg);
    visuals.menu_corner_radius = corner;
    visuals.window_shadow = shadow(theme);
    visuals.popup_shadow = shadow(theme);
    visuals.faint_bg_color = theme.surface();
    visuals.extreme_bg_color = tokens.field_fill.color();
    visuals.text_edit_bg_color = Some(tokens.field_fill.color());
    visuals.code.bg_color = theme.surface();
    visuals.warn_fg_color = tokens.warning.color();
    visuals.error_fg_color = tokens.danger.color();
    visuals.disabled_alpha = tokens.disabled_opacity;
    visuals.selection = Selection {
        bg_fill: Theme::mix(Color32::TRANSPARENT, theme.accent(), 0.3),
        stroke: Stroke::new(1.0, theme.accent_ink()),
    };
    visuals.text_cursor.stroke = Stroke::new(2.0, theme.focus());
    visuals.widgets = Widgets {
        noninteractive: visuals_of(theme.canvas(), theme.border(), text, corner),
        inactive: visuals_of(theme.surface(), theme.border(), text, corner),
        hovered: visuals_of(hovered_fill, theme.border_strong(), text, corner),
        active: visuals_of(hovered_fill, theme.focus(), text, corner),
        open: visuals_of(hovered_fill, theme.border(), text, corner),
    };
    style
}
