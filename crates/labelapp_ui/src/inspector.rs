use crate::app::LabelAppView;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::{
    AppTokens, TweakActionButton, TweakCheckboxRow, TweakFolder, TweakMonitorGraphRow,
    TweakMonitorLogRow, TweakRow, TweakSegmentedRow, TweakSliderRow, TweakStepperRow,
    TweakSwatchRow,
};
use labelapp_core::{BorderStyle, TapeSpec, tape_palette};
use ptouch_core::status::tape_color_name;

fn rgb_from_bytes(arr: [u8; 3]) -> Rgba {
    rgb(((arr[0] as u32) << 16) | ((arr[1] as u32) << 8) | (arr[2] as u32))
}

fn preset_short_code(label: &str) -> &'static str {
    match label {
        "White / Black" => "W/B",
        "Yellow / Black" => "Y/B",
        "Clear / Black" => "CLR",
        "Black / White" => "B/W",
        "Red / White" => "R/W",
        "Blue / White" => "BL/W",
        "Matte Silver / Black" => "MS/B",
        "Fl. Orange / Black" => "FO/B",
        _ => "TZe",
    }
}

pub fn render_telemetry_folder(
    view: &LabelAppView,
    id_prefix: &'static str,
    cx: &mut Context<LabelAppView>,
) -> TweakFolder {
    let tokens = AppTokens::from_theme(cx.theme());
    TweakFolder::new(
        ElementId::Name(format!("{id_prefix}-folder-telemetry").into()),
        "TELEMETRY",
        view.folders.telemetry,
    )
    .trailing(
        div()
            .text_size(px(9.5))
            .font_family(tokens.mono_font)
            .text_color(tokens.muted)
            .child(format!("{:.1} mm", view.rendered.length_mm)),
    )
    .on_toggle(cx.listener(|this, _, _, cx| {
        this.folders.telemetry = !this.folders.telemetry;
        cx.notify();
    }))
    .child(TweakMonitorGraphRow::new(
        "Strip Width",
        view.strip_width_history.clone(),
        format!("{:.1} mm", view.rendered.length_mm),
    ))
    .child(TweakMonitorLogRow::new(
        ElementId::Name(format!("{id_prefix}-printer-log").into()),
        "Printer Log",
        view.printer_logs.clone(),
    ))
}

pub fn render_tape_stock_folder(
    view: &LabelAppView,
    cx: &mut Context<LabelAppView>,
) -> TweakFolder {
    let tokens = AppTokens::from_theme(cx.theme());
    let tape = view.design().tape;
    let palette = tape_palette(tape);
    let hex = format!(
        "#{:02X}{:02X}{:02X}",
        palette.tape_rgb[0], palette.tape_rgb[1], palette.tape_rgb[2]
    );
    let swatch_col: Hsla = rgb_from_bytes(palette.tape_rgb).into();
    let usb_locked = view.printer.is_some();
    let catalog = TapeSpec::preset_catalog();

    let mut tape_folder = TweakFolder::new(
        "folder-tape-stock",
        "TZE CASSETTE",
        view.folders.tape_stock,
    )
    .trailing(
        div()
            .text_size(px(9.5))
            .font_family(tokens.mono_font.clone())
            .text_color(tokens.muted)
            .child(format!("{}mm {}", tape.width_mm, tape_color_name(tape.tape_color))),
    )
    .on_toggle(cx.listener(|this, _, _, cx| {
        this.folders.tape_stock = !this.folders.tape_stock;
        cx.notify();
    }))
    .child(TweakSwatchRow::new(
        "tape-tab-stock",
        "Active Tape",
        swatch_col,
        format!("{hex} · {}mm {}", tape.width_mm, tape_color_name(tape.tape_color)),
    ));

    if usb_locked {
        tape_folder = tape_folder.child(
            div()
                .pl(px(12.))
                .pr(px(10.))
                .py(px(4.))
                .text_size(px(10.))
                .text_color(tokens.muted)
                .child("Tape width and color are locked to the loaded hardware cassette while USB is connected."),
        );
    } else {
        tape_folder = tape_folder
            .child(TweakRow::new(
                "Width",
                h_flex().w_full().gap(px(3.)).children(
                    TapeSpec::supported_widths_mm().iter().copied().map(|w| {
                        let selected = tape.width_mm == w;
                        div()
                            .id(("tape-tab-w", w as u64))
                            .flex_1()
                            .h(px(20.))
                            .rounded(px(3.))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.5))
                            .font_family(tokens.mono_font.clone())
                            .font_weight(if selected {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .when(selected, |this| {
                                this.bg(tokens.accent).text_color(tokens.accent_fg)
                            })
                            .when(!selected, |this| {
                                this.bg(tokens.control_bg)
                                    .border_1()
                                    .border_color(tokens.border)
                                    .text_color(tokens.muted)
                                    .hover(|s| s.text_color(tokens.text))
                            })
                            .on_click(cx.listener(move |this, _, win, cx| {
                                this.set_tape_width(w, win, cx);
                            }))
                            .child(format!("{w}"))
                    }),
                ),
            ))
            .child(
                v_flex()
                    .pl(px(12.))
                    .pr(px(10.))
                    .py(px(4.))
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tokens.muted)
                            .child("Cassette Color"),
                    )
                    .child(
                        h_flex().w_full().gap(px(4.)).children(
                            catalog.iter().take(4).enumerate().map(|(i, (lbl, spec))| {
                                cassette_tile(i, lbl, *spec, tape, &tokens, cx)
                            }),
                        ),
                    )
                    .child(
                        h_flex().w_full().gap(px(4.)).children(
                            catalog.iter().skip(4).enumerate().map(|(i, (lbl, spec))| {
                                cassette_tile(i + 4, lbl, *spec, tape, &tokens, cx)
                            }),
                        ),
                    ),
            );
    }

    tape_folder
}

