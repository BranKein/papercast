use gpui::IntoElement;

use crate::theme::Colors;

// slot: pc-xmi.10 replaces this placeholder.
pub fn render(c: &Colors) -> impl IntoElement {
    super::placeholder("라이브러리", c)
}
