use crate::app::LabelAppView;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, input::Textarea};
use gpui_kit::*;
use labelapp_components_ui::{
    AppTokens, TweakActionButton, TweakFolder, TweakRow, TweakSegmentedRow, TweakStepperRow,
};
use labelapp_core::{BatchMode, BatchSpec};

pub fn render_batch_folder(view: &LabelAppView, cx: &mut Context<LabelAppView>) -> TweakFolder {
    let tokens = AppTokens::from_theme(cx.theme());
    let mode = &view.batch.mode;
    let count = view.batch_labels.len();
    let selected_idx = match mode {
        BatchMode::Single => 0,
        BatchMode::Sequence { .. } => 1,
        BatchMode::List { .. } => 2,
    };
    let mode_tag = match mode {
        BatchMode::Single => "Single".to_string(),
        BatchMode::Sequence { .. } => format!("{count} queued"),
        BatchMode::List { .. } => format!("{count} items"),
    };

    let mut folder = TweakFolder::new(
        "folder-batch-mode",
        "BATCH / SEQUENCE",
        view.folders.batch_mode,
    )
    .trailing(
        div()
            .text_size(px(9.5))
            .font_family(tokens.mono_font.clone())
            .text_color(if matches!(mode, BatchMode::Single) {
                tokens.muted
            } else {
                tokens.accent
            })
            .child(mode_tag),
    )
    .on_toggle(cx.listener(|this, _, _, cx| {
        this.folders.batch_mode = !this.folders.batch_mode;
        this.sync_menus(cx);
        cx.notify();
    }))
    .child(TweakSegmentedRow::new(
        "batch-mode-seg",
        "Mode",
        vec!["Single".into(), "Seq {n}".into(), "List {item}".into()],
        selected_idx,
        cx.listener(|this, idx: &usize, w, cx| {
            let next = match *idx {
                0 => BatchMode::Single,
                1 => BatchSpec::sequence_default().mode,
                _ => BatchSpec::list_default().mode,
            };
            this.set_batch_mode(next, w, cx);
        }),
    ));

    match *mode {
        BatchMode::Single => {
            folder = folder.child(
                div()
                    .pl(px(12.))
                    .pr(px(10.))
                    .py(px(6.))
                    .text_size(px(10.5))
                    .text_color(tokens.muted)
                    .child("Switch to Seq {n} for numbered labels or List {item} for one label per line."),
            );
        }
        BatchMode::Sequence {
            start,
            end,
            step,
            zero_pad,
        } => {
            folder = folder
                .child(TweakStepperRow::new(
                    "batch-tab-start",
                    "Start (n)",
                    start.to_string(),
                    cx.listener(|this, _, w, cx| {
                        this.update_sequence(|s, _, _, _| *s -= 1, w, cx);
                    }),
                    cx.listener(|this, _, w, cx| {
                        this.update_sequence(|s, _, _, _| *s += 1, w, cx);
                    }),
                ))
                .child(TweakStepperRow::new(
                    "batch-tab-end",
                    "End (n)",
                    end.to_string(),
                    cx.listener(|this, _, w, cx| {
                        this.update_sequence(|_, e, _, _| *e -= 1, w, cx);
                    }),
                    cx.listener(|this, _, w, cx| {
                        this.update_sequence(|_, e, _, _| *e += 1, w, cx);
                    }),
                ))
                .child(
                    TweakStepperRow::new(
                        "batch-tab-step",
                        "Step",
                        step.to_string(),
                        cx.listener(|this, _, w, cx| {
                            this.update_sequence(
                                |_, _, st, _| *st = st.saturating_sub(1).max(1),
                                w,
                                cx,
                            );
                        }),
                        cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, st, _| *st = (*st + 1).min(50), w, cx);
                        }),
                    )
                    .can_dec(step > 1)
                    .can_inc(step < 50),
                )
                .child(
                    TweakStepperRow::new(
                        "batch-tab-pad",
                        "Zero Pad",
                        zero_pad.to_string(),
                        cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, _, p| *p = p.saturating_sub(1), w, cx);
                        }),
                        cx.listener(|this, _, w, cx| {
                            this.update_sequence(|_, _, _, p| *p = (*p + 1).min(6), w, cx);
                        }),
                    )
                    .can_dec(zero_pad > 0)
                    .can_inc(zero_pad < 6),
                );
        }
        BatchMode::List { .. } => {
            folder = folder
                .child(
                    div()
                        .pl(px(12.))
                        .pr(px(10.))
                        .py(px(4.))
                        .text_size(px(10.))
                        .text_color(tokens.muted)
                        .child("One item per line. Replaces {item} or fills the first block."),
                )
                .child(
                    div().pl(px(12.)).pr(px(10.)).py(px(3.)).child(
                        Textarea::new(&view.batch_list_state)
                            .small()
                            .aria_label("Batch List Items"),
                    ),
                );
        }
    }

    if view.label_set.labels().len() > 1 {
        folder = folder.child(
            div()
                .px(px(12.))
                .py(px(4.))
                .text_size(px(10.))
                .text_color(tokens.muted)
                .child("Applies to each label in the set. The canvas previews the selected label."),
        );
    }

    let count = view.print_count();
    let status_text = match &count {
        Err(err) => err.clone(),
        Ok(count) => format!("{count} labels to print"),
    };
    let printing = view.is_printing();

    folder
        .child(TweakRow::new(
            "Queue",
            div()
                .text_size(px(10.))
                .font_family(tokens.mono_font.clone())
                .text_color(if count.is_err() {
                    tokens.danger
                } else {
                    tokens.accent
                })
                .truncate()
                .child(status_text),
        ))
        .child(
            div().pl(px(12.)).pr(px(10.)).py(px(4.)).child(
                TweakActionButton::new(
                    "batch-tab-print",
                    if printing {
                        "Cancel Print".to_string()
                    } else if let Ok(count) = &count {
                        format!("Print Batch ({count})")
                    } else {
                        "Print Batch".to_string()
                    },
                    cx.listener(|this, _, w, cx| {
                        this.print_or_cancel(w, cx);
                    }),
                )
                .primary(!printing)
                .danger(printing)
                .disabled(!printing && count.is_err()),
            ),
        )
}
