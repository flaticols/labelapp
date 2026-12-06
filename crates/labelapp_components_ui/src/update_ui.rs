use crate::theme::{AppTokens, ui_text_size};
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;

type ActionHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Visual mode for [`UpdateTitlebarControl`], aligned with `TitleBar` in `design/LabelApp.skala`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateTitlebarKind {
    /// An update is available and can be downloaded from the title bar.
    Available { version: String },
    /// The update archive is actively downloading.
    Downloading {
        version: String,
        percent: Option<u8>,
    },
    /// The update is staged and verified; clicking applies it and restarts LabelApp.
    ReadyToRestart { version: String },
}

/// Titlebar action pill placed immediately before `Save`, matching `UpdateRestartBtn` in Skala.
#[derive(IntoElement)]
pub struct UpdateTitlebarControl {
    kind: UpdateTitlebarKind,
    on_click: ActionHandler,
}

impl UpdateTitlebarControl {
    pub fn new(
        kind: UpdateTitlebarKind,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            kind,
            on_click: Rc::new(on_click),
        }
    }
}

impl RenderOnce for UpdateTitlebarControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let on_click = self.on_click;

        let (bg, hover_bg, border_color, icon, icon_color, label, interactive) = match &self.kind
        {
            UpdateTitlebarKind::ReadyToRestart { .. } => {
                let (bg, hover_bg, border) = if tokens.is_dark {
                    (rgb(0x18241c), rgb(0x1f3024), rgba(0x7fcf8a55))
                } else {
                    (rgb(0xeaf4eb), rgb(0xdceddf), rgba(0x569c5b66))
                };
                (
                    bg,
                    hover_bg,
                    border,
                    IconName::RefreshCw,
                    tokens.success,
                    "Update & Restart".to_string(),
                    true,
                )
            }
            UpdateTitlebarKind::Downloading { percent, .. } => {
                let (bg, border) = if tokens.is_dark {
                    (rgb(0x18202c), rgba(0x8ab4f855))
                } else {
                    (rgb(0xeef2fc), rgba(0x5c78e266))
                };
                let label = match percent {
                    Some(pct) => format!("Updating {pct}%"),
                    None => "Updating…".to_string(),
                };
                (
                    bg,
                    bg,
                    border,
                    IconName::Download,
                    tokens.info,
                    label,
                    false,
                )
            }
            UpdateTitlebarKind::Available { version } => {
                let (bg, hover_bg, border) = if tokens.is_dark {
                    (rgb(0x18202c), rgb(0x202b3b), rgba(0x8ab4f855))
                } else {
                    (rgb(0xeef2fc), rgb(0xe1e8fa), rgba(0x5c78e266))
                };
                (
                    bg,
                    hover_bg,
                    border,
                    IconName::CircleArrowDown,
                    tokens.info,
                    format!("Update v{version}"),
                    true,
                )
            }
        };

        h_flex()
            .id("tb-update-control")
            .h(px(24.))
            .px(px(10.))
            .gap(px(5.))
            .items_center()
            .rounded(px(5.))
            .bg(bg)
            .border_1()
            .border_color(border_color)
            .when(interactive, |this| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(move |_, window, cx| on_click(window, cx))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(12.))
                    .text_color(icon_color)
                    .child(icon),
            )
            .child(
                div()
                    .text_size(ui_text_size(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tokens.text)
                    .whitespace_nowrap()
                    .child(label),
            )
    }
}

/// Action button row for the `Update Available` notification card (`Download & Install` + `Later`),
/// matching `UpdateNotification` in `design/LabelApp.skala`.
#[derive(IntoElement)]
pub struct UpdateNoticeActions {
    on_install: ActionHandler,
    on_later: ActionHandler,
}

impl UpdateNoticeActions {
    pub fn new(
        on_install: impl Fn(&mut Window, &mut App) + 'static,
        on_later: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            on_install: Rc::new(on_install),
            on_later: Rc::new(on_later),
        }
    }
}

impl RenderOnce for UpdateNoticeActions {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let primary_hover = if tokens.is_dark {
            rgb(0xe1b4c5)
        } else {
            rgb(0x4a67d6)
        };
        let on_install = self.on_install;
        let on_later = self.on_later;

        h_flex()
            .pt(px(8.))
            .gap(px(8.))
            .items_center()
            .child(
                h_flex()
                    .id("update-notif-install")
                    .h(px(24.))
                    .px(px(12.))
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .bg(tokens.accent)
                    .text_color(tokens.accent_fg)
                    .text_size(ui_text_size(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(move |style| style.bg(primary_hover))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        on_install(window, cx);
                    })
                    .child("Download & Install"),
            )
            .child(
                h_flex()
                    .id("update-notif-later")
                    .h(px(24.))
                    .px(px(12.))
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .bg(tokens.control_bg)
                    .border_1()
                    .border_color(tokens.border)
                    .text_color(tokens.text)
                    .text_size(ui_text_size(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(move |style| style.bg(tokens.hover_row_bg))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        on_later(window, cx);
                    })
                    .child("Later"),
            )
    }
}
