//! Inline form on the library detail for fixing a paper's title, authors, year and venue.

use gpui::{Div, Entity, Pixels, div, prelude::*, px};
use papercast_service::cli::{EditFields, Item};

use crate::{
    text_area::TextArea,
    theme::{Colors, FS_SM, SP_1, SP_2, SP_3},
};

pub(super) struct Editor {
    pub id: String,
    pub error: Option<String>,
    title: Entity<TextArea>,
    authors: Entity<TextArea>,
    year: Entity<TextArea>,
    venue: Entity<TextArea>,
    original: Item,
}

impl Editor {
    pub fn new<T: 'static>(item: &Item, cx: &mut gpui::Context<T>) -> Self {
        let field = |text: &str, cx: &mut gpui::Context<T>| cx.new(|cx| TextArea::new(text, cx));
        Self {
            id: item.id.clone(),
            error: None,
            title: field(item.title.as_deref().unwrap_or(""), cx),
            authors: field(&item.authors.join("\n"), cx),
            year: field(
                &item.year.map(|year| year.to_string()).unwrap_or_default(),
                cx,
            ),
            venue: field(item.venue.as_deref().unwrap_or(""), cx),
            original: item.clone(),
        }
    }

    pub fn set_year(&self, year: &str, cx: &mut gpui::App) {
        self.year.update(cx, |input, cx| input.set_text(year, cx));
    }

    /// Only what the user changed, so a value the worker filled in meanwhile is not overwritten.
    /// `None` means nothing changed.
    pub fn fields(&self, cx: &gpui::App) -> Result<Option<EditFields>, String> {
        let mut fields = parse_fields(
            self.title.read(cx).text(),
            self.authors.read(cx).text(),
            self.year.read(cx).text(),
            self.venue.read(cx).text(),
            self.original.year,
        )?;
        let original = &self.original;
        fields
            .title
            .take_if(|title| Some(title.as_str()) == original.title.as_deref());
        fields
            .authors
            .take_if(|authors| *authors == original.authors);
        fields.year.take_if(|year| Some(*year) == original.year);
        fields
            .venue
            .take_if(|venue| venue == original.venue.as_deref().unwrap_or(""));
        let changed = fields.title.is_some()
            || fields.authors.is_some()
            || fields.year.is_some()
            || fields.venue.is_some();
        Ok(changed.then_some(fields))
    }

    /// Fields stack on one column; each wrapper has its own id so the three inputs stay apart.
    pub fn form(&self, c: &Colors) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .w_full()
            .max_w(px(520.0))
            .child(text_field("edit-title", "제목", &self.title, px(44.0), c))
            .child(text_field(
                "edit-authors",
                "저자 (한 줄에 한 명)",
                &self.authors,
                px(96.0),
                c,
            ))
            .child(text_field(
                "edit-year",
                "연도 (숫자, 지울 수는 없어요)",
                &self.year,
                px(44.0),
                c,
            ))
            .child(text_field(
                "edit-venue",
                "학회·저널 (비우면 알 수 없음)",
                &self.venue,
                px(44.0),
                c,
            ))
            .children(self.error.as_ref().map(|message| {
                div()
                    .text_size(FS_SM)
                    .text_color(c.fail_text)
                    .child(message.clone())
            }))
            .pb(SP_3)
    }
}

pub(super) fn text_field(
    id: &'static str,
    label: &'static str,
    input: &Entity<TextArea>,
    height: Pixels,
    c: &Colors,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SP_1)
        .w_full()
        .child(div().text_size(FS_SM).text_color(c.text_2).child(label))
        .child(div().id(id).w_full().h(height).child(input.clone()))
}

fn parse_fields(
    title: &str,
    authors: &str,
    year: &str,
    venue: &str,
    current_year: Option<u16>,
) -> Result<EditFields, String> {
    let metadata = parse_metadata(title, authors, year, venue)?;
    if metadata.year.is_none() && current_year.is_some() {
        return Err("연도는 바꿀 수만 있고 지울 수는 없어요".into());
    }
    Ok(EditFields {
        title: Some(metadata.title),
        authors: Some(metadata.authors),
        year: metadata.year,
        venue: Some(metadata.venue),
    })
}

pub(super) struct Metadata {
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<u16>,
    pub venue: String,
}

pub(super) fn parse_metadata(
    title: &str,
    authors: &str,
    year: &str,
    venue: &str,
) -> Result<Metadata, String> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err("제목은 비울 수 없어요".into());
    }
    let authors: Vec<String> = authors
        .lines()
        .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|name| !name.is_empty())
        .collect();
    if authors.iter().any(|name| name.contains(';')) {
        return Err("저자 이름에는 ;를 쓸 수 없어요".into());
    }
    let year = match year.trim() {
        "" => None,
        text => match text.parse::<u16>() {
            Ok(year) if (1000..=2999).contains(&year) => Some(year),
            _ => return Err("연도는 1000~2999 사이 숫자로 적어 주세요".into()),
        },
    };
    Ok(Metadata {
        title,
        authors,
        year,
        venue: venue.split_whitespace().collect::<Vec<_>>().join(" "),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_names_and_sends_empty_lists_to_clear() {
        let fields = parse_fields(
            " My  Paper ",
            " Ada  Kim \n\n Bo Lee ",
            "2024",
            " IC\nML ",
            None,
        )
        .unwrap();
        assert_eq!(
            fields.authors,
            Some(vec!["Ada Kim".into(), "Bo Lee".into()])
        );
        assert_eq!(fields.title.as_deref(), Some("My Paper"));
        assert_eq!(fields.year, Some(2024));
        assert_eq!(fields.venue.as_deref(), Some("IC ML"));
        let cleared = parse_fields("T", "", "", "", None).unwrap();
        assert_eq!(cleared.authors, Some(vec![]));
        assert_eq!((cleared.year, cleared.venue.as_deref()), (None, Some("")));
    }

    #[test]
    fn rejects_values_the_worker_would_misread() {
        assert!(parse_fields(" ", "", "", "", None).is_err());
        assert!(parse_fields("T", "A; B", "", "", None).is_err());
        for year in ["abc", "999", "3000", "-1"] {
            assert!(parse_fields("T", "", year, "", None).is_err(), "{year}");
        }
        assert!(parse_fields("T", "", "", "", Some(2020)).is_err());
        assert!(parse_fields("T", "", "2021", "", Some(2020)).is_ok());
    }
}
