//! Which token set draws: the flavor (stylesheet) and the light or dark theme.

use egui::{Color32, Context, FontId, Id, Ui};

use crate::{Size, Tokens, Weight, generated, style::style};

/// The ui-components stylesheet the tokens come from (RC-THEME-1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Flavor {
    /// The reference stylesheet, `labs/reference/base.css`: the labs' default.
    #[default]
    Reference,
    /// The shadcn/ui stylesheet: shadcn/ui's neutral theme through `labs/shadcn/bridge.css`.
    Shadcn,
}

impl Flavor {
    /// Both flavors.
    pub const ALL: [Self; 2] = [Self::Reference, Self::Shadcn];

    /// A short name, as the labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Reference => "Reference",
            Self::Shadcn => "shadcn/ui",
        }
    }
}

/// The tokens one flavor and theme resolve to, with the color and font helpers widgets draw with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// The stylesheet.
    pub flavor: Flavor,
    /// Whether this is the dark theme.
    pub dark: bool,
    /// The resolved tokens.
    pub tokens: &'static Tokens,
    /// Whether the Geist weights are installed; [`Theme::font`] falls back to the proportional
    /// family until they are.
    pub weights: bool,
    /// Read in a disabled `Ui` egui dims: its widgets do not dim theirs again. A `Ui` whose
    /// `disabled_alpha` is 1 is not dimmed, and its widgets draw their own disabled look.
    dimmed: bool,
}

impl Theme {
    /// The tokens of `flavor` in the light or dark theme.
    pub fn new(flavor: Flavor, dark: bool) -> Self {
        let tokens = match (flavor, dark) {
            (Flavor::Reference, false) => &generated::REFERENCE_LIGHT,
            (Flavor::Reference, true) => &generated::REFERENCE_DARK,
            (Flavor::Shadcn, false) => &generated::SHADCN_LIGHT,
            (Flavor::Shadcn, true) => &generated::SHADCN_DARK,
        };
        Self {
            flavor,
            dark,
            tokens,
            weights: true,
            dimmed: false,
        }
    }

    /// The theme a widget in `ui` draws with: the installed flavor, in the ui's light or dark
    /// visuals.
    pub fn of(ui: &Ui) -> Self {
        let (flavor, weights) = installed(ui.ctx());
        Self {
            weights,
            dimmed: !ui.is_enabled() && ui.visuals().disabled_alpha() < 1.0,
            ..Self::new(flavor, ui.visuals().dark_mode)
        }
    }

    /// The theme of the context as a whole.
    pub fn of_ctx(ctx: &Context) -> Self {
        let (flavor, weights) = installed(ctx);
        Self {
            weights,
            ..Self::new(flavor, ctx.theme() == egui::Theme::Dark)
        }
    }

    /// A font of the proportional family at `size` and `weight`.
    pub fn font(&self, size: f32, weight: Weight) -> FontId {
        let weight = if self.weights {
            weight
        } else {
            Weight::Regular
        };
        FontId::new(size, weight.family())
    }

    /// The height of a line of text at `size`: `line-height: 1.5`, which the reference document
    /// sets on its root and every text inherits (RC-THEME-3.1).
    pub fn line_height(&self, size: f32) -> f32 {
        (size * 1.5).round()
    }

    /// What egui adds to a line of text at `size` to make it [`Theme::line_height`] tall: egui
    /// lines are as tall as Geist's ascent plus descent (1.005 em + 0.295 em, each rounded).
    pub fn leading(&self, size: f32) -> f32 {
        let row = (size * 1.005).round() + (size * 0.295).round();
        (self.line_height(size) - row).max(0.0)
    }

    /// The type of a control of `size`.
    pub fn control_font(&self, size: Size, weight: Weight) -> FontId {
        self.font(size.font_size(self.tokens), weight)
    }

    /// The monospace font at `size`.
    pub fn mono(&self, size: f32) -> FontId {
        FontId::monospace(size)
    }

    /// `--ref-text`.
    pub fn text(&self) -> Color32 {
        self.tokens.text.color()
    }
    /// `--ref-muted`.
    pub fn muted(&self) -> Color32 {
        self.tokens.muted.color()
    }
    /// `--ref-canvas`.
    pub fn canvas(&self) -> Color32 {
        self.tokens.canvas.color()
    }
    /// `--ref-surface`.
    pub fn surface(&self) -> Color32 {
        self.tokens.surface.color()
    }
    /// `--ref-raised`.
    pub fn raised(&self) -> Color32 {
        self.tokens.raised.color()
    }
    /// `--ref-border`.
    pub fn border(&self) -> Color32 {
        self.tokens.border.color()
    }
    /// `--ref-border-strong`.
    pub fn border_strong(&self) -> Color32 {
        self.tokens.border_strong.color()
    }
    /// `--ref-hover`.
    pub fn hover(&self) -> Color32 {
        self.tokens.hover.color()
    }
    /// `--ref-pressed`.
    pub fn pressed(&self) -> Color32 {
        self.tokens.pressed.color()
    }
    /// `--ref-selected`.
    pub fn selected(&self) -> Color32 {
        self.tokens.selected.color()
    }
    /// `--ref-accent`.
    pub fn accent(&self) -> Color32 {
        self.tokens.accent.color()
    }
    /// `--ref-accent-ink`.
    pub fn accent_ink(&self) -> Color32 {
        self.tokens.accent_ink.color()
    }
    /// `--ref-on-fill`.
    pub fn on_fill(&self) -> Color32 {
        self.tokens.on_fill.color()
    }
    /// `--ref-focus`.
    pub fn focus(&self) -> Color32 {
        self.tokens.focus.color()
    }

