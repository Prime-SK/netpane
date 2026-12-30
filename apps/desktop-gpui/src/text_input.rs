use gpui::{
    div, hsla, prelude::*, px, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, Render, Window,
};

use crate::helpers::{copy_to_clipboard, read_from_clipboard};
use crate::theme::AppTheme;

/// Emitted when the user presses Enter inside a [`SimpleInput`].
#[derive(Debug, Clone, Copy)]
pub struct InputSubmit;

/// Emitted whenever the text value inside a [`SimpleInput`] changes.
#[derive(Debug, Clone, Copy)]
pub struct InputChanged;

/// Lightweight, 100% original single-line text field for Netpane dialogs and inline forms.
/// Supports typing, cursor navigation, Ctrl+A / Ctrl+C / Ctrl+V, numeric filtering, and masking.
pub struct SimpleInput {
    focus_handle: FocusHandle,
    value: String,
    cursor: usize, // char index (0..=chars().count())
    selected_all: bool,
    placeholder: String,
    numeric_only: bool,
    masked: bool,
    max_len: usize,
    theme: AppTheme,
}

impl EventEmitter<InputSubmit> for SimpleInput {}
impl EventEmitter<InputChanged> for SimpleInput {}

impl Focusable for SimpleInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[allow(dead_code)]
impl SimpleInput {
    pub fn new(
        placeholder: impl Into<String>,
        initial: impl Into<String>,
        numeric_only: bool,
        theme: AppTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let val = initial.into();
        let len = val.chars().count();
        Self {
            focus_handle: cx.focus_handle(),
            value: val,
            cursor: len,
            selected_all: false,
            placeholder: placeholder.into(),
            numeric_only,
            masked: false,
            max_len: 160,
            theme,
        }
    }

