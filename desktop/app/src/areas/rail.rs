//! B: the four destinations (⌘1~4) and the collapse button.
use gpui::{
    Div, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled,
    div, prelude::*,
};

use crate::{
    actions::{self, ToggleRail},
    layout::{Layout, RailMode},
    route::Route,
    theme::{Colors, FS_MD, FS_SM, R_MD, SP_1, SP_2, SP_3},
};

pub fn render(c: &Colors, current: Route, layout: Layout) -> impl IntoElement {
    let icons = layout.rail == RailMode::Icons;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(layout.rail_width())
        .gap(SP_1)
        .p(SP_2)
        .bg(c.rail)
        .border_r_1()
        .border_color(c.line)
        .children(
            Route::RAIL
                .into_iter()
                .map(|route| item(c, route, route == current, icons)),
        )
        .child(div().flex_1())
        .child(collapse_button(c, icons))
}

fn row(c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap(SP_2)
        .h(SP_3 + SP_3 + SP_2)
        .px(SP_2)
        .rounded(R_MD)
        .text_size(FS_SM)
        .text_color(c.text)
}

fn item(c: &Colors, route: Route, current: bool, icons: bool) -> impl IntoElement {
    row(c)
        .id(("rail-item", route.shortcut_index()))
        .role(Role::Button)
        .aria_label(format!("{} (⌘{})", route.label(), route.shortcut_index()))
        .aria_selected(current)
        .when(icons, |el| el.justify_center())
        .when(current, |el| el.bg(c.selection))
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(c.selection))
        .focus_visible(|s| s.border_1().border_color(c.accent))
        .on_click(move |_, window, cx| window.dispatch_action(actions::go_to(route), cx))
        .child(div().flex_none().text_size(FS_MD).child(route.glyph()))
        .when(!icons, |el| el.child(div().truncate().child(route.label())))
}

fn collapse_button(c: &Colors, icons: bool) -> impl IntoElement {
    use gpui::Action as _;
    let label = if icons {
        "레일 펼치기"
    } else {
        "레일 접기"
    };
    row(c)
        .id("rail-toggle")
        .role(Role::Button)
        .aria_label(label)
        .aria_expanded(!icons)
        .text_color(c.text_2)
        .when(icons, |el| el.justify_center())
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(c.selection))
        .focus_visible(|s| s.border_1().border_color(c.accent))
        .on_click(|_, window, cx| window.dispatch_action(ToggleRail.boxed_clone(), cx))
        .child(
            div()
                .flex_none()
                .text_size(FS_MD)
                .child(if icons { "»" } else { "«" }),
        )
        .when(!icons, |el| el.child(div().truncate().child("접기")))
}
