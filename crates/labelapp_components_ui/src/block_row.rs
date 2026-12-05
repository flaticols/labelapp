use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_core::{BlockKind, LabelBlock};

/// One ordered strip block row inside the left Blocks list.
#[derive(IntoElement)]
pub struct BlockListRow {
    id: ElementId,
    index: usize,
    total: usize,
    block: LabelBlock,
    selected: bool,
    on_select: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    on_move_up: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    on_move_down: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    on_toggle_enabled: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    on_delete: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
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

impl RenderOnce for BlockListRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let bg = if self.selected {
            theme.list_active
        } else {
            theme.transparent
        };
        let border_col = if self.selected {
            theme.primary
        } else {
            theme.transparent
        };
        let block_id = self.block.id;
        let enabled = self.block.enabled;
        let type_label = self.block.kind.type_label();
        let summary = self.block.kind.summary();
        let icon = block_icon(&self.block.kind);

        h_flex()
            .id(self.id)
            .w_full()
            .px_2()
            .py_1p5()
            .gap_1p5()
            .items_center()
            .border_l_2()
            .border_color(border_col)
            .bg(bg)
            .hover(|s| s.bg(theme.list_hover))
            .cursor_pointer()
            .on_click(self.on_select)
            .child(
                div()
                    .text_color(if self.selected {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    })
                    .child(icon),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if enabled {
                                        theme.foreground
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .child(type_label),
                            )
                            .when(!enabled, |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child("(off)"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(summary),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .child(
                        Button::new(("blk-up", block_id))
                            .ghost()
                            .xsmall()
                            .icon(IconName::ArrowUp)
                            .disabled(self.index == 0)
                            .tooltip("Move Left / Up")
                            .on_click(self.on_move_up),
                    )
                    .child(
                        Button::new(("blk-dn", block_id))
                            .ghost()
                            .xsmall()
                            .icon(IconName::ArrowDown)
                            .disabled(self.index + 1 >= self.total)
                            .tooltip("Move Right / Down")
                            .on_click(self.on_move_down),
                    )
                    .child(
                        Button::new(("blk-vis", block_id))
                            .ghost()
                            .xsmall()
                            .icon(if enabled {
                                IconName::Eye
                            } else {
                                IconName::EyeOff
                            })
                            .tooltip(if enabled { "Hide Block" } else { "Show Block" })
                            .on_click(self.on_toggle_enabled),
                    )
                    .child(
                        Button::new(("blk-del", block_id))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Trash)
                            .disabled(self.total <= 1)
                            .tooltip("Remove Block")
                            .on_click(self.on_delete),
                    ),
            )
    }
}
