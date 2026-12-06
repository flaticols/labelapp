use crate::app::{LabelAppView, SidebarTab};
use crate::batch::render_batch_folder;
use crate::editor::render_block_folder;
use crate::inspector::{
    render_actions_folder, render_margins_folder, render_print_job_folder,
    render_tape_stock_folder, render_telemetry_folder,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::{AppTokens, BlockListRow, TweakTabBar};
use labelapp_core::BlockKind;

pub fn render_sidebar(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let tokens = AppTokens::from_theme(cx.theme());
    let active_tab = view.sidebar_tab;
    let entity = cx.entity().clone();

    v_flex()
        .size_full()
        .bg(tokens.panel_bg)
        .child(TweakTabBar::new(
            "sidebar-tabs",
            vec!["Blocks".into(), "Library".into()],
            match active_tab {
                SidebarTab::Blocks => 0,
                SidebarTab::Library => 1,
            },
            move |ix, _, cx| {
                entity.update(cx, |this, cx| {
                    this.sidebar_tab = if ix == 0 {
                        SidebarTab::Blocks
                    } else {
                        SidebarTab::Library
                    };
                    cx.notify();
                });
            },
        ))
        .child(match active_tab {
            SidebarTab::Blocks => render_blocks_tab(view, cx),
            SidebarTab::Library => render_library_tab(view, cx),
        })
        .into_any_element()
}

pub fn render_right_sidebar(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let tokens = AppTokens::from_theme(cx.theme());

    v_flex()
        .size_full()
        .bg(tokens.panel_bg)
        .child(
            v_flex()
                .id("right-sidebar-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(render_block_folder(view, cx))
                .child(render_tape_stock_folder(view, cx))
                .child(render_margins_folder(view, cx))
                .child(render_print_job_folder(view, cx))
                .child(render_actions_folder(view, cx))
                .child(render_telemetry_folder(view, "right", cx))
                .child(render_batch_folder(view, cx)),
        )
        .into_any_element()
}

fn sidebar_section_header(
    title: &'static str,
    trailing: impl IntoElement,
    tokens: &AppTokens,
) -> Div {
    h_flex()
        .w_full()
        .h(px(28.))
        .px(px(12.))
        .items_center()
        .justify_between()
        .bg(tokens.panel_bg)
        .border_b_1()
        .border_color(tokens.border)
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tokens.muted)
                .child(title),
        )
        .child(trailing)
}

fn add_block_menu_item(
    label: &'static str,
    icon: IconName,
    kind: fn() -> BlockKind,
    entity: &Entity<LabelAppView>,
) -> PopupMenuItem {
    let entity = entity.clone();
    PopupMenuItem::new(label)
        .icon(icon)
        .on_click(move |_, window, cx| {
            entity.update(cx, |this, cx| {
                this.add_block(kind(), window, cx);
            });
        })
}

fn render_blocks_tab(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let tokens = AppTokens::from_theme(cx.theme());
    let blocks = view.design.blocks.clone();
    let total = blocks.len();
    let selected_id = view.selected_block_id;
    let entity = cx.entity().clone();

    let add_button = Button::new("add-block-menu-btn")
        .secondary()
        .xsmall()
        .rounded(px(4.))
        .bg(tokens.control_bg)
        .border_1()
        .border_color(tokens.border)
        .icon(IconName::Plus)
        .tooltip("Add Block")
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            menu.item(add_block_menu_item(
                "Text",
                IconName::CaseSensitive,
                BlockKind::default_text,
                &entity,
            ))
            .item(add_block_menu_item(
                "QR Code",
                IconName::QrCode,
                BlockKind::default_qr,
                &entity,
            ))
            .item(add_block_menu_item(
                "Barcode",
                IconName::Barcode,
                BlockKind::default_barcode,
                &entity,
            ))
            .item(add_block_menu_item(
                "Image",
                IconName::Image,
                BlockKind::default_image,
                &entity,
            ))
            .item(add_block_menu_item(
                "Spacer",
                IconName::MoveHorizontal,
                BlockKind::default_spacer,
                &entity,
            ))
        });

    v_flex()
        .flex_1()
        .min_h_0()
        .child(sidebar_section_header(
            "STRIP BLOCKS",
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(
                    div()
                        .text_size(px(10.))
                        .font_family(tokens.mono_font.clone())
                        .text_color(tokens.muted)
                        .child(format!("{total}")),
                )
                .child(add_button),
            &tokens,
        ))
        .child(
            v_flex()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .children(blocks.into_iter().enumerate().map(|(index, block)| {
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
                })),
        )
        .into_any_element()
}