pub fn render_margins_folder(
    view: &LabelAppView,
    cx: &mut Context<LabelAppView>,
) -> TweakFolder {
    let design = view.design();

    TweakFolder::new(
        "folder-tape-layout",
        "MARGINS & FRAME",
        view.folders.margins,
    )
    .on_toggle(cx.listener(|this, _, _, cx| {
        this.folders.margins = !this.folders.margins;
        cx.notify();
    }))
    .child(
        TweakSliderRow::new(
            "tape-left-margin",
            "Left Margin",
            design.left_margin_mm,
            0.0,
            20.0,
            0.5,
            format!("{:.1} mm", design.left_margin_mm),
            cx.listener(|this, val: &f32, w, cx| {
                this.mutate_design(|d| d.left_margin_mm = *val, w, cx);
            }),
        )
        .ticks(3),
    )
    .child(
        TweakSliderRow::new(
            "tape-right-margin",
            "Right Margin",
            design.right_margin_mm,
            0.0,
            20.0,
            0.5,
            format!("{:.1} mm", design.right_margin_mm),
            cx.listener(|this, val: &f32, w, cx| {
                this.mutate_design(|d| d.right_margin_mm = *val, w, cx);
            }),
        )
        .ticks(3),
    )
    .child(TweakSliderRow::new(
        "tape-block-gap",
        "Block Gap",
        design.block_gap_mm,
        0.0,
        20.0,
        0.5,
        format!("{:.1} mm", design.block_gap_mm),
        cx.listener(|this, val: &f32, w, cx| {
            this.mutate_design(|d| d.block_gap_mm = *val, w, cx);
        }),
    ))
    .child(TweakSegmentedRow::new(
        "tape-border-seg",
        "Frame",
        vec![
            "None".into(),
            "Solid".into(),
            "Round".into(),
            "Dash".into(),
        ],
        match design.border {
            BorderStyle::None => 0,
            BorderStyle::Solid => 1,
            BorderStyle::Rounded => 2,
            BorderStyle::Dashed => 3,
        },
        cx.listener(|this, idx: &usize, w, cx| {
            let next = match *idx {
                0 => BorderStyle::None,
                1 => BorderStyle::Solid,
                2 => BorderStyle::Rounded,
                _ => BorderStyle::Dashed,
            };
            this.mutate_design(|d| d.border = next, w, cx);
        }),
    ))
}

fn cassette_tile(
    idx: usize,
    label: &'static str,
    spec: TapeSpec,
    active_tape: TapeSpec,
    tokens: &AppTokens,
    cx: &mut Context<LabelAppView>,
) -> Stateful<Div> {
    let selected =
        active_tape.tape_color == spec.tape_color && active_tape.text_color == spec.text_color;
    let pal = tape_palette(spec);
    let bg: Hsla = if pal.is_clear {
        rgb(0x3a3a3e).into()
    } else {
        rgb_from_bytes(pal.tape_rgb).into()
    };
    let fg: Hsla = if pal.is_clear {
        rgb(0xffffff).into()
    } else {
        rgb_from_bytes(pal.ink_rgb).into()
    };
    let next_spec = TapeSpec {
        width_mm: active_tape.width_mm,
        tape_color: spec.tape_color,
        text_color: spec.text_color,
    };

    div()
        .id(("tape-tab-preset", idx))
        .flex_1()
        .h(px(30.))
        .rounded(px(4.))
        .bg(bg)
        .border_2()
        .border_color(if selected {
            tokens.accent
        } else {
            tokens.border
        })
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(9.5))
        .font_family(tokens.mono_font.clone())
        .font_weight(FontWeight::BOLD)
        .text_color(fg)
        .hover(|s| s.opacity(0.9))
        .on_click(cx.listener(move |this, _, w, cx| {
            this.set_tape_preset(next_spec, w, cx);
        }))
        .child(preset_short_code(label))
}

