//! D: queue sidebar (docked or opened from the edge tab).
use gpui::{
    InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div,
};

use crate::{
    actions::ToggleQueue,
    layout::{QUEUE_EDGE_W, QUEUE_W, QueueMode},
    theme::{Colors, FS_XS, SP_4},
};

// slot: pc-xmi.8 fills the queue content; keep the outer width and border.
pub fn panel(c: &Colors) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(QUEUE_W)
        .h_full()
        .p(SP_4)
        .bg(c.side)
        .border_l_1()
        .border_color(c.line)
        .child("D 큐 사이드바")
}

/// The thin tab shown while the queue is not docked; it opens and closes the overlay.
pub fn edge_tab(c: &Colors, mode: QueueMode) -> impl IntoElement {
    use gpui::Action as _;
    let open = mode == QueueMode::Overlay;
    div()
        .id("queue-edge-tab")
        .role(Role::Button)
        .aria_label(if open { "큐 닫기" } else { "큐 열기" })
        .aria_expanded(open)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(QUEUE_EDGE_W)
        .h_full()
        .bg(c.side)
        .border_l_1()
        .border_color(c.line)
        .text_size(FS_XS)
        .text_color(c.text_2)
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(c.selection))
        .focus_visible(|s| s.border_1().border_color(c.accent))
        .on_click(|_, window, cx| window.dispatch_action(ToggleQueue.boxed_clone(), cx))
        .child(if open { "›" } else { "‹" })
}
