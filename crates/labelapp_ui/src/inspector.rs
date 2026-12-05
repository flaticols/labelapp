use crate::app::LabelAppView;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    switch::Switch,
    v_flex,
};

use gpui_kit::*;
use labelapp_components_ui::{ZedPanel, ZedPropertyRow, ZedSectionHeader};
use labelapp_core::BorderStyle;

pub fn render_inspector(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme().clone();
    let design = &view.design;
    let left_m = design.left_margin_mm;
    let right_m = design.right_margin_mm;
    let gap_m = design.block_gap_mm;
    let border = design.border;
    let copies = design.print.copies;
    let chain = design.print.chain_print;
    let precut = design.print.precut;

    v_flex()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .child(
            v_flex()
                .p_2p5()
                .gap_2p5()
                .child(
                    ZedPanel::new()
                        .child(ZedSectionHeader::new("TAPE & LAYOUT"))
                        .child(ZedPropertyRow::new(
                            "Left Margin",
                            mm_stepper(
                                "left-m",
                                left_m,
                                cx.listener(|t, _, w, cx| {
                                    t.mutate_design(
                                        |d| d.left_margin_mm = (d.left_margin_mm - 0.5).max(0.0),
                                        w,
                                        cx,
                                    );
                                }),
                                cx.listener(|t, _, w, cx| {
                                    t.mutate_design(
                                        |d| d.left_margin_mm = (d.left_margin_mm + 0.5).min(20.0),
                                        w,
                                        cx,
                                    );
                                }),
                                cx,
                            ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Right Margin",
                            mm_stepper(
                                "right-m",
                                right_m,
                                cx.listener(|t, _, w, cx| {
                                    t.mutate_design(
                                        |d| d.right_margin_mm = (d.right_margin_mm - 0.5).max(0.0),
                                        w,
                                        cx,
                                    );
                                }),
                                cx.listener(|t, _, w, cx| {
                                    t.mutate_design(
                                        |d| d.right_margin_mm = (d.right_margin_mm + 0.5).min(20.0),
                                        w,
                                        cx,
                                    );
                                }),
                                cx,
                            ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Block Gap",
                            mm_stepper(
                                "gap-m",
                                gap_m,
                                cx.listener(|t, _, w, cx| {
                                    t.mutate_design(
                                        |d| d.block_gap_mm = (d.block_gap_mm - 0.5).max(0.0),
                                        w,
                                        cx,
                                    );
                                }),
                                cx.listener(|t, _, w, cx| {
                                    t.mutate_design(
                                        |d| d.block_gap_mm = (d.block_gap_mm + 0.5).min(20.0),
                                        w,
                                        cx,
                                    );
                                }),
                                cx,
                            ),
                        ))
                        .child(
                            v_flex()
                                .p_2()
                                .gap_1p5()
                                .border_t_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child("Frame Border"),
                                )
                                .child(
                                    h_flex().gap_1().flex_wrap().children(
                                        [
                                            BorderStyle::None,
                                            BorderStyle::Solid,
                                            BorderStyle::Rounded,
                                            BorderStyle::Dashed,
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(
                                            |(i, style)| {
                                                let mut b = Button::new(("border-style", i))
                                                    .xsmall()
                                                    .label(style.label())
                                                    .on_click(cx.listener(
                                                        move |this, _, w, cx| {
                                                            this.mutate_design(
                                                                |d| d.border = style,
                                                                w,
                                                                cx,
                                                            );
                                                        },
                                                    ));
                                                if border == style {
                                                    b = b.primary();
                                                } else {
                                                    b = b.secondary();
                                                }
                                                b
                                            },
                                        ),
                                    ),
                                ),
                        ),
                )
                .child(
                    ZedPanel::new()
                        .child(ZedSectionHeader::new("PRINT JOB"))
                        .child(ZedPropertyRow::new(
                            "Copies",
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(
                                    Button::new("copies-dec")
                                        .secondary()
                                        .xsmall()
                                        .label("-")
                                        .on_click(cx.listener(|t, _, w, cx| {
                                            t.mutate_design(
                                                |d| {
                                                    d.print.copies =
                                                        d.print.copies.saturating_sub(1).max(1)
                                                },
                                                w,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    div()
                                        .w(px(32.))
                                        .text_center()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(format!("{copies}")),
                                )
                                .child(
                                    Button::new("copies-inc")
                                        .secondary()
                                        .xsmall()
                                        .label("+")
                                        .on_click(cx.listener(|t, _, w, cx| {
                                            t.mutate_design(
                                                |d| d.print.copies = (d.print.copies + 1).min(99),
                                                w,
                                                cx,
                                            );
                                        })),
                                ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Chain Print (no end cut)",
                            Switch::new("print-chain")
                                .checked(chain)
                                .on_change(cx.listener(|t, checked: &bool, w, cx| {
                                    t.mutate_design(|d| d.print.chain_print = *checked, w, cx);
                                })),
                        ))
                        .child(ZedPropertyRow::new(
                            "Pre-cut (cut before label)",
                            Switch::new("print-precut")
                                .checked(precut)
                                .on_change(cx.listener(|t, checked: &bool, w, cx| {
                                    t.mutate_design(|d| d.print.precut = *checked, w, cx);
                                })),
                        ))
                        .child(
                            div().p_2().border_t_1().border_color(theme.border).child(
                                Button::new("feed-and-cut-btn")
                                    .secondary()
                                    .small()
                                    .w_full()
                                    .icon(IconName::Scissors)
                                    .label("Feed & Cut Tape")
                                    .disabled(
                                        view.printer.as_ref().is_none_or(|p| p.status.is_none())
                                            || view.is_printing(),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.feed_and_cut(cx);
                                    })),
                            ),
                        ),
                ),
        )
        .into_any_element()
}

fn mm_stepper(
    id: &str,
    value: f32,
    on_dec: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_inc: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .gap_1()
        .items_center()
        .child(
            Button::new(ElementId::Name(format!("{id}-dec").into()))
                .secondary()
                .xsmall()
                .label("-")
                .on_click(on_dec),
        )
        .child(
            div()
                .w(px(48.))
                .text_center()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .child(format!("{value:.1} mm")),
        )
        .child(
            Button::new(ElementId::Name(format!("{id}-inc").into()))
                .secondary()
                .xsmall()
                .label("+")
                .on_click(on_inc),
        )
        .into_any_element()
}
