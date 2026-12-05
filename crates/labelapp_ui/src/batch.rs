use crate::app::LabelAppView;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Textarea,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::*;
use labelapp_components_ui::{ZedPanel, ZedPropertyRow, ZedSectionHeader};
use labelapp_core::{BatchMode, BatchSpec};

pub fn render_batch(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> AnyElement {
    let theme = cx.theme().clone();
    let mode = &view.batch.mode;

    v_flex()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .child(ZedSectionHeader::new("BATCH / SEQUENCE"))
        .child(
            v_flex()
                .p_2p5()
                .gap_2p5()
                .child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(mode_button("batch-mode-single", "Single", mode, BatchMode::Single, cx))
                        .child(mode_button(
                            "batch-mode-seq",
                            "Sequence {n}",
                            mode,
                            BatchSpec::sequence_default().mode,
                            cx,
                        ))
                        .child(mode_button(
                            "batch-mode-list",
                            "List {item}",
                            mode,
                            BatchSpec::list_default().mode,
                            cx,
                        )),
                )
                .child(match *mode {
                    BatchMode::Single => div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Switch to Sequence {n} for numbered labels or List {item} for one label per item.")
                        .into_any_element(),
                    BatchMode::Sequence { start, end, step, zero_pad } => ZedPanel::new()
                        .child(sequence_row("Start", start, cx.listener(|this, _, w, cx| {
                            this.update_sequence(|s, _, _, _| *s -= 1, w, cx);
                        }), cx.listener(|this, _, w, cx| {
                            this.update_sequence(|s, _, _, _| *s += 1, w, cx);
                        }), cx))
                        .child(sequence_row("End", end, cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, e, _, _| *e -= 1, w, cx);
                        }), cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, e, _, _| *e += 1, w, cx);
                        }), cx))
                        .child(sequence_row("Step", step as i32, cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, st, _| *st = st.saturating_sub(1).max(1), w, cx);
                        }), cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, st, _| *st = (*st + 1).min(50), w, cx);
                        }), cx))
                        .child(sequence_row("Zero Pad", zero_pad as i32, cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, _, p| *p = p.saturating_sub(1), w, cx);
                        }), cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, _, p| *p = (*p + 1).min(6), w, cx);
                        }), cx))
                        .into_any_element(),
                    BatchMode::List { .. } => v_flex()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("One item per line. Replaces {item} or fills the first eligible active block."),
                        )
                        .child(div().h(px(86.)).child(Textarea::new(&view.batch_list_state)))
                        .into_any_element(),
                })
                .child(
                    div()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(if view.batch_error.is_some() {
                            theme.danger
                        } else {
                            theme.muted_foreground
                        })
                        .child(match &view.batch_error {
                            Some(err) => err.clone(),
                            None => format!("{} label(s) ready", view.batch_labels.len()),
                        }),
                ),
        )
        .into_any_element()
}

fn mode_button(
    id: &'static str,
    label: &'static str,
    current: &BatchMode,
    next: BatchMode,
    cx: &Context<LabelAppView>,
) -> Button {
    let selected = std::mem::discriminant(current) == std::mem::discriminant(&next);
    let button = Button::new(id).xsmall().label(label);
    if selected {
        button.primary()
    } else {
        button.ghost().on_click(cx.listener(move |this, _, w, cx| {
            this.set_batch_mode(next.clone(), w, cx);
        }))
    }
}

fn sequence_row(
    label: &'static str,
    value: i32,
    on_dec: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_inc: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> ZedPropertyRow {
    let theme = cx.theme();
    ZedPropertyRow::new(
        label,
        h_flex()
            .gap_1p5()
            .items_center()
            .child(
                Button::new(ElementId::Name(format!("seq-dec-{label}").into()))
                    .secondary()
                    .xsmall()
                    .label("-")
                    .on_click(on_dec),
            )
            .child(
                div()
                    .min_w(px(32.))
                    .text_center()
                    .text_xs()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(theme.foreground)
                    .child(value.to_string()),
            )
            .child(
                Button::new(ElementId::Name(format!("seq-inc-{label}").into()))
                    .secondary()
                    .xsmall()
                    .label("+")
                    .on_click(on_inc),
            ),
    )
}
