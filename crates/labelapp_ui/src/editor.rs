use crate::app::LabelAppView;
use crate::placeholders::placeholder_chip;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, Textarea},
    popover::Popover,
    scroll::ScrollableElement as _,
    switch::Switch,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::{ZedPanel, ZedPropertyRow, ZedSectionHeader};
use labelapp_core::{BarcodeSymbology, BlockKind, BlockTextAlign, ImageBinarize, QrEcLevel};

pub fn render_block_editor(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme();
    let pane = v_flex().flex_1().min_h_0().min_w_0().bg(theme.background);
    let Some(block) = view.selected_block() else {
        return pane
            .p_3()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child("Select a block on the left to edit.")
            .into_any_element();
    };

    pane.child(div().flex_shrink_0().child(ZedSectionHeader::new(format!(
        "BLOCK EDITOR · {}",
        block.kind.type_label().to_uppercase()
    ))))
    .child(
        v_flex().flex_1().min_h_0().overflow_y_scrollbar().child(
            div()
                .w_full()
                .flex_shrink_0()
                .p_3()
                .child(render_block_controls(view, &block.kind, cx)),
        ),
    )
    .into_any_element()
}

fn stacked_property(label: &'static str, cx: &App) -> Div {
    v_flex().w_full().min_w_0().px_2p5().py_2().gap_1().child(
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(label),
    )
}

fn field_label(label: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(label)
}

fn code_fields(
    view: &LabelAppView,
    value_label: &'static str,
    barcode_print_text: Option<bool>,
    cx: &App,
) -> Div {
    let caption_label = "Printed Text (optional)";
    v_flex()
        .gap_2()
        .child(
            v_flex()
                .gap_1p5()
                .child(field_label(value_label, cx))
                .child(
                    Input::new(&view.code_value_state)
                        .aria_label(value_label)
                        .token(placeholder_chip),
                ),
        )
        .child(
            v_flex()
                .gap_1p5()
                .child(field_label(caption_label, cx))
                .child(
                    Input::new(&view.code_caption_state)
                        .aria_label(caption_label)
                        .token(placeholder_chip)
                        .disabled(barcode_print_text == Some(false)),
                )
                .when_some(barcode_print_text, |this, enabled| {
                    let hint = if enabled {
                        "Leave blank to print the barcode value."
                    } else {
                        "Enable Print Text to add a caption."
                    };
                    this.child(field_label(hint, cx))
                }),
        )
        .child(field_label("{n} for Sequence · {item} for List", cx))
}

