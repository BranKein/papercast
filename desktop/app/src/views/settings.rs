use gpui::IntoElement;

use crate::theme::Colors;

// slot: pc-xmi.11 replaces this placeholder.
pub fn render(c: &Colors) -> impl IntoElement {
    super::placeholder("설정", c)
}
