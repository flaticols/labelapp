use crate::haptics::{HapticPattern, perform_haptic};
use crate::theme::{AppTokens, ui_text_size};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_core::{TapeSpec, tape_palette};
use labelapp_printer::PrinterSnapshot;
use ptouch_core::status::tape_color_name;
use std::rc::Rc;

type WidthHandler = Rc<dyn Fn(u8, &mut Window, &mut App) + 'static>;
type PresetHandler = Rc<dyn Fn(TapeSpec, &mut Window, &mut App) + 'static>;
type RefreshHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Titlebar pill displaying live PT-E720BT USB status or offline tape simulator,
/// opening a popover with hardware details and TZe cassette simulator controls.
#[derive(IntoElement)]
pub struct PrinterStatusPill {
    snapshot: Option<PrinterSnapshot>,
    active_tape: TapeSpec,
    on_select_width: WidthHandler,
    on_select_preset: PresetHandler,
    on_refresh: RefreshHandler,
}

impl PrinterStatusPill {
    pub fn new(
        snapshot: Option<PrinterSnapshot>,
        active_tape: TapeSpec,
        on_select_width: impl Fn(u8, &mut Window, &mut App) + 'static,
        on_select_preset: impl Fn(TapeSpec, &mut Window, &mut App) + 'static,
        on_refresh: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            snapshot,
            active_tape,
            on_select_width: Rc::new(on_select_width),
            on_select_preset: Rc::new(on_select_preset),
            on_refresh: Rc::new(on_refresh),
        }
    }
}

fn rgb_from_bytes(rgb_arr: [u8; 3]) -> Rgba {
    rgb(((rgb_arr[0] as u32) << 16) | ((rgb_arr[1] as u32) << 8) | (rgb_arr[2] as u32))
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

fn hardware_row(
    key: &'static str,
    value: impl Into<SharedString>,
    val_color: Hsla,
    tokens: &AppTokens,
) -> Div {
    let value: SharedString = value.into();
    h_flex()
        .w_full()
        .h(px(23.))
        .px(px(10.))
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_size(ui_text_size(10.5))
                .text_color(tokens.muted)
                .flex_shrink_0()
                .child(key),
        )
        .child(
            div()
                .min_w_0()
                .text_size(ui_text_size(10.))
                .font_family(tokens.mono_font.clone())
                .text_color(val_color)
                .truncate()
                .child(value),
        )
}

