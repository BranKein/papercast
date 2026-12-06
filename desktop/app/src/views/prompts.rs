use gpui::IntoElement;

use crate::theme::Colors;

// slot: pc-xmi.15 replaces this placeholder.
pub fn render(c: &Colors) -> impl IntoElement {
    super::placeholder("프롬프트", c)
}
