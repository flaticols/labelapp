use crate::haptics::{HapticPattern, perform_haptic};
use crate::theme::{AppTokens, ui_text_size};
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_core::{BlockKind, LabelBlock};
use std::cell::Cell;
use std::rc::Rc;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type StepHandler = Rc<dyn Fn(isize, &mut Window, &mut App) + 'static>;

/// One ordered strip block row inside the left Blocks list (`46px` tall).
#[derive(IntoElement)]
pub struct BlockListRow {
    id: ElementId,
    index: usize,
    total: usize,
    block: LabelBlock,
    selected: bool,
    on_select: ClickHandler,
    on_move_up: ClickHandler,
    on_move_down: ClickHandler,
    on_toggle_enabled: ClickHandler,
    on_delete: ClickHandler,
    on_step_focus: Option<StepHandler>,
    focus_handle: Option<FocusHandle>,
}

impl BlockListRow {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        index: usize,
        total: usize,
        block: LabelBlock,
        selected: bool,
        on_select: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_move_up: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_move_down: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_toggle_enabled: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: ElementId::Name(format!("block-row-{}", block.id).into()),
            index,
            total,
            block,
            selected,
            on_select: Rc::new(on_select),
            on_move_up: Rc::new(on_move_up),
            on_move_down: Rc::new(on_move_down),
            on_toggle_enabled: Rc::new(on_toggle_enabled),
            on_delete: Rc::new(on_delete),
            on_step_focus: None,
            focus_handle: None,
        }
    }

    pub fn focus_handle(mut self, handle: FocusHandle) -> Self {
        self.focus_handle = Some(handle);
        self
    }

    pub fn on_step_focus(
        mut self,
        handler: impl Fn(isize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_step_focus = Some(Rc::new(handler));
        self
    }
}

fn block_icon(kind: &BlockKind) -> IconName {
    match kind {
        BlockKind::Text { .. } => IconName::CaseSensitive,
        BlockKind::QrCode { .. } => IconName::QrCode,
        BlockKind::Barcode { .. } => IconName::Barcode,
        BlockKind::Image { .. } => IconName::Image,
        BlockKind::Spacer { cut_mark: true, .. } => IconName::Scissors,
        BlockKind::Spacer { .. } => IconName::MoveHorizontal,
    }
}

fn block_title(kind: &BlockKind) -> &'static str {
    match kind {
        BlockKind::Text { .. } => "Text",
        BlockKind::QrCode { .. } => "QR Code",
        BlockKind::Barcode { .. } => "Barcode",
        BlockKind::Image { .. } => "Image",
        BlockKind::Spacer { cut_mark: true, .. } => "Cut Spacer",
        BlockKind::Spacer { .. } => "Spacer",
    }
}

fn block_summary(kind: &BlockKind) -> String {
    match kind {
        BlockKind::Text {
            content,
            font_family,
            font_size_px,
            ..
        } => {
            let first = content.lines().next().unwrap_or("").trim();
            let preview = if first.is_empty() { "(empty)" } else { first };
            let size_lbl = match font_size_px {
                Some(px) => format!("{px:.0}px"),
                None => "Auto".to_string(),
            };
            let short_font = font_family.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
            format!("{preview} · {short_font} {size_lbl}")
        }
        BlockKind::Barcode {
            data, symbology, ..
        } => {
            let sym = match symbology {
                labelapp_core::BarcodeSymbology::Code128 => "Code128",
                labelapp_core::BarcodeSymbology::Code39 => "Code39",
                labelapp_core::BarcodeSymbology::Ean13 => "EAN13",
            };
            if data.trim().is_empty() {
                format!("{sym} · (empty)")
            } else {
                format!("{sym} · {}", data.trim())
            }
        }
        BlockKind::Spacer {
            width_mm,
            cut_mark: true,
        } => format!("{width_mm:.1} mm · Cut Mark"),
        BlockKind::Spacer { width_mm, .. } => format!("{width_mm:.1} mm · Gap"),
        _ => kind.summary(),
    }
}

