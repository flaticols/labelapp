use crate::app::{LabelAppView, RightSidebarTab, SidebarTab};
use crate::batch::render_batch;
use crate::editor::render_block_editor;
use crate::inspector::render_inspector;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::{BlockListRow, ZedSectionHeader};
use labelapp_core::BlockKind;

pub fn render_sidebar(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme().clone();
    let active_tab = view.sidebar_tab;

    v_flex()
        .size_full()
        .bg(theme.sidebar)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .child(sidebar_tabs(
            "sidebar-tabs",
            &["Blocks", "Library"],
            match active_tab {
                SidebarTab::Blocks => 0,
                SidebarTab::Library => 1,
            },
            cx.listener(|this, ix: &usize, _, cx| {
                this.sidebar_tab = if *ix == 0 {
                    SidebarTab::Blocks
                } else {
                    SidebarTab::Library
                };
                cx.notify();
            }),
            cx,
        ))
        .child(match active_tab {
            SidebarTab::Blocks => render_blocks_tab(view, cx),
            SidebarTab::Library => render_library_tab(view, cx),
        })
        .into_any_element()
}

pub fn render_right_sidebar(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme().clone();
    let active_tab = view.right_sidebar_tab;

    v_flex()
        .size_full()
        .bg(theme.sidebar)
        .border_l_1()
        .border_color(theme.sidebar_border)
        .child(sidebar_tabs(
            "right-sidebar-tabs",
            &["Block", "Inspector", "Batch"],
            match active_tab {
                RightSidebarTab::Block => 0,
                RightSidebarTab::Inspector => 1,
                RightSidebarTab::Batch => 2,
            },
            cx.listener(|this, ix: &usize, _, cx| {
                this.right_sidebar_tab = match *ix {
                    0 => RightSidebarTab::Block,
                    1 => RightSidebarTab::Inspector,
                    2 => RightSidebarTab::Batch,
                    _ => return,
                };
                cx.notify();
            }),
            cx,
        ))
        .child(match active_tab {
            RightSidebarTab::Block => render_block_editor(view, cx),
            RightSidebarTab::Inspector => render_inspector(view, cx),
            RightSidebarTab::Batch => render_batch(view, cx),
        })
        .into_any_element()
}

fn sidebar_tabs(
    id: &'static str,
    labels: &[&'static str],
    selected_index: usize,
    on_click: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    div()
        .w_full()
        .flex_shrink_0()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .child(
            TabBar::new(id)
                .small()
                .h(px(24.))
                .selected_index(selected_index)
                .on_click(on_click)
                .children(labels.iter().map(|&label| Tab::new().label(label))),
        )
}

fn render_blocks_tab(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme().clone();
    let blocks = view.design.blocks.clone();
    let total = blocks.len();
    let selected_id = view.selected_block_id;

    v_flex()
        .flex_1()
        .min_h_0()
        .child(
            ZedSectionHeader::new("STRIP BLOCKS").trailing(
                div()
                    .text_xs()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(theme.muted_foreground)
                    .child(format!("{total}")),
            ),
        )
        .child(v_flex().flex_1().min_h_0().overflow_y_scrollbar().children(
            blocks.into_iter().enumerate().map(|(index, block)| {
                let block_id = block.id;
                let is_sel = selected_id == block_id;

                let on_select = cx.listener(move |this, _, window, cx| {
                    this.select_block(block_id, window, cx);
                });
                let on_up = cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.move_block(index, -1, window, cx);
                });
                let on_down = cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.move_block(index, 1, window, cx);
                });
                let on_toggle = cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.toggle_block_enabled(block_id, window, cx);
                });
                let on_del = cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.remove_block(block_id, window, cx);
                });

                BlockListRow::new(
                    index, total, block, is_sel, on_select, on_up, on_down, on_toggle, on_del,
                )
            }),
        ))
        .child(
            v_flex()
                .p_2()
                .gap_1p5()
                .border_t_1()
                .border_color(theme.sidebar_border)
                .bg(theme.sidebar)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child("ADD BLOCK"),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(
                            Button::new("add-text-blk")
                                .secondary()
                                .xsmall()
                                .icon(IconName::CaseSensitive)
                                .label("Text")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_block(BlockKind::default_text(), window, cx);
                                })),
                        )
                        .child(
                            Button::new("add-qr-blk")
                                .secondary()
                                .xsmall()
                                .icon(IconName::QrCode)
                                .label("QR")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_block(BlockKind::default_qr(), window, cx);
                                })),
                        )
                        .child(
                            Button::new("add-barcode-blk")
                                .secondary()
                                .xsmall()
                                .icon(IconName::Barcode)
                                .label("Barcode")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_block(BlockKind::default_barcode(), window, cx);
                                })),
                        )
                        .child(
                            Button::new("add-image-blk")
                                .secondary()
                                .xsmall()
                                .icon(IconName::Image)
                                .label("Image")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_block(BlockKind::default_image(), window, cx);
                                })),
                        )
                        .child(
                            Button::new("add-spacer-blk")
                                .secondary()
                                .xsmall()
                                .icon(IconName::MoveHorizontal)
                                .label("Spacer")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_block(BlockKind::default_spacer(), window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn render_library_tab(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme().clone();
    let templates = view.templates.clone();
    let history = view.history.clone();

    v_flex()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .child(
            ZedSectionHeader::new("SAVED TEMPLATES").trailing(
                Button::new("sidebar-save-tpl")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Save)
                    .label("Save")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_save_template_dialog(window, cx);
                    })),
            ),
        )
        .child(v_flex().children(templates.into_iter().map(|tpl| {
            let slug = tpl.slug.clone();
            let slug_del = tpl.slug.clone();
            h_flex()
                .id(ElementId::Name(format!("tpl-{}", tpl.slug).into()))
                .w_full()
                .px_2p5()
                .py_1p5()
                .gap_2()
                .items_center()
                .justify_between()
                .hover(|s| s.bg(theme.list_hover))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.load_template(&slug, window, cx);
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .truncate()
                                .child(tpl.name),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "{}mm · {} blk",
                                    tpl.tape_width_mm, tpl.block_count
                                )),
                        ),
                )
                .child(
                    Button::new(ElementId::Name(format!("tpl-del-{}", slug_del).into()))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Trash)
                        .tooltip("Delete Template")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.delete_template(&slug_del, window, cx);
                        })),
                )
        })))
        .child(ZedSectionHeader::new("RECENT PRINTS"))
        .when(history.is_empty(), |this| {
            this.child(
                div()
                    .p_3()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("No print jobs recorded yet."),
            )
        })
        .child(v_flex().children(history.into_iter().take(20).map(|entry| {
            let design = entry.design.clone();
            let time_str = entry.printed_at.format("%m/%d %H:%M").to_string();
            h_flex()
                .id(ElementId::Name(format!("hist-{}", entry.id).into()))
                .w_full()
                .px_2p5()
                .py_1p5()
                .gap_2()
                .items_center()
                .hover(|s| s.bg(theme.list_hover))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.restore_design(design.clone(), window, cx);
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.foreground)
                                .truncate()
                                .child(entry.summary),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "{time_str} · {}mm · {}×",
                                    entry.tape.width_mm, entry.label_count
                                )),
                        ),
                )
        })))
        .into_any_element()
}
