use crate::zed_chrome::{ZedPanel, ZedPropertyRow, ZedSectionHeader};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    v_flex,
};

use gpui_kit::*;
use labelapp_core::{TapeSpec, tape_palette};
use labelapp_printer::PrinterSnapshot;
use ptouch_core::status::tape_color_name;
use std::rc::Rc;

/// Titlebar pill displaying live PT-E720BT USB status or offline tape simulator,
/// opening a popover with hardware details or TZe cassette simulator controls.
#[derive(IntoElement)]
pub struct PrinterStatusPill {
    snapshot: Option<PrinterSnapshot>,
    active_tape: TapeSpec,
    on_select_width: Rc<dyn Fn(u8, &mut Window, &mut App) + 'static>,
    on_select_preset: Rc<dyn Fn(TapeSpec, &mut Window, &mut App) + 'static>,
    on_refresh: Rc<dyn Fn(&mut Window, &mut App) + 'static>,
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

fn hardware_value(value: impl Into<SharedString>) -> Div {
    let value: SharedString = value.into();
    div().min_w_0().text_xs().text_right().child(value)
}

impl RenderOnce for PrinterStatusPill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let palette = tape_palette(self.active_tape);
        let swatch_bg = rgb(((palette.tape_rgb[0] as u32) << 16)
            | ((palette.tape_rgb[1] as u32) << 8)
            | (palette.tape_rgb[2] as u32));

        let (dot_color, pill_label) = if let Some(snap) = &self.snapshot {
            let loaded_tape = snap.loaded_tape();
            let dot = if snap.error_message.is_some() || loaded_tape.is_none() {
                theme.warning
            } else {
                theme.success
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
                format!("{} · Status Unavailable", snap.model_name)
            };
            (dot, label)
        } else {
            (
                theme.muted_foreground,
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
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().size(px(7.)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .w(px(11.))
                                    .h(px(11.))
                                    .rounded(px(2.))
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(swatch_bg),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.foreground)
                                    .child(pill_label),
                            )
                            .child(
                                div()
                                    .text_color(theme.muted_foreground)
                                    .child(IconName::ChevronDown),
                            ),
                    ),
            )
            .content(move |_, _window, cx| {
                let theme = cx.theme();
                let on_r = on_refresh.clone();

                let hardware = ZedPanel::new().child(
                    ZedSectionHeader::new("HARDWARE").trailing(
                        Button::new("popover-refresh-usb")
                            .ghost()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .label("Refresh")
                            .on_click(move |_, window, cx| on_r(window, cx)),
                    ),
                );
                let content = v_flex().w(px(300.)).gap_3();

                if let Some(s) = &snapshot {
                    let mut details = v_flex()
                        .text_color(theme.foreground)
                        .child(ZedPropertyRow::new("Model", hardware_value(s.model_name.clone())))
                        .child(ZedPropertyRow::new(
                            "USB ID",
                            hardware_value(format!("{:04x}:{:04x}", s.vid, s.pid)),
                        ))
                        .child(ZedPropertyRow::new(
                            "Print Head / DPI",
                            hardware_value(format!("{} px · {} DPI", s.max_px, s.dpi)),
                        ));
                    if let Some(tape) = s.loaded_tape() {
                        details = details
                            .child(ZedPropertyRow::new(
                                "Cassette",
                                hardware_value(format!("{} mm {}", tape.media_width, tape.tape_color_name())),
                            ))
                            .child(ZedPropertyRow::new("Ink", hardware_value(tape.text_color_name())))
                            .child(ZedPropertyRow::new("Media", hardware_value(tape.media_type_name())));
                    } else {
                        details = details.child(ZedPropertyRow::new(
                            "Cassette",
                            hardware_value(if s.status.is_some() { "No tape" } else { "Live status unavailable" }),
                        ));
                    }
                    let battery = s.status.as_ref().map_or_else(
                        || "Unavailable".to_string(),
                        |status| format!("{} (raw)", status.battery_level),
                    );
                    let warning = if let Some(message) = &s.error_message {
                        hardware_value(message.clone()).text_color(theme.danger)
                    } else if s.status.is_some() {
                        hardware_value("None reported")
                    } else {
                        hardware_value("Unavailable")
                    };
                    return content.child(hardware.child(
                        details
                            .child(ZedPropertyRow::new("Battery", hardware_value(battery)))
                            .child(ZedPropertyRow::new("Error / Warning", warning)),
                    ));
                }

                content
                    .child(hardware.child(ZedPropertyRow::new(
                        "Status",
                        hardware_value("Unavailable · USB not connected").text_color(theme.muted_foreground),
                    )))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Power on the PT-E720BT, connect via USB, and press Refresh, or simulate a TZe cassette below:"),
                    )
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.muted_foreground)
                                    .child("Tape Width"),
                            )
                            .child(
                                h_flex().gap_1().flex_wrap().children(
                                    TapeSpec::supported_widths_mm().iter().copied().map(|w| {
                                        let selected = active_tape.width_mm == w;
                                        let on_w = on_select_width.clone();
                                        let mut btn = Button::new(("tape-w", w as u64))
                                            .xsmall()
                                            .label(format!("{w}mm"))
                                            .on_click(move |_, window, cx| on_w(w, window, cx));
                                        if selected {
                                            btn = btn.primary();
                                        } else {
                                            btn = btn.secondary();
                                        }
                                        btn
                                    }),
                                ),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.muted_foreground)
                                    .child("TZe Cassette Color"),
                            )
                            .child(
                                h_flex().gap_1().flex_wrap().children(
                                    TapeSpec::preset_catalog().iter().enumerate().map(
                                        |(idx, (label, spec))| {
                                            let selected = active_tape.tape_color == spec.tape_color
                                                && active_tape.text_color == spec.text_color;
                                            let next_spec = TapeSpec {
                                                width_mm: active_tape.width_mm,
                                                tape_color: spec.tape_color,
                                                text_color: spec.text_color,
                                            };
                                            let on_p = on_select_preset.clone();
                                            let mut btn = Button::new(("tape-preset", idx))
                                                .xsmall()
                                                .label(*label)
                                                .on_click(move |_, window, cx| {
                                                    on_p(next_spec, window, cx)
                                                });
                                            if selected {
                                                btn = btn.primary();
                                            } else {
                                                btn = btn.outline();
                                            }
                                            btn
                                        },
                                    ),
                                ),
                            ),
                    )
            })
    }
}
