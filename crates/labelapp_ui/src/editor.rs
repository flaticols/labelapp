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
    v_flex,
};
use gpui_kit::*;
use labelapp_components_ui::{
    AppTokens, TweakActionButton, TweakCheckboxRow, TweakFolder, TweakRow, TweakSegmentedRow,
    TweakSeparator, TweakSliderRow, TweakStepperRow, TweakSwatchRow,
};
use labelapp_core::{
    BarcodeSymbology, BlockKind, BlockTextAlign, ImageBinarize, QrEcLevel, tape_palette,
};

fn rgb_to_hex_and_hsla(arr: [u8; 3]) -> (String, Hsla) {
    let hex = format!("#{:02X}{:02X}{:02X}", arr[0], arr[1], arr[2]);
    let col: Hsla = rgb(((arr[0] as u32) << 16) | ((arr[1] as u32) << 8) | (arr[2] as u32)).into();
    (hex, col)
}

pub fn render_block_folder(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> TweakFolder {
    let tokens = AppTokens::from_theme(cx.theme());

    if let Some(block) = view.selected_block() {
        let title = format!("BLOCK · {}", block.kind.type_label().to_uppercase());
        let folder = TweakFolder::new("folder-block", title, view.folders.block).on_toggle(
            cx.listener(|this, _, _, cx| {
                this.folders.block = !this.folders.block;
                cx.notify();
            }),
        );
        populate_block_controls(folder, view, &block.kind, &tokens, cx)
    } else {
        TweakFolder::new("folder-block", "BLOCK", view.folders.block)
            .on_toggle(cx.listener(|this, _, _, cx| {
                this.folders.block = !this.folders.block;
                cx.notify();
            }))
            .child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .text_size(px(10.5))
                    .text_color(tokens.muted)
                    .child("Select a block on the left to edit."),
            )
    }
}