fn render_block_controls(
    view: &LabelAppView,
    kind: &BlockKind,
    cx: &mut Context<LabelAppView>,
) -> AnyElement {
    let theme = cx.theme().clone();

    match kind {
        BlockKind::Text {
            font_family,
            font_size_px,
            align,
            vertical_margin_px,
            center_vertically,
            invert,
            ..
        } => {
            let font_family = font_family.clone();
            let auto_fit = font_size_px.is_none();
            let size_val = font_size_px.unwrap_or(42.0);
            let align = *align;
            let margin = *vertical_margin_px;
            let center_vertically = *center_vertically;
            let invert = *invert;

            v_flex()
                .w_full()
                .gap_3()
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(field_label("Label Text", cx))
                        .child(
                            div().h(px(120.)).child(
                                Textarea::new(&view.text_area_state)
                                    .aria_label("Label Text")
                                    .token(placeholder_chip),
                            ),
                        )
                        .child(field_label("{n} for Sequence · {item} for List", cx)),
                )
                .child(
                    ZedPanel::new()
                        .child(stacked_property("Font", cx).child(render_font_picker(
                            view,
                            &font_family,
                            cx,
                        )))
                        .child(ZedPropertyRow::new(
                            "Auto-fit",
                            Switch::new("text-autofit")
                                .checked(auto_fit)
                                .on_change(cx.listener(|this, checked: &bool, w, cx| {
                                    this.update_selected_text(
                                        |s| {
                                            *s.font_size_px =
                                                if *checked { None } else { Some(42.0) };
                                        },
                                        w,
                                        cx,
                                    );
                                })),
                        ))
                        .when(!auto_fit, |this| {
                            this.child(ZedPropertyRow::new(
                                "Size (px)",
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        Button::new("font-size-dec")
                                            .secondary()
                                            .xsmall()
                                            .label("-")
                                            .on_click(cx.listener(|this, _, w, cx| {
                                                this.update_selected_text(
                                                    |s| {
                                                        let cur = s.font_size_px.unwrap_or(42.0);
                                                        *s.font_size_px =
                                                            Some((cur - 4.0).max(10.0));
                                                    },
                                                    w,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(44.))
                                            .text_center()
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .child(format!("{size_val:.0} px")),
                                    )
                                    .child(
                                        Button::new("font-size-inc")
                                            .secondary()
                                            .xsmall()
                                            .label("+")
                                            .on_click(cx.listener(|this, _, w, cx| {
                                                this.update_selected_text(
                                                    |s| {
                                                        let cur = s.font_size_px.unwrap_or(42.0);
                                                        *s.font_size_px =
                                                            Some((cur + 4.0).min(128.0));
                                                    },
                                                    w,
                                                    cx,
                                                );
                                            })),
                                    ),
                            ))
                        })
                        .child(ZedPropertyRow::new(
                            "Horizontal Align",
                            h_flex().gap_1().children(
                                [
                                    (BlockTextAlign::Left, "L"),
                                    (BlockTextAlign::Center, "C"),
                                    (BlockTextAlign::Right, "R"),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(idx, (a, lbl))| {
                                    let mut b = Button::new(("align-btn", idx))
                                        .xsmall()
                                        .label(lbl)
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.update_selected_text(|s| *s.align = a, w, cx);
                                        }));
                                    if align == a {
                                        b = b.primary();
                                    } else {
                                        b = b.secondary();
                                    }
                                    b
                                }),
                            ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Center Vertically",
                            Switch::new("text-center-vertically")
                                .checked(center_vertically)
                                .on_change(cx.listener(|this, checked: &bool, w, cx| {
                                    this.update_selected_text(
                                        |s| *s.center_vertically = *checked,
                                        w,
                                        cx,
                                    );
                                })),
                        ))
                        .child(ZedPropertyRow::new(
                            "V-Margin",
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(
                                    Button::new("vmargin-dec")
                                        .secondary()
                                        .xsmall()
                                        .label("-")
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            this.update_selected_text(
                                                |s| {
                                                    *s.vertical_margin_px =
                                                        s.vertical_margin_px.saturating_sub(1);
                                                },
                                                w,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    div()
                                        .w(px(38.))
                                        .text_center()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(format!("{margin} px")),
                                )
                                .child(
                                    Button::new("vmargin-inc")
                                        .secondary()
                                        .xsmall()
                                        .label("+")
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            this.update_selected_text(
                                                |s| {
                                                    *s.vertical_margin_px =
                                                        (*s.vertical_margin_px + 1).min(24);
                                                },
                                                w,
                                                cx,
                                            );
                                        })),
                                ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Invert Badge",
                            Switch::new("text-invert-badge").checked(invert).on_change(
                                cx.listener(|this, checked: &bool, w, cx| {
                                    this.update_selected_text(|s| *s.invert = *checked, w, cx);
                                }),
                            ),
                        )),
                )
                .into_any_element()
        }
        BlockKind::QrCode {
            ec_level,
            quiet_zone,
            ..
        } => {
            let ec_level = *ec_level;
            let quiet_zone = *quiet_zone;
            v_flex()
                .w_full()
                .gap_3()
                .child(code_fields(view, "QR Value", None, cx))
                .child(
                    ZedPanel::new()
                        .child(
                            stacked_property("Error Corr.", cx).child(
                                h_flex().gap_1().flex_wrap().children(
                                    [
                                        (QrEcLevel::L, "L"),
                                        (QrEcLevel::M, "M"),
                                        (QrEcLevel::Q, "Q"),
                                        (QrEcLevel::H, "H"),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, (ec, lbl))| {
                                        let mut b = Button::new(("qr-ec", i))
                                            .xsmall()
                                            .label(lbl)
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.update_selected_qr(|q| *q = ec, None, w, cx);
                                            }));
                                        if ec_level == ec {
                                            b = b.primary();
                                        } else {
                                            b = b.secondary();
                                        }
                                        b
                                    }),
                                ),
                            ),
                        )
                        .child(ZedPropertyRow::new(
                            "Quiet Zone",
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(
                                    Button::new("qr-qz-dec")
                                        .secondary()
                                        .xsmall()
                                        .label("-")
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            let next = quiet_zone.saturating_sub(1);
                                            this.update_selected_qr(|_| {}, Some(next), w, cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .w(px(36.))
                                        .text_center()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(format!("{quiet_zone}")),
                                )
                                .child(
                                    Button::new("qr-qz-inc")
                                        .secondary()
                                        .xsmall()
                                        .label("+")
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            let next = (quiet_zone + 1).min(4);
                                            this.update_selected_qr(|_| {}, Some(next), w, cx);
                                        })),
                                ),
                        )),
                )
                .into_any_element()
        }
        BlockKind::Barcode {
            symbology,
            module_width_px,
            show_text,
            ..
        } => {
            let symbology = *symbology;
            let mod_w = *module_width_px;
            let show_text = *show_text;
            v_flex()
                .w_full()
                .gap_3()
                .child(code_fields(view, "Barcode Value", Some(show_text), cx))
                .child(
                    ZedPanel::new()
                        .child(
                            stacked_property("Format", cx).child(
                                h_flex().gap_1().flex_wrap().children(
                                    [
                                        (BarcodeSymbology::Code128, "128"),
                                        (BarcodeSymbology::Code39, "39"),
                                        (BarcodeSymbology::Ean13, "EAN13"),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, (sym, lbl))| {
                                        let mut b = Button::new(("bc-sym", i))
                                            .xsmall()
                                            .label(lbl)
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.update_selected_barcode(
                                                    Some(sym),
                                                    None,
                                                    None,
                                                    w,
                                                    cx,
                                                );
                                            }));
                                        if symbology == sym {
                                            b = b.primary();
                                        } else {
                                            b = b.secondary();
                                        }
                                        b
                                    }),
                                ),
                            ),
                        )
                        .child(ZedPropertyRow::new(
                            "Bar Width",
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(
                                    Button::new("bc-w-dec")
                                        .secondary()
                                        .xsmall()
                                        .label("-")
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.update_selected_barcode(
                                                None,
                                                Some(mod_w.saturating_sub(1).max(1)),
                                                None,
                                                w,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    div()
                                        .w(px(36.))
                                        .text_center()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(format!("{mod_w} px")),
                                )
                                .child(
                                    Button::new("bc-w-inc")
                                        .secondary()
                                        .xsmall()
                                        .label("+")
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.update_selected_barcode(
                                                None,
                                                Some((mod_w + 1).min(5)),
                                                None,
                                                w,
                                                cx,
                                            );
                                        })),
                                ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Print Text",
                            Switch::new("bc-show-text")
                                .checked(show_text)
                                .on_change(cx.listener(|this, checked: &bool, w, cx| {
                                    this.update_selected_barcode(None, None, Some(*checked), w, cx);
                                })),
                        )),
                )
                .into_any_element()
        }
        BlockKind::Image {
            path,
            binarize,
            auto_invert,
            scale_pct,
        } => {
            let file_label = path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "No image chosen (PNG, JPEG, WebP, SVG)".to_string());
            let binarize = *binarize;
            let auto_invert = *auto_invert;
            let scale_pct = *scale_pct;

            v_flex()
                .w_full()
                .gap_3()
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .w_full()
                                .whitespace_normal()
                                .p_2()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(theme.border)
                                .bg(theme.muted)
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.foreground)
                                .child(file_label),
                        )
                        .child(
                            Button::new("pick-image-file")
                                .secondary()
                                .small()
                                .icon(IconName::FolderOpen)
                                .label("Choose Image / SVG…")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pick_image_for_selected_block(window, cx);
                                })),
                        ),
                )
                .child(
                    ZedPanel::new()
                        .child(
                            stacked_property("Binarize", cx).child(
                                h_flex().gap_1().flex_wrap().children(
                                    [
                                        (ImageBinarize::Auto, "Auto"),
                                        (ImageBinarize::Threshold, "Thresh"),
                                        (ImageBinarize::Dither, "Dither"),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, (mode, lbl))| {
                                        let mut b = Button::new(("img-bin", i))
                                            .xsmall()
                                            .label(lbl)
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.update_selected_image(
                                                    Some(mode),
                                                    None,
                                                    None,
                                                    w,
                                                    cx,
                                                );
                                            }));
                                        if binarize == mode {
                                            b = b.primary();
                                        } else {
                                            b = b.secondary();
                                        }
                                        b
                                    }),
                                ),
                            ),
                        )
                        .child(ZedPropertyRow::new(
                            "Scale",
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(
                                    Button::new("img-scale-dec")
                                        .secondary()
                                        .xsmall()
                                        .label("-")
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.update_selected_image(
                                                None,
                                                None,
                                                Some(scale_pct.saturating_sub(10).max(20)),
                                                w,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    div()
                                        .w(px(42.))
                                        .text_center()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(format!("{scale_pct}%")),
                                )
                                .child(
                                    Button::new("img-scale-inc")
                                        .secondary()
                                        .xsmall()
                                        .label("+")
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.update_selected_image(
                                                None,
                                                None,
                                                Some((scale_pct + 10).min(100)),
                                                w,
                                                cx,
                                            );
                                        })),
                                ),
                        ))
                        .child(ZedPropertyRow::new(
                            "Auto-invert",
                            Switch::new("img-auto-invert")
                                .checked(auto_invert)
                                .on_change(cx.listener(|this, checked: &bool, w, cx| {
                                    this.update_selected_image(None, Some(*checked), None, w, cx);
                                })),
                        )),
                )
                .into_any_element()
        }
        BlockKind::Spacer { width_mm, cut_mark } => {
            let width_mm = *width_mm;
            let cut_mark = *cut_mark;
            ZedPanel::new()
                .child(ZedPropertyRow::new(
                    "Width (mm)",
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            Button::new("sp-w-dec")
                                .secondary()
                                .xsmall()
                                .label("-")
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.update_selected_spacer(
                                        Some((width_mm - 1.0).max(0.5)),
                                        None,
                                        w,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            div()
                                .w(px(52.))
                                .text_center()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .child(format!("{width_mm:.1} mm")),
                        )
                        .child(
                            Button::new("sp-w-inc")
                                .secondary()
                                .xsmall()
                                .label("+")
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.update_selected_spacer(
                                        Some((width_mm + 1.0).min(40.0)),
                                        None,
                                        w,
                                        cx,
                                    );
                                })),
                        ),
                ))
                .child(ZedPropertyRow::new(
                    "Dashed Cut Mark",
                    Switch::new("sp-cut-mark")
                        .checked(cut_mark)
                        .on_change(cx.listener(|this, checked: &bool, w, cx| {
                            this.update_selected_spacer(None, Some(*checked), w, cx);
                        })),
                ))
                .into_any_element()
        }
    }
}

