use std::sync::{Arc, OnceLock};

use gpui::{hsla, point, px, rgb, BoxShadow, Font, FontFeatures, FontWeight, Hsla, Styled};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppTheme {
    #[default]
    Dark,
    Light,
}

impl AppTheme {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub fn palette(self) -> Palette {
        match self {
            Self::Dark => dark_palette(),
            Self::Light => light_palette(),
        }
    }
}

/// Exact color tokens mirrored from `apps/desktop/src/styles/tokens.css`,
/// using crisp graphite neutrals and calm hairlines.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_app: Hsla,
    pub bg_header: Hsla,
    pub bg_subbar: Hsla,
    pub bg_panel: Hsla,
    pub bg_canvas: Hsla,
    pub bg_hover: Hsla,
    pub bg_active_pill: Hsla,
    pub bg_row_selected: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent_blue: Hsla,
    pub wave_in: Hsla,
    pub wave_out: Hsla,
    pub badge_red: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger_bg: Hsla,
    pub danger_text: Hsla,
}

pub fn dark_palette() -> Palette {
    Palette {
        bg_app: rgb(0x212124).into(),
        bg_header: rgb(0x2a2a2e).into(),
        bg_subbar: rgb(0x252529).into(),
        bg_panel: rgb(0x242428).into(),
        bg_canvas: rgb(0x1f1f22).into(),
        bg_hover: rgb(0x323237).into(),
        bg_active_pill: rgb(0x35353b).into(),
        bg_row_selected: rgb(0x265c96).into(),
        border_subtle: rgb(0x343439).into(),
        border_strong: rgb(0x45454c).into(),
        text_primary: rgb(0xeeeef2).into(),
        text_secondary: rgb(0xa6a6b0).into(),
        text_muted: rgb(0x787884).into(),
        accent_blue: rgb(0x3b82f6).into(),
        wave_in: rgb(0xe5b81a).into(),
        wave_out: rgb(0xe03568).into(),
        badge_red: rgb(0xdc2626).into(),
        success: rgb(0x22c55e).into(),
        warning: rgb(0xf59e0b).into(),
        danger_bg: rgb(0xe81123).into(),
        danger_text: rgb(0xf87171).into(),
    }
}

pub fn light_palette() -> Palette {
    Palette {
        bg_app: rgb(0xf3f4f6).into(),
        bg_header: rgb(0xffffff).into(),
        bg_subbar: rgb(0xf8f9fa).into(),
        bg_panel: rgb(0xffffff).into(),
        bg_canvas: rgb(0xf9fafb).into(),
        bg_hover: rgb(0xeef0f3).into(),
        bg_active_pill: rgb(0xe5e8ed).into(),
        bg_row_selected: rgb(0x2563eb).into(),
        border_subtle: rgb(0xe2e5ea).into(),
        border_strong: rgb(0xcfd5dd).into(),
        text_primary: rgb(0x18181b).into(),
        text_secondary: rgb(0x52525b).into(),
        text_muted: rgb(0x71717a).into(),
        accent_blue: rgb(0x3b82f6).into(),
        wave_in: rgb(0xd99b06).into(),
        wave_out: rgb(0xdc2660).into(),
        badge_red: rgb(0xdc2626).into(),
        success: rgb(0x16a34a).into(),
        warning: rgb(0xd97706).into(),
        danger_bg: rgb(0xe81123).into(),
        danger_text: rgb(0xdc2626).into(),
    }
}

/// Native Windows 11 ClearType UI font with OpenType tabular numerals (`tnum`)
/// so byte counts and clock timestamps never jitter horizontally.
pub fn ui_font_features() -> FontFeatures {
    static FEATURES: OnceLock<FontFeatures> = OnceLock::new();
    FEATURES
        .get_or_init(|| FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)])))
        .clone()
}

pub fn ui_font_at(weight: FontWeight) -> Font {
    Font {
        family: "Segoe UI".into(),
        features: ui_font_features(),
        weight,
        ..Font::default()
    }
}

pub trait UiFont: Styled + Sized {
    fn ui_font(mut self) -> Self {
        let style = self.text_style();
        style.font_family = Some("Segoe UI".into());
        style.font_features = Some(ui_font_features());
        self
    }
}

impl<T: Styled> UiFont for T {}

/// Soft neutral elevation shadow for floating menus & popovers (zero black-box artifacts).
pub fn elev_menu(is_dark: bool) -> Vec<BoxShadow> {
    let alpha = if is_dark { 0.42 } else { 0.14 };
    vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, alpha),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(22.0),
            spread_radius: px(0.0),
            inset: false,
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, alpha * 0.5),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(6.0),
            spread_radius: px(0.0),
            inset: false,
        },
    ]
}