fn populate_block_controls(
    folder: TweakFolder,
    view: &LabelAppView,
    kind: &BlockKind,
    tokens: &AppTokens,
    cx: &mut Context<LabelAppView>,
) -> TweakFolder {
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
            let size_val = font_size_px.unwrap_or(24.0);
            let align = *align;
            let margin = *vertical_margin_px;
            let center_vertically = *center_vertically;
            let invert = *invert;
            let palette = tape_palette(view.design.tape);
            let (hex, swatch_col) = rgb_to_hex_and_hsla(palette.tape_rgb);

            folder
                .child(
                    h_flex()
                        .w_full()
                        .pl(px(12.))
                        .pr(px(10.))
                        .py(px(3.))
                        .gap(px(6.))
                        .items_start()
                        .child(
                            div()
                                .w(px(84.))
                                .pt(px(4.))
                                .flex_shrink_0()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tokens.muted)
                                .child("Content"),
                        )
                        .child(
                            div().flex_1().min_w_0().child(
                                Textarea::new(&view.text_area_state)
                                    .small()
                                    .aria_label("Label Text")
                                    .token(placeholder_chip),
                            ),
                        ),
                )
                .child(TweakRow::new(
                    "Font",
                    render_font_picker(view, &font_family, tokens, cx),
                ))
                .child(TweakCheckboxRow::new(
                    "text-autofit",
                    "Auto-fit",
                    auto_fit,
                    cx.listener(|this, checked: &bool, w, cx| {
                        this.update_selected_text(
                            |s| *s.font_size_px = if *checked { None } else { Some(24.0) },
                            w,
                            cx,
                        );
                    }),
                ))
                .child(TweakSliderRow::new(
                    "slider-font-size",
                    "Font Size",
                    size_val,
                    10.0,
                    96.0,
                    1.0,
                    if auto_fit {
                        "Auto".to_string()
                    } else {
                        format!("{size_val:.1} px")
                    },
                    cx.listener(|this, val: &f32, w, cx| {
                        this.update_selected_text(|s| *s.font_size_px = Some(*val), w, cx);
                    }),
                ))
                .child(TweakSegmentedRow::new(
                    "text-align",
                    "Align",
                    vec!["L".into(), "C".into(), "R".into()],
                    match align {
                        BlockTextAlign::Left => 0,
                        BlockTextAlign::Center => 1,
                        BlockTextAlign::Right => 2,
                    },
                    cx.listener(|this, idx: &usize, w, cx| {
                        let next = match *idx {
                            0 => BlockTextAlign::Left,
                            1 => BlockTextAlign::Center,
                            _ => BlockTextAlign::Right,
                        };
                        this.update_selected_text(|s| *s.align = next, w, cx);
                    }),
                ))
                .child(TweakSliderRow::new(
                    "slider-vmargin",
                    "V-Margin",
                    margin as f32,
                    0.0,
                    24.0,
                    1.0,
                    format!("{margin} px"),
                    cx.listener(|this, val: &f32, w, cx| {
                        this.update_selected_text(
                            |s| *s.vertical_margin_px = val.round().clamp(0.0, 24.0) as u32,
                            w,
                            cx,
                        );
                    }),
                ))
                .child(TweakCheckboxRow::new(
                    "text-center-v",
                    "Center V",
                    center_vertically,
                    cx.listener(|this, checked: &bool, w, cx| {
                        this.update_selected_text(|s| *s.center_vertically = *checked, w, cx);
                    }),
                ))
                .child(TweakCheckboxRow::new(
                    "text-invert",
                    "Invert Ink",
                    invert,
                    cx.listener(|this, checked: &bool, w, cx| {
                        this.update_selected_text(|s| *s.invert = *checked, w, cx);
                    }),
                ))
                .child(TweakSeparator)
                .child(
                    TweakSwatchRow::new(
                        "text-tape-stock",
                        "Tape Stock",
                        swatch_col,
                        format!("{hex} · {}mm", view.design.tape.width_mm),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.folders.tape_stock = true;
                        cx.notify();
                    })),
                )
        }
        BlockKind::QrCode {
            ec_level,
            quiet_zone,
            ..
        } => {
            let ec_level = *ec_level;
            let quiet_zone = *quiet_zone;
            folder
                .child(TweakRow::new(
                    "QR Value",
                    Input::new(&view.code_value_state)
                        .small()
                        .aria_label("QR Value")
                        .token(placeholder_chip),
                ))
                .child(TweakRow::new(
                    "Caption",
                    Input::new(&view.code_caption_state)
                        .small()
                        .aria_label("Printed Text")
                        .token(placeholder_chip),
                ))
                .child(TweakSegmentedRow::new(
                    "qr-ec-seg",
                    "Error Corr.",
                    vec!["L".into(), "M".into(), "Q".into(), "H".into()],
                    match ec_level {
                        QrEcLevel::L => 0,
                        QrEcLevel::M => 1,
                        QrEcLevel::Q => 2,
                        QrEcLevel::H => 3,
                    },
                    cx.listener(|this, idx: &usize, w, cx| {
                        let next = match *idx {
                            0 => QrEcLevel::L,
                            1 => QrEcLevel::M,
                            2 => QrEcLevel::Q,
                            _ => QrEcLevel::H,
                        };
                        this.update_selected_qr(|q| *q = next, None, w, cx);
                    }),
                ))
                .child(
                    TweakStepperRow::new(
                        "qr-qz",
                        "Quiet Zone",
                        format!("{quiet_zone}"),
                        cx.listener(move |this, _, w, cx| {
                            this.update_selected_qr(
                                |_| {},
                                Some(quiet_zone.saturating_sub(1)),
                                w,
                                cx,
                            );
                        }),
                        cx.listener(move |this, _, w, cx| {
                            this.update_selected_qr(
                                |_| {},
                                Some((quiet_zone + 1).min(4)),
                                w,
                                cx,
                            );
                        }),
                    )
                    .can_dec(quiet_zone > 0)
                    .can_inc(quiet_zone < 4),
                )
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
            folder
                .child(TweakRow::new(
                    "Value",
                    Input::new(&view.code_value_state)
                        .small()
                        .aria_label("Barcode Value")
                        .token(placeholder_chip),
                ))
                .child(TweakRow::new(
                    "Caption",
                    Input::new(&view.code_caption_state)
                        .small()
                        .aria_label("Printed Text")
                        .token(placeholder_chip)
                        .disabled(!show_text),
                ))
                .child(TweakSegmentedRow::new(
                    "bc-sym-seg",
                    "Format",
                    vec!["128".into(), "39".into(), "EAN13".into()],
                    match symbology {
                        BarcodeSymbology::Code128 => 0,
                        BarcodeSymbology::Code39 => 1,
                        BarcodeSymbology::Ean13 => 2,
                    },
                    cx.listener(|this, idx: &usize, w, cx| {
                        let next = match *idx {
                            0 => BarcodeSymbology::Code128,
                            1 => BarcodeSymbology::Code39,
                            _ => BarcodeSymbology::Ean13,
                        };
                        this.update_selected_barcode(Some(next), None, None, w, cx);
                    }),
                ))
                .child(
                    TweakStepperRow::new(
                        "bc-width",
                        "Bar Width",
                        format!("{mod_w} px"),
                        cx.listener(move |this, _, w, cx| {
                            this.update_selected_barcode(
                                None,
                                Some(mod_w.saturating_sub(1).max(1)),
                                None,
                                w,
                                cx,
                            );
                        }),
                        cx.listener(move |this, _, w, cx| {
                            this.update_selected_barcode(
                                None,
                                Some((mod_w + 1).min(5)),
                                None,
                                w,
                                cx,
                            );
                        }),
                    )
                    .can_dec(mod_w > 1)
                    .can_inc(mod_w < 5),
                )
                .child(TweakCheckboxRow::new(
                    "bc-show-text",
                    "Print Text",
                    show_text,
                    cx.listener(|this, checked: &bool, w, cx| {
                        this.update_selected_barcode(None, None, Some(*checked), w, cx);
                    }),
                ))
        }
        BlockKind::Image {
            path,
            binarize,
            auto_invert,
            scale_pct,
        } => {
            let file_name = path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "None selected".to_string());
            let binarize = *binarize;
            let auto_invert = *auto_invert;
            let scale_pct = *scale_pct;
            folder
                .child(TweakRow::new(
                    "Source",
                    div()
                        .h(px(20.))
                        .px(px(6.))
                        .rounded(px(3.))
                        .bg(tokens.well_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .flex()
                        .items_center()
                        .text_size(px(9.5))
                        .font_family(tokens.mono_font.clone())
                        .text_color(tokens.text)
                        .truncate()
                        .child(file_name),
                ))
                .child(
                    div().pl(px(12.)).pr(px(10.)).py(px(3.)).child(
                        TweakActionButton::new(
                            "pick-image-file",
                            "Choose Image / SVG…",
                            cx.listener(|this, _, w, cx| {
                                this.pick_image_for_selected_block(w, cx);
                            }),
                        ),
                    ),
                )
                .child(TweakSegmentedRow::new(
                    "img-bin-seg",
                    "Binarize",
                    vec!["Auto".into(), "Thresh".into(), "Dither".into()],
                    match binarize {
                        ImageBinarize::Auto => 0,
                        ImageBinarize::Threshold => 1,
                        ImageBinarize::Dither => 2,
                    },
                    cx.listener(|this, idx: &usize, w, cx| {
                        let next = match *idx {
                            0 => ImageBinarize::Auto,
                            1 => ImageBinarize::Threshold,
                            _ => ImageBinarize::Dither,
                        };
                        this.update_selected_image(Some(next), None, None, w, cx);
                    }),
                ))
                .child(TweakSliderRow::new(
                    "img-scale-slider",
                    "Scale",
                    scale_pct as f32,
                    20.0,
                    100.0,
                    5.0,
                    format!("{scale_pct}%"),
                    cx.listener(|this, val: &f32, w, cx| {
                        this.update_selected_image(
                            None,
                            None,
                            Some(val.round().clamp(20.0, 100.0) as u8),
                            w,
                            cx,
                        );
                    }),
                ))
                .child(TweakCheckboxRow::new(
                    "img-auto-invert",
                    "Auto-invert",
                    auto_invert,
                    cx.listener(|this, checked: &bool, w, cx| {
                        this.update_selected_image(None, Some(*checked), None, w, cx);
                    }),
                ))
        }
        BlockKind::Spacer { width_mm, cut_mark } => {
            let width_mm = *width_mm;
            let cut_mark = *cut_mark;
            folder
                .child(TweakSliderRow::new(
                    "spacer-width-slider",
                    "Width",
                    width_mm,
                    0.5,
                    40.0,
                    0.5,
                    format!("{width_mm:.1} mm"),
                    cx.listener(|this, val: &f32, w, cx| {
                        this.update_selected_spacer(Some(*val), None, w, cx);
                    }),
                ))
                .child(TweakCheckboxRow::new(
                    "sp-cut-mark",
                    "Cut Mark",
                    cut_mark,
                    cx.listener(|this, checked: &bool, w, cx| {
                        this.update_selected_spacer(None, Some(*checked), w, cx);
                    }),
                ))
        }
    }
}

fn render_font_picker(
    view: &LabelAppView,
    current_font: &str,
    tokens: &AppTokens,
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
                .h(px(22.))
                .px(px(6.))
                .rounded(px(3.))
                .bg(tokens.control_bg)
                .border_1()
                .border_color(tokens.border)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tokens.text)
                                .truncate()
                                .child(current_font.to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .text_color(tokens.muted)
                                .child(IconName::ChevronDown),
                        ),
                ),
        )
        .content(move |_, _window, cx| {
            let tokens = AppTokens::from_theme(cx.theme());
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
                            .text_color(tokens.text)
                            .hover(|s| s.bg(tokens.hover_row_bg))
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