    /// CSS `color-mix(in srgb, a, b amount)`: `amount` of `b` mixed into `a`, alpha included.
    pub fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
        let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
        let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
        let alpha = f32::from(aa) * (1.0 - amount) + f32::from(ba) * amount;
        if alpha <= 0.0 {
            return Color32::TRANSPARENT;
        }
        // color-mix interpolates premultiplied channels, then divides by the mixed alpha.
        let channel = |x: u8, y: u8| {
            let mixed = (f32::from(x) * f32::from(aa) * (1.0 - amount)
                + f32::from(y) * f32::from(ba) * amount)
                / alpha;
            mixed.round().clamp(0.0, 255.0) as u8
        };
        Color32::from_rgba_unmultiplied(
            channel(ar, br),
            channel(ag, bg),
            channel(ab, bb),
            alpha.round().clamp(0.0, 255.0) as u8,
        )
    }

    /// A tone washed into the canvas, `color-mix(in srgb, tone amount, canvas)`.
    pub fn tint(&self, tone: Color32, amount: f32) -> Color32 {
        Self::mix(self.canvas(), tone, amount)
    }

    /// The opacity a disabled widget draws at: `--ref-disabled-opacity`, or 1 in a disabled `Ui`
    /// egui dims as a whole, so that a widget is dimmed once (RC-THEME-2.5).
    pub fn disabled_opacity(&self) -> f32 {
        if self.dimmed {
            1.0
        } else {
            self.tokens.disabled_opacity
        }
    }

    /// `color` at the [disabled opacity](Self::disabled_opacity).
    pub fn disabled(&self, color: Color32) -> Color32 {
        color.gamma_multiply(self.disabled_opacity())
    }

    /// The color of a mark on a fill of a disabled control, dimmed with it: CSS fades the finished
    /// picture, so what lies on the fill is mixed with the canvas behind the control, not made
    /// see-through over a fill already dimmed (RC-THEME-2.6).
    pub fn disabled_on(&self, mark: Color32) -> Color32 {
        Self::mix(self.canvas(), mark, self.tokens.disabled_opacity)
    }

    /// `color`, [dimmed](Self::disabled) unless `enabled`.
    pub fn faded(&self, color: Color32, enabled: bool) -> Color32 {
        if enabled { color } else { self.disabled(color) }
    }

    /// `mark` on a control's fill, [dimmed with it](Self::disabled_on) unless `enabled`.
    pub fn faded_on(&self, mark: Color32, enabled: bool) -> Color32 {
        if enabled {
            mark
        } else {
            self.disabled_on(mark)
        }
    }
}

fn flavor_id() -> Id {
    Id::unique("rusty-theme-flavor")
}

/// The flavor installed in `ctx`, the reference one until [`install`] or [`set_flavor`] says.
pub fn flavor(ctx: &Context) -> Flavor {
    ctx.data(|data| data.get_temp(flavor_id()))
        .unwrap_or_default()
}

/// The installed flavor and whether the font weights are installed, read under one lock: every
/// widget asks for both, often several times a pass.
fn installed(ctx: &Context) -> (Flavor, bool) {
    ctx.data(|data| {
        (
            data.get_temp(flavor_id()).unwrap_or_default(),
            data.get_temp(crate::fonts::installed_id()).unwrap_or(false),
        )
    })
}

/// Switches the flavor: rebuilds the light and dark styles from its tokens. A style whose
/// `animation_time` is 0 keeps it: that is how the host asks for reduced motion (RC-MOTION-1.3).
pub fn set_flavor(ctx: &Context, flavor: Flavor) {
    ctx.data_mut(|data| data.insert_temp(flavor_id(), flavor));
    let weights = crate::weights_installed(ctx);
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        let still = ctx.style_of(theme).animation_time <= 0.0;
        let mut next = style(&Theme {
            weights,
            ..Theme::new(flavor, dark)
        });
        if still {
            next.animation_time = 0.0;
        }
        ctx.set_style_of(theme, next);
    }
}

/// Installs the fonts and the light and dark styles of `flavor` (RC-THEME-2.1). egui follows the
/// system theme until the host calls `ctx.set_theme`.
pub fn install(ctx: &Context, flavor: Flavor) {
    crate::install_fonts(ctx);
    set_flavor(ctx, flavor);
}