impl RenderOnce for PrinterStatusPill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let palette = tape_palette(self.active_tape);
        let swatch_bg = rgb_from_bytes(palette.tape_rgb);

        let (dot_color, pill_label) = if let Some(snap) = &self.snapshot {
            let loaded_tape = snap.loaded_tape();
            let dot = if snap.error_message.is_some() || loaded_tape.is_none() {
                tokens.warning
            } else {
                tokens.success
            };
            let label = if let Some(tape) = loaded_tape {
                format!(
                    "{} · {}mm {}",
                    snap.model_name,
                    tape.media_width,
                    tape.tape_color_name()
                )
            } else if snap.status.is_some() {
                format!("{} · No Tape", snap.model_name)
            } else {
                format!("{} · Unavailable", snap.model_name)
            };
            (dot, label)
        } else {
            (
                tokens.muted,
                format!(
                    "Simulator · {}mm {}",
                    self.active_tape.width_mm,
                    tape_color_name(self.active_tape.tape_color)
                ),
            )
        };

        let active_tape = self.active_tape;
        let on_select_width = self.on_select_width;
        let on_select_preset = self.on_select_preset;
        let on_refresh = self.on_refresh;
        let snapshot = self.snapshot;

        Popover::new("printer-status-popover")
            .trigger(
                Button::new("printer-pill-btn")
                    .secondary()
                    .small()
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(5.))
                    .bg(tokens.pill_bg)
                    .border_1()
                    .border_color(tokens.border)
                    .child(
                        h_flex()
                            .gap(px(7.))
                            .items_center()
                            .child(div().size(px(7.)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .size(px(11.))
                                    .rounded(px(2.))
                                    .border_1()
                                    .border_color(tokens.border)
                                    .bg(swatch_bg),
                            )
                            .child(
                                div()
                                    .text_size(ui_text_size(10.5))
                                    .font_family(tokens.mono_font.clone())
                                    .text_color(tokens.text)
                                    .child(pill_label),
                            )
                            .child(
                                div()
                                    .text_size(ui_text_size(10.))
                                    .text_color(tokens.muted)
                                    .child(IconName::ChevronDown),
                            ),
                    ),
            )
            .content(move |_, window, cx| {
                let tokens = AppTokens::from_theme(cx.theme());
                let on_r = on_refresh.clone();
                let refresh_focus = window
                    .use_keyed_state("popover-refresh-usb-focus", cx, |_, cx| cx.focus_handle())
                    .read(cx)
                    .clone();
                let refresh_focused = refresh_focus.is_focused(window);

                let hw_header = h_flex()
                    .w_full()
                    .h(px(28.))
                    .px(px(10.))
                    .items_center()
                    .justify_between()
                    .bg(tokens.header_bg)
                    .border_b_1()
                    .border_color(tokens.border)
                    .child(
                        div()
                            .text_size(ui_text_size(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens.muted)
                            .child("HARDWARE"),
                    )
                    .child(
                        h_flex()
                            .id("popover-refresh-usb")
                            .track_focus(&refresh_focus.tab_stop(true))
                            .gap(px(4.))
                            .px(px(6.))
                            .py(px(3.))
                            .rounded(px(4.))
                            .items_center()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if refresh_focused {
                                tokens.accent
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .text_size(ui_text_size(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tokens.text)
                            .hover(|s| s.bg(tokens.control_bg))
                            .on_click(move |_, window, cx| {
                                perform_haptic(HapticPattern::Generic);
                                on_r(window, cx);
                            })
                            .child(IconName::RefreshCw)
                            .child("Refresh"),
                    );

                let hw_rows = if let Some(s) = &snapshot {
                    let mut rows = v_flex()
                        .py(px(2.))
                        .child(hardware_row("Model", s.model_name.clone(), tokens.text, &tokens))
                        .child(hardware_row(
                            "USB ID",
                            format!("{:04x}:{:04x}", s.vid, s.pid),
                            tokens.text,
                            &tokens,
                        ))
                        .child(hardware_row(
                            "Print Head",
                            format!("{} px · {} DPI", s.max_px, s.dpi),
                            tokens.text,
                            &tokens,
                        ));
                    if let Some(tape) = s.loaded_tape() {
                        rows = rows
                            .child(hardware_row(
                                "Cassette",
                                format!(
                                    "{} mm {} / {}",
                                    tape.media_width,
                                    tape.tape_color_name(),
                                    tape.text_color_name()
                                ),
                                tokens.text,
                                &tokens,
                            ))
                            .child(hardware_row(
                                "Media",
                                tape.media_type_name(),
                                tokens.text,
                                &tokens,
                            ));
                    } else {
                        rows = rows.child(hardware_row(
                            "Cassette",
                            if s.status.is_some() {
                                "No tape loaded"
                            } else {
                                "Status unavailable"
                            },
                            tokens.warning,
                            &tokens,
                        ));
                    }
                    let battery = s.status.as_ref().map_or_else(
                        || "Unavailable".to_string(),
                        |status| format!("Level {}", status.battery_level),
                    );
                    rows = rows.child(hardware_row("Battery", battery, tokens.text, &tokens));
                    if let Some(msg) = &s.error_message {
                        rows = rows.child(hardware_row(
                            "Warning",
                            msg.clone(),
                            tokens.danger,
                            &tokens,
                        ));
                    }
                    rows
                } else {
                    v_flex()
                        .py(px(2.))
                        .child(hardware_row(
                            "Status",
                            "USB not connected",
                            tokens.muted,
                            &tokens,
                        ))
                        .child(hardware_row(
                            "Mode",
                            "Offline Tape Simulator",
                            tokens.text,
                            &tokens,
                        ))
                };

                let hw_card = v_flex()
                    .w_full()
                    .rounded(px(5.))
                    .bg(tokens.panel_bg)
                    .border_1()
                    .border_color(tokens.border)
                    .overflow_hidden()
                    .child(hw_header)
                    .child(hw_rows);

                let mut body = v_flex().w(px(292.)).gap(px(10.)).child(hw_card);

                if snapshot.is_none() {
                    let catalog = TapeSpec::preset_catalog();
                    let primary_presets = &catalog[..catalog.len().min(6)];
                    let extra_presets = &catalog[catalog.len().min(6)..];

                    let width_buttons: Vec<_> = TapeSpec::supported_widths_mm()
                        .iter()
                        .copied()
                        .map(|w| {
                            let selected = active_tape.width_mm == w;
                            let on_w = on_select_width.clone();
                            let w_focus = window
                                .use_keyed_state(
                                    ElementId::NamedInteger("tape-w-focus".into(), w as u64),
                                    cx,
                                    |_, cx| cx.focus_handle(),
                                )
                                .read(cx)
                                .clone();
                            let w_focused = w_focus.is_focused(window);
                            div()
                                .id(("tape-w", w as u64))
                                .track_focus(&w_focus.tab_stop(true))
                                .flex_1()
                                .h(px(22.))
                                .rounded(px(4.))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(ui_text_size(10.))
                                .font_family(tokens.mono_font.clone())
                                .font_weight(if selected {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .when(selected, |this| {
                                    this.bg(tokens.accent)
                                        .text_color(tokens.accent_fg)
                                        .when(w_focused, |this| {
                                            this.border_1().border_color(tokens.text)
                                        })
                                })
                                .when(!selected, |this| {
                                    this.bg(tokens.control_bg)
                                        .border_1()
                                        .border_color(if w_focused {
                                            tokens.accent
                                        } else {
                                            tokens.border
                                        })
                                        .text_color(tokens.muted)
                                        .hover(|s| s.text_color(tokens.text))
                                })
                                .on_click(move |_, window, cx| {
                                    perform_haptic(HapticPattern::Alignment);
                                    on_w(w, window, cx);
                                })
                                .child(format!("{w}mm"))
                        })
                        .collect();

                    let mut render_swatch = |idx: usize, label: &'static str, spec: TapeSpec| {
                        let selected = active_tape.tape_color == spec.tape_color
                            && active_tape.text_color == spec.text_color;
                        let pal = tape_palette(spec);
                        let bg = rgb_from_bytes(pal.tape_rgb);
                        let fg = rgb_from_bytes(pal.ink_rgb);
                        let next_spec = TapeSpec {
                            width_mm: active_tape.width_mm,
                            tape_color: spec.tape_color,
                            text_color: spec.text_color,
                        };
                        let on_p = on_select_preset.clone();
                        let swatch_focus = window
                            .use_keyed_state(
                                ElementId::NamedInteger("tape-preset-focus".into(), idx as u64),
                                cx,
                                |_, cx| cx.focus_handle(),
                            )
                            .read(cx)
                            .clone();
                        let swatch_focused = swatch_focus.is_focused(window);
                        div()
                            .id(("tape-preset", idx))
                            .track_focus(&swatch_focus.tab_stop(true))
                            .flex_1()
                            .h(px(44.))
                            .rounded(px(4.))
                            .bg(if pal.is_clear {
                                Hsla::from(rgb(0x3a3a3e))
                            } else {
                                bg.into()
                            })
                            .border_2()
                            .border_color(if swatch_focused || selected {
                                tokens.accent
                            } else {
                                tokens.border
                            })
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(ui_text_size(9.5))
                            .font_family(tokens.mono_font.clone())
                            .font_weight(FontWeight::BOLD)
                            .text_color(if pal.is_clear {
                                Hsla::from(rgb(0xffffff))
                            } else {
                                fg.into()
                            })
                            .hover(|s| s.opacity(0.9))
                            .on_click(move |_, window, cx| {
                                perform_haptic(HapticPattern::Alignment);
                                on_p(next_spec, window, cx);
                            })
                            .child(preset_short_code(label))
                    };

                    let primary_swatches: Vec<_> = primary_presets
                        .iter()
                        .enumerate()
                        .map(|(i, (lbl, spec))| render_swatch(i, lbl, *spec))
                        .collect();
                    let extra_swatches: Vec<_> = extra_presets
                        .iter()
                        .enumerate()
                        .map(|(i, (lbl, spec))| {
                            render_swatch(primary_presets.len() + i, lbl, *spec)
                        })
                        .collect();

                    body = body
                        .child(
                            div()
                                .text_size(ui_text_size(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens.muted)
                                .child("TZE CASSETTE SIMULATOR"),
                        )
                        .child(h_flex().w_full().gap(px(4.)).children(width_buttons))
                        .child(h_flex().w_full().gap(px(5.)).children(primary_swatches))
                        .when(!extra_swatches.is_empty(), |this| {
                            this.child(h_flex().w_full().gap(px(5.)).children(extra_swatches))
                        });
                }

                body
            })
    }
}
