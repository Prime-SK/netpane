use gpui::{div, prelude::*, px, rgb, svg, AnyElement};

use crate::assets::Icon;
use crate::theme::Palette;

/// Crisp, zero-texture multi-color 16x11 country flag badge built with GPU quads,
/// plus Home (LAN) and Globe fallbacks. Sharp at every Windows DPI scale.
pub fn country_flag(code: Option<&str>, is_lan: bool, p: Palette) -> AnyElement {
    if is_lan {
        return svg()
            .path(Icon::Home.path())
            .size(px(13.0))
            .text_color(p.text_secondary)
            .into_any_element();
    }

    let Some(raw) = code else {
        return svg()
            .path(Icon::Globe.path())
            .size(px(13.0))
            .text_color(p.text_secondary)
            .into_any_element();
    };
    let cc = raw.trim().to_ascii_uppercase();
    if cc.len() != 2 {
        return svg()
            .path(Icon::Globe.path())
            .size(px(13.0))
            .text_color(p.text_secondary)
            .into_any_element();
    }

    let box_frame = || {
        div()
            .relative()
            .w(px(16.0))
            .h(px(11.0))
            .rounded(px(2.0))
            .overflow_hidden()
            .flex_shrink_0()
    };

    match cc.as_str() {
        "US" => box_frame()
            .bg(rgb(0xb91c1c))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left_0()
                    .right_0()
                    .h(px(1.8))
                    .bg(rgb(0xf8fafc)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(5.5))
                    .left_0()
                    .right_0()
                    .h(px(1.8))
                    .bg(rgb(0xf8fafc)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(9.0))
                    .left_0()
                    .right_0()
                    .h(px(1.8))
                    .bg(rgb(0xf8fafc)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(7.0))
                    .h(px(6.0))
                    .bg(rgb(0x1d4ed8)),
            )
            .into_any_element(),
        "SG" => box_frame()
            .flex()
            .flex_col()
            .child(div().h(px(5.5)).w_full().bg(rgb(0xdc2626)))
            .child(div().h(px(5.5)).w_full().bg(rgb(0xf8fafc)))
            .child(
                div()
                    .absolute()
                    .top(px(1.5))
                    .left(px(2.5))
                    .size(px(3.0))
                    .rounded_full()
                    .bg(rgb(0xf8fafc)),
            )
            .into_any_element(),
        "IN" => box_frame()
            .flex()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(0xf97316)))
            .child(div().flex_1().w_full().bg(rgb(0xf8fafc)))
            .child(div().flex_1().w_full().bg(rgb(0x16a34a)))
            .child(
                div()
                    .absolute()
                    .top(px(4.2))
                    .left(px(6.7))
                    .size(px(2.6))
                    .rounded_full()
                    .bg(rgb(0x1d4ed8)),
            )
            .into_any_element(),
        "LK" => box_frame()
            .bg(rgb(0xeab308))
            .child(
                div()
                    .absolute()
                    .top(px(1.0))
                    .left(px(1.0))
                    .w(px(2.0))
                    .h(px(9.0))
                    .bg(rgb(0x15803d)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(1.0))
                    .left(px(3.2))
                    .w(px(2.0))
                    .h(px(9.0))
                    .bg(rgb(0xea580c)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(1.0))
                    .left(px(6.0))
                    .w(px(9.0))
                    .h(px(9.0))
                    .bg(rgb(0x881337)),
            )
            .into_any_element(),
        "DE" => box_frame()
            .flex()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(0x18181b)))
            .child(div().flex_1().w_full().bg(rgb(0xdc2626)))
            .child(div().flex_1().w_full().bg(rgb(0xfacc15)))
            .into_any_element(),
        "FR" => box_frame()
            .flex()
            .flex_row()
            .child(div().flex_1().h_full().bg(rgb(0x1d4ed8)))
            .child(div().flex_1().h_full().bg(rgb(0xf8fafc)))
            .child(div().flex_1().h_full().bg(rgb(0xdc2626)))
            .into_any_element(),
        "NL" => box_frame()
            .flex()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(0xb91c1c)))
            .child(div().flex_1().w_full().bg(rgb(0xf8fafc)))
            .child(div().flex_1().w_full().bg(rgb(0x1d4ed8)))
            .into_any_element(),
        "GB" => box_frame()
            .bg(rgb(0x1e3a8a))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(6.5))
                    .w(px(3.0))
                    .bg(rgb(0xf8fafc)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(4.0))
                    .h(px(3.0))
                    .bg(rgb(0xf8fafc)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(7.2))
                    .w(px(1.6))
                    .bg(rgb(0xdc2626)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(4.7))
                    .h(px(1.6))
                    .bg(rgb(0xdc2626)),
            )
            .into_any_element(),
        "IE" => box_frame()
            .flex()
            .flex_row()
            .child(div().flex_1().h_full().bg(rgb(0x16a34a)))
            .child(div().flex_1().h_full().bg(rgb(0xf8fafc)))
            .child(div().flex_1().h_full().bg(rgb(0xf97316)))
            .into_any_element(),
        "JP" => box_frame()
            .bg(rgb(0xf8fafc))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(5.5)).rounded_full().bg(rgb(0xdc2626)))
            .into_any_element(),
        "CA" => box_frame()
            .flex()
            .flex_row()
            .child(div().w(px(4.0)).h_full().bg(rgb(0xdc2626)))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(rgb(0xf8fafc))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(3.5)).rounded_full().bg(rgb(0xdc2626))),
            )
            .child(div().w(px(4.0)).h_full().bg(rgb(0xdc2626)))
            .into_any_element(),
        "EU" => box_frame()
            .bg(rgb(0x1d4ed8))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(6.0))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(0xfacc15)),
            )
            .into_any_element(),
        _ => div()
            .px(px(4.0))
            .py(px(1.0))
            .rounded(px(3.0))
            .bg(p.bg_hover)
            .border_1()
            .border_color(p.border_subtle)
            .text_size(px(9.5))
            .text_color(p.text_secondary)
            .child(cc)
            .into_any_element(),
    }
}