pub fn render_print_job_folder(
    view: &LabelAppView,
    cx: &mut Context<LabelAppView>,
) -> TweakFolder {
    let tokens = AppTokens::from_theme(cx.theme());
    let copies = view.design().print.copies;
    let auto_cut = view.design().print.auto_cut();
    let chain = view.design().print.chain_print;
    let precut = view.design().print.effective_precut();
    let tag = if chain {
        format!("{copies}× · Chain")
    } else {
        format!("{copies}×")
    };

    TweakFolder::new(
        "folder-print-job",
        "PRINT JOB",
        view.folders.print_job,
    )
    .trailing(
        div()
            .text_size(px(9.5))
            .font_family(tokens.mono_font)
            .text_color(tokens.muted)
            .child(tag),
    )
    .on_toggle(cx.listener(|this, _, _, cx| {
        this.folders.print_job = !this.folders.print_job;
        cx.notify();
    }))
    .child(
        TweakStepperRow::new(
            "print-copies",
            "Copies",
            format!("{copies}"),
            cx.listener(|t, _, w, cx| {
                t.mutate_design(
                    |d| d.print.copies = d.print.copies.saturating_sub(1).max(1),
                    w,
                    cx,
                );
            }),
            cx.listener(|t, _, w, cx| {
                t.mutate_design(|d| d.print.copies = (d.print.copies + 1).min(99), w, cx);
            }),
        )
        .can_dec(copies > 1)
        .can_inc(copies < 99),
    )
    .child(TweakCheckboxRow::new(
        "print-auto-cut",
        "Auto-cut",
        auto_cut,
        cx.listener(|t, checked: &bool, w, cx| {
            t.mutate_design(|d| d.print.set_auto_cut(*checked), w, cx);
        }),
    ))
    .child(TweakCheckboxRow::new(
        "print-chain",
        "Chain Print",
        chain,
        cx.listener(|t, checked: &bool, w, cx| {
            t.mutate_design(|d| d.print.set_auto_cut(!*checked), w, cx);
        }),
    ))
    .child(
        TweakCheckboxRow::new(
            "print-precut",
            "Pre-cut",
            precut,
            cx.listener(|t, checked: &bool, w, cx| {
                t.mutate_design(|d| d.print.precut = *checked, w, cx);
            }),
        )
        .disabled(auto_cut),
    )
}

pub fn render_actions_folder(
    view: &LabelAppView,
    cx: &mut Context<LabelAppView>,
) -> TweakFolder {
    let tokens = AppTokens::from_theme(cx.theme());
    let printing = view.is_printing();
    let can_feed =
        view.printer.as_ref().is_some_and(|p| p.status.is_some()) && !view.is_printing();

    let hw_status = if let Some(p) = &view.printer {
        if let Some(tape) = p.loaded_tape() {
            format!("{} · {}mm", p.model_name, tape.media_width)
        } else {
            format!("{} · No Tape", p.model_name)
        }
    } else {
        "Offline Simulator".to_string()
    };

    TweakFolder::new(
        "folder-print-hw-actions",
        "HARDWARE & ACTIONS",
        view.folders.actions,
    )
    .on_toggle(cx.listener(|this, _, _, cx| {
        this.folders.actions = !this.folders.actions;
        cx.notify();
    }))
    .child(TweakRow::new(
        "Printer",
        div()
            .text_size(px(10.))
            .font_family(tokens.mono_font)
            .text_color(tokens.text)
            .truncate()
            .child(hw_status),
    ))
    .child(TweakRow::new(
        "USB Scan",
        TweakActionButton::new(
            "print-refresh-usb",
            "Refresh USB (⌘R)",
            cx.listener(|this, _, _, cx| {
                this.refresh_printer(cx);
            }),
        ),
    ))
    .child(TweakRow::new(
        "Export",
        TweakActionButton::new(
            "print-export-png",
            "Export PNG… (⌘E)",
            cx.listener(|this, _, w, cx| {
                this.export_preview_png(w, cx);
            }),
        ),
    ))
    .child(TweakRow::new(
        "Cutter",
        TweakActionButton::new(
            "print-feed-cut",
            "Feed & Cut Tape",
            cx.listener(|this, _, _, cx| {
                this.feed_and_cut(cx);
            }),
        )
        .disabled(!can_feed),
    ))
    .child(
        div().pl(px(12.)).pr(px(10.)).py(px(3.)).child(
            TweakActionButton::new(
                "print-tab-submit",
                if printing {
                    "Cancel Print"
                } else if view.label_set.labels().len() > 1 {
                    "Print Set (⌘P)"
                } else {
                    "Print Label (⌘P)"
                },
                cx.listener(|this, _, w, cx| {
                    this.print_or_cancel(w, cx);
                }),
            )
            .primary(!printing)
            .danger(printing),
        ),
    )
}
