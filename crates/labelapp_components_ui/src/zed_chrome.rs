use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Uppercase Zed-style section heading (30px aligned) with optional trailing control.
#[derive(IntoElement)]
pub struct ZedSectionHeader {
    title: SharedString,
    trailing: Option<AnyElement>,
}

impl ZedSectionHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            trailing: None,
        }
    }

    pub fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing = Some(el.into_any_element());
        self
    }
}

impl RenderOnce for ZedSectionHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .w_full()
            .h(px(30.))
            .px_3()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.muted)
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(self.title),
            )
            .when_some(self.trailing, |this, trailing| this.child(trailing))
    }
}

/// Hairline-bordered compact card/group inside sidebars and inspectors.
#[derive(IntoElement)]
pub struct ZedPanel {
    children: Vec<AnyElement>,
}

impl ZedPanel {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.children.push(el.into_any_element());
        self
    }
}

impl Default for ZedPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for ZedPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .w_full()
            .rounded(px(5.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .children(self.children)
    }
}

/// Horizontal label + control row for inspector and block settings.
#[derive(IntoElement)]
pub struct ZedPropertyRow {
    label: SharedString,
    control: AnyElement,
}

impl ZedPropertyRow {
    pub fn new(label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            label: label.into(),
            control: control.into_any_element(),
        }
    }
}

impl RenderOnce for ZedPropertyRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .w_full()
            .min_h(px(30.))
            .px_2p5()
            .py_1()
            .gap_2()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .flex_shrink_0()
                    .child(self.label),
            )
            .child(self.control)
    }
}

/// Compact pill badge with optional semantic status dot.
#[derive(IntoElement)]
pub struct ZedBadge {
    label: SharedString,
    dot_color: Option<Hsla>,
    mono: bool,
}

impl ZedBadge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            dot_color: None,
            mono: false,
        }
    }

    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot_color = Some(color);
        self
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

impl RenderOnce for ZedBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .px_2()
            .py_0p5()
            .gap_1p5()
            .items_center()
            .rounded(px(4.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .text_xs()
            .text_color(theme.foreground)
            .when(self.mono, |this| this.font_family(theme.mono_font_family.clone()))
            .when_some(self.dot_color, |this, color| {
                this.child(div().size(px(6.)).rounded_full().bg(color))
            })
            .child(self.label)
    }
}
