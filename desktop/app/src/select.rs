use gpui::{
    App, ClickEvent, Context, EventEmitter, FocusHandle, KeyBinding, Render, Role, ScrollHandle,
    Subscription, Window, actions, deferred, div, prelude::*,
};

use crate::{
    theme::{FONT_UI, FS_SM, R_MD, SP_1, SP_2, SP_5, Theme},
    widgets::{ButtonKind, button},
};

const KEY_CONTEXT: &str = "PapercastSelect";
actions!(select, [Previous, Next, Close, Space]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", Previous, Some(KEY_CONTEXT)),
        KeyBinding::new("down", Next, Some(KEY_CONTEXT)),
        KeyBinding::new("escape", Close, Some(KEY_CONTEXT)),
        KeyBinding::new("space", Space, Some(KEY_CONTEXT)),
    ]);
}

#[derive(PartialEq, Eq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

pub struct SelectChanged(pub String);

pub struct Select {
    options: Vec<SelectOption>,
    selected: String,
    active: Option<usize>,
    disabled: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    blur: Option<Subscription>,
}

impl EventEmitter<SelectChanged> for Select {}

impl Select {
    pub fn new(
        options: Vec<SelectOption>,
        selected: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            options,
            selected: selected.into(),
            active: None,
            disabled: false,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            blur: None,
        }
    }

    pub fn set_options(&mut self, options: Vec<SelectOption>, cx: &mut Context<Self>) {
        if self.options != options {
            self.options = options;
            self.active = None;
            cx.notify();
        }
    }

    pub fn set_selected(&mut self, value: &str, cx: &mut Context<Self>) {
        if self.selected != value {
            self.selected = value.to_owned();
            self.active = None;
            cx.notify();
        }
    }

    pub fn selected(&self) -> &str {
        &self.selected
    }

    pub fn set_disabled(&mut self, disabled: bool) -> bool {
        let changed = self.disabled != disabled;
        self.disabled = disabled;
        if disabled {
            self.active = None;
        }
        changed
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.active.take().is_some() {
            cx.notify();
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if !self.disabled && !self.options.is_empty() {
            let index = option_index(&self.options, self.selected()).unwrap_or(0);
            self.active = Some(index);
            self.scroll.scroll_to_item(index);
            cx.notify();
        }
    }

    fn move_active(&mut self, direction: isize, cx: &mut Context<Self>) {
        if let Some(index) = self.active {
            let next = move_index(index, direction, self.options.len());
            self.active = Some(next);
            self.scroll.scroll_to_item(next);
            cx.notify();
        } else {
            self.open(cx);
        }
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.disabled || self.active.is_none() {
            return;
        }
        let Some(option) = self.options.get(index) else {
            return;
        };
        let value = option.value.clone();
        self.close(cx);
        if value != self.selected {
            self.set_selected(&value, cx);
            cx.emit(SelectChanged(value));
        }
    }
}

impl Render for Select {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.blur.is_none() {
            self.blur = Some(cx.on_blur(&self.focus, window, |this, _, cx| this.close(cx)));
        }
        let ui = cx.global::<Theme>().colors();
        let active = self.active;
        let label = option_index(&self.options, self.selected())
            .map_or(self.selected(), |index| self.options[index].label.as_str());
        let disabled = self.disabled || self.options.is_empty();

        button("select", "", ButtonKind::Secondary, disabled, ui)
            .relative()
            .role(Role::ComboBox)
            .aria_label(label.to_owned())
            .aria_expanded(active.is_some())
            .w_full()
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_between()
                    .gap(SP_2)
                    .child(div().min_w_0().truncate().child(label.to_owned()))
                    .child(div().flex_none().child("▾")),
            )
            .when(!disabled, |el| {
                el.track_focus(&self.focus)
                    .key_context(KEY_CONTEXT)
                    .on_action(cx.listener(|this, _: &Previous, _, cx| this.move_active(-1, cx)))
                    .on_action(cx.listener(|this, _: &Next, _, cx| this.move_active(1, cx)))
                    .on_action(cx.listener(|this, _: &Space, _, cx| {
                        if let Some(index) = this.active {
                            this.choose(index, cx);
                        } else {
                            this.open(cx);
                        }
                    }))
                    .when(active.is_some(), |el| {
                        el.on_action(cx.listener(|this, _: &Close, _, cx| this.close(cx)))
                    })
                    .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                        this.focus.focus(window, cx);
                        match (this.active, event) {
                            (Some(index), ClickEvent::Keyboard(_)) => this.choose(index, cx),
                            (Some(_), _) => this.close(cx),
                            (None, _) => this.open(cx),
                        }
                    }))
            })
            .children(active.map(|active| {
                deferred(
                    // Include the trigger in the outside-click bounds without occluding it.
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .pt(SP_5 + R_MD + SP_1)
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
                        .child(
                            div()
                                .id("select-options")
                                .role(Role::ListBox)
                                .occlude()
                                .rounded(R_MD)
                                .border_1()
                                .border_color(ui.line)
                                .bg(ui.bg)
                                .font_family(FONT_UI)
                                .text_size(FS_SM)
                                .text_color(ui.text)
                                .max_h((SP_5 + R_MD) * 4.0)
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .children(self.options.iter().enumerate().map(
                                    |(index, option)| {
                                        let selected = option.value == self.selected;
                                        div()
                                            .id(("select-option", index))
                                            .role(Role::ListBoxOption)
                                            .aria_label(option.label.clone())
                                            .aria_selected(selected)
                                            .when(index == active, |el| {
                                                el.bg(ui.rail).aria_active_descendant()
                                            })
                                            .hover(|style| style.bg(ui.rail))
                                            .min_h(SP_5 + R_MD)
                                            .flex()
                                            .items_center()
                                            .gap(SP_1)
                                            .px(SP_2)
                                            .cursor_pointer()
                                            .child(
                                                div()
                                                    .w(SP_2 * 2.0)
                                                    .flex_none()
                                                    .child(if selected { "✓" } else { "" }),
                                            )
                                            .child(div().min_w_0().child(option.label.clone()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.choose(index, cx)
                                            }))
                                    },
                                )),
                        ),
                )
                .with_priority(3)
            }))
    }
}

fn option_index(options: &[SelectOption], value: &str) -> Option<usize> {
    options.iter().position(|option| option.value == value)
}

fn move_index(index: usize, direction: isize, len: usize) -> usize {
    index
        .saturating_add_signed(direction)
        .min(len.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_movement_stays_in_bounds() {
        assert_eq!(move_index(0, -1, 3), 0);
        assert_eq!(move_index(0, 1, 3), 1);
        assert_eq!(move_index(2, 1, 3), 2);
        assert_eq!(move_index(0, 1, 0), 0);
    }

    #[test]
    fn missing_selection_has_no_matching_option() {
        let options = [SelectOption {
            value: "one".into(),
            label: "One".into(),
        }];
        assert_eq!(option_index(&options, "one"), Some(0));
        assert_eq!(option_index(&options, "missing"), None);
    }
}