fn render_library_tab(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let tokens = AppTokens::from_theme(cx.theme());
    let templates = view.templates.clone();
    let history = view.history.clone();

    v_flex()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .child(sidebar_section_header(
            "SAVED TEMPLATES",
            div()
                .id("sidebar-save-tpl")
                .px(px(6.))
                .py(px(2.))
                .rounded(px(3.))
                .bg(tokens.control_bg)
                .border_1()
                .border_color(tokens.border)
                .cursor_pointer()
                .text_size(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tokens.text)
                .hover(|s| s.bg(tokens.hover_row_bg))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_save_template_dialog(window, cx);
                }))
                .child("+ Save"),
            &tokens,
        ))
        .child(v_flex().children(templates.into_iter().map(|tpl| {
            let slug = tpl.slug.clone();
            let slug_del = tpl.slug.clone();
            h_flex()
                .id(ElementId::Name(format!("tpl-{}", tpl.slug).into()))
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .gap(px(8.))
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(tokens.hairline)
                .hover(|s| s.bg(tokens.hover_row_bg))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.load_template(&slug, window, cx);
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tokens.text)
                                .truncate()
                                .child(tpl.name),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .font_family(tokens.mono_font.clone())
                                .text_color(tokens.muted)
                                .child(format!(
                                    "{}mm · {} blk",
                                    tpl.tape_width_mm, tpl.block_count
                                )),
                        ),
                )
                .child(
                    div()
                        .id(ElementId::Name(format!("tpl-del-{}", slug_del).into()))
                        .w(px(18.))
                        .h(px(18.))
                        .rounded(px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(tokens.muted)
                        .cursor_pointer()
                        .hover(|s| s.bg(tokens.control_bg).text_color(tokens.danger))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.delete_template(&slug_del, window, cx);
                        }))
                        .child(IconName::Trash),
                )
        })))
        .child(sidebar_section_header(
            "RECENT PRINTS",
            div()
                .text_size(px(10.))
                .font_family(tokens.mono_font.clone())
                .text_color(tokens.muted)
                .child(format!("{}", history.len())),
            &tokens,
        ))
        .when(history.is_empty(), |this| {
            this.child(
                div()
                    .p(px(12.))
                    .text_size(px(11.))
                    .text_color(tokens.muted)
                    .child("No print jobs recorded yet."),
            )
        })
        .child(v_flex().children(history.into_iter().take(20).map(|entry| {
            let design = entry.design.clone();
            let time_str = entry.printed_at.format("%m/%d %H:%M").to_string();
            h_flex()
                .id(ElementId::Name(format!("hist-{}", entry.id).into()))
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .gap(px(8.))
                .items_center()
                .border_b_1()
                .border_color(tokens.hairline)
                .hover(|s| s.bg(tokens.hover_row_bg))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.restore_design(design.clone(), window, cx);
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(tokens.text)
                                .truncate()
                                .child(entry.summary),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .font_family(tokens.mono_font.clone())
                                .text_color(tokens.muted)
                                .child(format!(
                                    "{time_str} · {}mm · {}×",
                                    entry.tape.width_mm, entry.label_count
                                )),
                        ),
                )
        })))
        .into_any_element()
}
