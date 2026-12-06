use crate::theme::AppTokens;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_core::{BlockKind, LabelBlock};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One ordered strip block row inside the left Blocks list (`46px` tall).
#[derive(IntoElement)]
pub struct BlockListRow {
    id: ElementId,
    index: usize,
    total: usize,
    block: LabelBlock,
    selected: bool,
    on_select: ClickHandler,
    on_move_up: ClickHandler,
    on_move_down: ClickHandler,
    on_toggle_enabled: ClickHandler,
    on_delete: ClickHandler,
}

impl BlockListRow {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        index: usize,
        total: usize,
        block: LabelBlock,
        selected: bool,
        on_select: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_move_up: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_move_down: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_toggle_enabled: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: ElementId::Name(format!("block-row-{}", block.id).into()),
            index,
            total,
            block,
            selected,
            on_select: Box::new(on_select),
            on_move_up: Box::new(on_move_up),
            on_move_down: Box::new(on_move_down),
            on_toggle_enabled: Box::new(on_toggle_enabled),
            on_delete: Box::new(on_delete),
        }
    }
}

fn block_icon(kind: &BlockKind) -> IconName {
    match kind {
        BlockKind::Text { .. } => IconName::CaseSensitive,
        BlockKind::QrCode { .. } => IconName::QrCode,
        BlockKind::Barcode { .. } => IconName::Barcode,
        BlockKind::Image { .. } => IconName::Image,
        BlockKind::Spacer { cut_mark: true, .. } => IconName::Scissors,
        BlockKind::Spacer { .. } => IconName::MoveHorizontal,
    }
}

fn block_title(kind: &BlockKind) -> &'static str {
    match kind {
        BlockKind::Text { .. } => "Text",
        BlockKind::QrCode { .. } => "QR Code",
        BlockKind::Barcode { .. } => "Barcode",
        BlockKind::Image { .. } => "Image",
        BlockKind::Spacer { cut_mark: true, .. } => "Cut Spacer",
        BlockKind::Spacer { .. } => "Spacer",
    }
}

fn block_summary(kind: &BlockKind) -> String {
    match kind {
        BlockKind::Text {
            content,
            font_family,
            font_size_px,
            ..
        } => {
            let first = content.lines().next().unwrap_or("").trim();
            let preview = if first.is_empty() { "(empty)" } else { first };
            let size_lbl = match font_size_px {
                Some(px) => format!("{px:.0}px"),
                None => "Auto".to_string(),
            };
            let short_font = font_family.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
            format!("{preview} · {short_font} {size_lbl}")
        }
        BlockKind::Barcode {
            data, symbology, ..
        } => {
            let sym = match symbology {
                labelapp_core::BarcodeSymbology::Code128 => "Code128",
                labelapp_core::BarcodeSymbology::Code39 => "Code39",
                labelapp_core::BarcodeSymbology::Ean13 => "EAN13",
            };
            if data.trim().is_empty() {
                format!("{sym} · (empty)")
            } else {
                format!("{sym} · {}", data.trim())
            }
        }
        BlockKind::Spacer {
            width_mm,
            cut_mark: true,
        } => format!("{width_mm:.1} mm · Cut Mark"),
        BlockKind::Spacer { width_mm, .. } => format!("{width_mm:.1} mm · Gap"),
        _ => kind.summary(),
    }
}

impl RenderOnce for BlockListRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let bg = if self.selected {
            tokens.active_row_bg
        } else {
            tokens.panel_bg
        };
        let block_id = self.block.id;
        let enabled = self.block.enabled;
        let title = block_title(&self.block.kind);
        let summary = block_summary(&self.block.kind);
        let icon = block_icon(&self.block.kind);

        let icon_btn = |btn_id: (&'static str, u64),
                        icon_name: IconName,
                        disabled: bool,
                        tooltip_text: &'static str,
                        handler: ClickHandler| {
            div()
                .id(btn_id)
                .w(px(16.))
                .h(px(18.))
                .rounded(px(3.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.5))
                .text_color(if disabled {
                    tokens.muted.alpha(0.35)
                } else {
                    tokens.muted
                })
                .when(!disabled, |this| {
                    this.cursor_pointer()
                        .hover(|s| s.bg(tokens.control_bg).text_color(tokens.text))
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tooltip_text)
                                .build(window, cx)
                        })
                        .on_click(move |e, w, cx| handler(e, w, cx))
                })
                .child(icon_name)
        };

        h_flex()
            .id(self.id)
            .w_full()
            .h(px(46.))
            .relative()
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(8.))
            .items_center()
            .bg(bg)
            .border_b_1()
            .border_color(tokens.hairline)
            .hover(|s| {
                if self.selected {
                    s
                } else {
                    s.bg(tokens.hover_row_bg)
                }
            })
            .cursor_pointer()
            .on_click(self.on_select)
            .when(self.selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .bottom(px(0.))
                        .w(px(2.5))
                        .bg(tokens.accent),
                )
            })
            .child(
                div()
                    .w(px(16.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.))
                    .text_color(if self.selected {
                        tokens.accent
                    } else if enabled {
                        tokens.muted
                    } else {
                        tokens.muted.alpha(0.45)
                    })
                    .child(icon),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if enabled {
                                        tokens.text
                                    } else {
                                        tokens.muted
                                    })
                                    .child(title),
                            )
                            .when(!enabled, |this| {
                                this.child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_family(tokens.mono_font.clone())
                                        .text_color(tokens.muted)
                                        .child("(off)"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.muted)
                            .truncate()
                            .child(summary),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(1.))
                    .child(icon_btn(
                        ("blk-up", block_id),
                        IconName::ArrowUp,
                        self.index == 0,
                        "Move Left / Up",
                        self.on_move_up,
                    ))
                    .child(icon_btn(
                        ("blk-dn", block_id),
                        IconName::ArrowDown,
                        self.index + 1 >= self.total,
                        "Move Right / Down",
                        self.on_move_down,
                    ))
                    .child(icon_btn(
                        ("blk-vis", block_id),
                        if enabled {
                            IconName::Eye
                        } else {
                            IconName::EyeOff
                        },
                        false,
                        if enabled { "Hide Block" } else { "Show Block" },
                        self.on_toggle_enabled,
                    ))
                    .child(icon_btn(
                        ("blk-del", block_id),
                        IconName::Close,
                        self.total <= 1,
                        "Remove Block",
                        self.on_delete,
                    )),
            )
    }
}