fn render_font_picker(
    view: &LabelAppView,
    current_font: &str,
    cx: &mut Context<LabelAppView>,
) -> AnyElement {
    let fonts = view.available_fonts.clone();
    let entity = cx.entity().clone();

    Popover::new("font-picker-popover")
        .anchor(Anchor::TopRight)
        .trigger_style(div().w_full().min_w_0().style().clone())
        .trigger(
            Button::new("font-picker-btn")
                .secondary()
                .xsmall()
                .w_full()
                .label(current_font.to_string()),
        )
        .content(move |_, _window, cx| {
            let theme = cx.theme().clone();
            let entity = entity.clone();
            let search_state = entity.read(cx).font_search_state.clone();
            let query = search_state.read(cx).value().to_lowercase();

            let filtered: Vec<String> = fonts
                .iter()
                .filter(|f| query.is_empty() || f.to_lowercase().contains(&query))
                .take(40)
                .cloned()
                .collect();

            v_flex()
                .w(px(230.))
                .max_h(px(280.))
                .gap_2()
                .child(Input::new(&search_state))
                .child(v_flex().flex_1().min_h_0().overflow_y_scrollbar().children(
                    filtered.into_iter().enumerate().map(|(i, font_name)| {
                        let entity = entity.clone();
                        let name_for_click = font_name.clone();
                        h_flex()
                            .id(("font-opt", i))
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded(px(3.))
                            .text_xs()
                            .text_color(theme.foreground)
                            .hover(|s| s.bg(theme.list_hover))
                            .cursor_pointer()
                            .on_click(move |_, window, cx| {
                                let chosen = name_for_click.clone();
                                entity.update(cx, |this, cx| {
                                    this.update_selected_text(
                                        |s| *s.font_family = chosen,
                                        window,
                                        cx,
                                    );
                                });
                            })
                            .child(font_name)
                    }),
                ))
        })
        .into_any_element()
}