    pub fn set_theme(&mut self, theme: AppTheme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    pub fn set_masked(&mut self, masked: bool, cx: &mut Context<Self>) {
        self.masked = masked;
        cx.notify();
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, val: impl Into<String>, cx: &mut Context<Self>) {
        self.value = val.into();
        self.cursor = self.value.chars().count();
        self.selected_all = false;
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    fn byte_index_for_char(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(i, _)| i)
            .unwrap_or(self.value.len())
    }

    fn insert_text(&mut self, text: &str) -> bool {
        let filtered: String = text
            .chars()
            .filter(|c| !c.is_control() && (!self.numeric_only || c.is_ascii_digit()))
            .collect();
        if filtered.is_empty() {
            return false;
        }
        if self.selected_all {
            self.value.clear();
            self.cursor = 0;
            self.selected_all = false;
        }
        let room = self.max_len.saturating_sub(self.char_len());
        if room == 0 {
            return false;
        }
        let to_insert: String = filtered.chars().take(room).collect();
        let insert_chars = to_insert.chars().count();
        let byte_idx = self.byte_index_for_char(self.cursor);
        self.value.insert_str(byte_idx, &to_insert);
        self.cursor += insert_chars;
        true
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;

        // Let Escape bubble to close parent dialogs/popovers cleanly
        if key == "escape" {
            return;
        }

        if key == "enter" {
            cx.stop_propagation();
            cx.emit(InputSubmit);
            return;
        }

        if ctrl {
            match key {
                "a" => {
                    self.selected_all = !self.value.is_empty();
                    self.cursor = self.char_len();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "c" => {
                    if !self.masked && !self.value.is_empty() {
                        let _ = copy_to_clipboard(&self.value);
                    }
                    cx.stop_propagation();
                    return;
                }
                "v" => {
                    if let Some(pasted) = read_from_clipboard() {
                        if self.insert_text(&pasted) {
                            cx.emit(InputChanged);
                            cx.notify();
                        }
                    }
                    cx.stop_propagation();
                    return;
                }
                "x" => {
                    if !self.masked && !self.value.is_empty() {
                        let _ = copy_to_clipboard(&self.value);
                        if self.selected_all {
                            self.value.clear();
                            self.cursor = 0;
                            self.selected_all = false;
                            cx.emit(InputChanged);
                            cx.notify();
                        }
                    }
                    cx.stop_propagation();
                    return;
                }
                _ => return,
            }
        }

        let mut changed = false;
        match key {
            "backspace" => {
                if self.selected_all {
                    self.value.clear();
                    self.cursor = 0;
                    self.selected_all = false;
                    changed = true;
                } else if self.cursor > 0 {
                    let start = self.byte_index_for_char(self.cursor - 1);
                    let end = self.byte_index_for_char(self.cursor);
                    self.value.replace_range(start..end, "");
                    self.cursor -= 1;
                    changed = true;
                }
                cx.stop_propagation();
            }
            "delete" => {
                if self.selected_all {
                    self.value.clear();
                    self.cursor = 0;
                    self.selected_all = false;
                    changed = true;
                } else if self.cursor < self.char_len() {
                    let start = self.byte_index_for_char(self.cursor);
                    let end = self.byte_index_for_char(self.cursor + 1);
                    self.value.replace_range(start..end, "");
                    changed = true;
                }
                cx.stop_propagation();
            }
            "left" => {
                self.selected_all = false;
                self.cursor = self.cursor.saturating_sub(1);
                cx.stop_propagation();
            }
            "right" => {
                self.selected_all = false;
                self.cursor = (self.cursor + 1).min(self.char_len());
                cx.stop_propagation();
            }
            "home" => {
                self.selected_all = false;
                self.cursor = 0;
                cx.stop_propagation();
            }
            "end" => {
                self.selected_all = false;
                self.cursor = self.char_len();
                cx.stop_propagation();
            }
            _ => {
                if !ev.keystroke.modifiers.alt {
                    if let Some(ref ch) = ev.keystroke.key_char {
                        changed = self.insert_text(ch);
                        cx.stop_propagation();
                    }
                }
            }
        }

        if changed {
            cx.emit(InputChanged);
        }
        cx.notify();
    }
}

impl Render for SimpleInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let focused = self.focus_handle.is_focused(window);
        let display: String = if self.masked {
            "•".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        };

        let is_empty = display.is_empty();
        let split_byte = display
            .char_indices()
            .nth(self.cursor)
            .map(|(i, _)| i)
            .unwrap_or(display.len());
        let (before, after) = display.split_at(split_byte);

        let content = if is_empty {
            div()
                .flex()
                .flex_row()
                .items_center()
                .when(focused, |d| {
                    d.child(div().w(px(1.5)).h(px(14.0)).bg(p.accent_blue))
                })
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(p.text_muted)
                        .whitespace_nowrap()
                        .child(self.placeholder.clone()),
                )
        } else if self.selected_all && focused {
            div()
                .flex()
                .flex_row()
                .items_center()
                .px(px(2.0))
                .rounded(px(3.0))
                .bg(hsla(0.60, 0.85, 0.56, 0.34))
                .text_size(px(12.0))
                .text_color(p.text_primary)
                .whitespace_nowrap()
                .child(display)
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .text_size(px(12.0))
                .text_color(p.text_primary)
                .whitespace_nowrap()
                .child(before.to_string())
                .when(focused, |d| {
                    d.child(div().w(px(1.5)).h(px(14.0)).bg(p.accent_blue))
                })
                .child(after.to_string())
        };

        div()
            .id("simple-input")
            .track_focus(&self.focus_handle)
            .h(px(30.0))
            .w_full()
            .px(px(9.0))
            .rounded(px(6.0))
            .bg(p.bg_canvas)
            .border_1()
            .border_color(if focused {
                p.accent_blue
            } else {
                p.border_strong
            })
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.selected_all = false;
                    this.cursor = this.char_len();
                    window.focus(&this.focus_handle, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::on_key_down))
            .child(content)
    }
}
