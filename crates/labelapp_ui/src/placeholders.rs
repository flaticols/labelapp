use gpui_kit::component::{
    ActiveTheme as _,
    input::{InlineToken, InlineTokenContext, InputContent, InputToken},
};
use gpui_kit::{App, SharedString, Styled};
use labelapp_core::batch::{LIST_PLACEHOLDER, SEQUENCE_PLACEHOLDER};

pub(crate) fn placeholder_content(text: impl Into<SharedString>) -> InputContent {
    let text = text.into();
    text.match_indices('{')
        .filter_map(|(start, _)| {
            [SEQUENCE_PLACEHOLDER, LIST_PLACEHOLDER]
                .into_iter()
                .find(|token| text[start..].starts_with(token))
                .map(|token| (start, token))
        })
        .try_fold(
            InputContent::new(text.clone()),
            |content, (start, token)| {
                content.with_token(start..start + token.len(), InlineToken::new(token, token))
            },
        )
        .unwrap_or_else(|_| InputContent::new(text.clone()))
}

pub(crate) fn placeholder_chip(
    token: &InlineTokenContext,
    _: &mut gpui_kit::Window,
    cx: &mut App,
) -> InputToken {
    let accent = cx.theme().primary;
    if token.is_selected() {
        InputToken::new(token)
    } else {
        InputToken::new(token)
            .text_color(accent)
            .bg(accent.alpha(0.12))
            .border_color(accent.alpha(0.45))
    }
}

#[cfg(test)]
mod tests {
    use super::placeholder_content;

    #[test]
    fn highlights_known_placeholders_at_utf8_offsets_without_altering_text() {
        let text = "📦 {n}{item}\nÉtage {n} {other} {ITEM} {n";
        let content = placeholder_content(text);
        assert_eq!(content.text().as_str(), text);
        let tokens: Vec<_> = content
            .tokens()
            .iter()
            .map(|span| (&text[span.range()], span.token().text().as_str()))
            .collect();
        assert_eq!(
            tokens,
            [("{n}", "{n}"), ("{item}", "{item}"), ("{n}", "{n}")]
        );
    }
}