impl RenderOnce for BlockListRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let focus_handle = match self.focus_handle {
            Some(handle) => handle,
            None => window
                .use_keyed_state(
                    ElementId::NamedInteger("block-row-focus".into(), self.block.id),
                    cx,
                    |_, cx| cx.focus_handle(),
                )
                .read(cx)
                .clone(),
        };
        let force_state = window
            .use_keyed_state(
                ElementId::NamedInteger("block-row-force".into(), self.block.id),
                cx,
                |_, _| Rc::new(Cell::new(false)),
            )
            .read(cx)
            .clone();
        let is_focused = focus_handle.is_focused(window);

        let bg = if self.selected {
            tokens.active_row_bg
        } else {
            tokens.panel_bg
        };
        let block_id = self.block.id;
        let enabled = self.block.enabled;
        let title = block_title(&self.block.kind);
        let summary = block_summary(&self.block.kind);
        let icon = block_icon(&self.block.kind);

        let on_select = self.on_select;
        let on_move_up = self.on_move_up;
        let on_move_down = self.on_move_down;
        let on_toggle_enabled = self.on_toggle_enabled;
        let on_delete = self.on_delete;
        let on_step_focus = self.on_step_focus;

        let icon_btn = |btn_id: (&'static str, u64),
                        icon_name: IconName,
                        disabled: bool,
                        tooltip_text: &'static str,
                        haptic: HapticPattern,
                        handler: ClickHandler| {
            div()
                .id(btn_id)
                .w(px(16.))
                .h(px(18.))
                .rounded(px(3.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(ui_text_size(10.5))
                .text_color(if disabled {
                    tokens.muted.alpha(0.35)
                } else {
                    tokens.muted
                })
                .when(!disabled, |this| {
                    this.cursor_pointer()
                        .hover(|s| s.bg(tokens.control_bg).text_color(tokens.text))
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tooltip_text)
                                .build(window, cx)
                        })
                        .on_click(move |e, w, cx| {
                            perform_haptic(haptic);
                            handler(e, w, cx);
                        })
                })
                .child(icon_name)
        };

        let key_move_up = on_move_up.clone();
        let key_move_down = on_move_down.clone();
        let key_toggle = on_toggle_enabled.clone();
        let force_toggle = on_toggle_enabled.clone();
        let key_delete = on_delete.clone();
        let can_up = self.index > 0;
        let can_down = self.index + 1 < self.total;
        let can_del = self.total > 1;

        h_flex()
            .id(self.id)
            .track_focus(&focus_handle.tab_stop(true))
            .w_full()
            .h(px(46.))
            .relative()
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(8.))
            .items_center()
            .bg(bg)
            .border_b_1()
            .border_color(if is_focused { tokens.accent } else { tokens.hairline })
            .hover(|s| {
                if self.selected {
                    s
                } else {
                    s.bg(tokens.hover_row_bg)
                }
            })
            .cursor_pointer()
            .on_click(move |e, w, cx| {
                perform_haptic(HapticPattern::LevelChange);
                on_select(e, w, cx);
            })
            .on_key_down(move |event, w, cx| {
                let mods = event.keystroke.modifiers;
                match event.keystroke.key.as_str() {
                    "up" if mods.alt && !mods.control && !mods.platform => {
                        if can_up {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::Alignment);
                            key_move_up(&ClickEvent::default(), w, cx);
                        }
                    }
                    "down" if mods.alt && !mods.control && !mods.platform => {
                        if can_down {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::Alignment);
                            key_move_down(&ClickEvent::default(), w, cx);
                        }
                    }
                    "up" if !mods.modified() => {
                        if let Some(step) = &on_step_focus {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            step(-1, w, cx);
                        }
                    }
                    "down" if !mods.modified() => {
                        if let Some(step) = &on_step_focus {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            step(1, w, cx);
                        }
                    }
                    "v" | "h" if !mods.modified() => {
                        cx.stop_propagation();
                        perform_haptic(HapticPattern::Generic);
                        key_toggle(&ClickEvent::default(), w, cx);
                    }
                    "backspace" | "delete" if !mods.modified() && can_del => {
                        cx.stop_propagation();
                        perform_haptic(HapticPattern::Generic);
                        key_delete(&ClickEvent::default(), w, cx);
                    }
                    _ => {}
                }
            })
            .on_mouse_pressure(move |event, w, cx| {
                let is_force = event.stage == PressureStage::Force;
                let prev = force_state.replace(is_force);
                if is_force && !prev {
                    cx.stop_propagation();
                    perform_haptic(HapticPattern::Alignment);
                    force_toggle(&ClickEvent::default(), w, cx);
                }
            })
            .when(self.selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .bottom(px(0.))
                        .w(px(2.5))
                        .bg(tokens.accent),
                )
            })
            .child(
                div()
                    .w(px(16.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(ui_text_size(14.))
                    .text_color(if self.selected {
                        tokens.accent
                    } else if enabled {
                        tokens.muted
                    } else {
                        tokens.muted.alpha(0.45)
                    })
                    .child(icon),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(ui_text_size(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if enabled {
                                        tokens.text
                                    } else {
                                        tokens.muted
                                    })
                                    .child(title),
                            )
                            .when(!enabled, |this| {
                                this.child(
                                    div()
                                        .text_size(ui_text_size(9.5))
                                        .font_family(tokens.mono_font.clone())
                                        .text_color(tokens.muted)
                                        .child("(off)"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(ui_text_size(9.5))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.muted)
                            .truncate()
                            .child(summary),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(1.))
                    .child(icon_btn(
                        ("blk-up", block_id),
                        IconName::ArrowUp,
                        self.index == 0,
                        "Move Left / Up (⌥↑)",
                        HapticPattern::Alignment,
                        on_move_up,
                    ))
                    .child(icon_btn(
                        ("blk-dn", block_id),
                        IconName::ArrowDown,
                        self.index + 1 >= self.total,
                        "Move Right / Down (⌥↓)",
                        HapticPattern::Alignment,
                        on_move_down,
                    ))
                    .child(icon_btn(
                        ("blk-vis", block_id),
                        if enabled {
                            IconName::Eye
                        } else {
                            IconName::EyeOff
                        },
                        false,
                        if enabled {
                            "Hide Block (V)"
                        } else {
                            "Show Block (V)"
                        },
                        HapticPattern::Generic,
                        on_toggle_enabled,
                    ))
                    .child(icon_btn(
                        ("blk-del", block_id),
                        IconName::Close,
                        self.total <= 1,
                        "Remove Block (⌫)",
                        HapticPattern::Generic,
                        on_delete,
                    )),
            )
    }
}
