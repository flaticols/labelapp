use crate::haptics::{HapticPattern, perform_haptic};
use crate::theme::{AppTokens, ui_text_size};
use gpui_kit::assets::IconName;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, h_flex, scroll::ScrollableElement as _, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

fn keyed_focus_handle(
    id: &ElementId,
    suffix: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    window
        .use_keyed_state(
            ElementId::NamedChild(std::sync::Arc::new(id.clone()), suffix.into()),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone()
}

type TabCb = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ClickCb = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type ValueCb<T> = Rc<dyn Fn(&T, &mut Window, &mut App) + 'static>;

#[derive(Clone, PartialEq)]
struct DragTweakSlider(ElementId);

impl Render for DragTweakSlider {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Top 30px title header of the TweakPanel inspector dock.
#[derive(IntoElement)]
pub struct TweakPaneTitle {
    title: SharedString,
    badge: Option<SharedString>,
}

impl TweakPaneTitle {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            badge: None,
        }
    }

    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }
}

impl RenderOnce for TweakPaneTitle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());

        let grip_col = || {
            v_flex()
                .gap(px(2.))
                .child(div().size(px(2.)).rounded_full().bg(tokens.muted))
                .child(div().size(px(2.)).rounded_full().bg(tokens.muted))
                .child(div().size(px(2.)).rounded_full().bg(tokens.muted))
        };

        h_flex()
            .w_full()
            .h(px(30.))
            .px(px(10.))
            .items_center()
            .justify_between()
            .bg(tokens.header_bg)
            .border_b_1()
            .border_color(tokens.border)
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(h_flex().gap(px(2.)).child(grip_col()).child(grip_col()))
                    .child(
                        div()
                            .text_size(ui_text_size(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens.text)
                            .child(self.title),
                    ),
            )
            .when_some(self.badge, |this, badge| {
                this.child(
                    div()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(tokens.well_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .text_size(ui_text_size(9.5))
                        .font_family(tokens.mono_font.clone())
                        .font_weight(FontWeight::BOLD)
                        .text_color(tokens.text)
                        .child(badge),
                )
            })
    }
}

/// Compact 26px tab bar with an accent bottom indicator bar on the selected tab.
#[derive(IntoElement)]
pub struct TweakTabBar {
    id: ElementId,
    tabs: Vec<SharedString>,
    selected: usize,
    on_select: TabCb,
}

impl TweakTabBar {
    pub fn new(
        id: impl Into<ElementId>,
        tabs: Vec<SharedString>,
        selected: usize,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            tabs,
            selected,
            on_select: Rc::new(on_select),
        }
    }
}

impl RenderOnce for TweakTabBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let base_id = self.id.clone();
        let tab_count = self.tabs.len();
        let focus_handles: Vec<FocusHandle> = (0..tab_count)
            .map(|idx| {
                let tab_id = ElementId::NamedChild(
                    std::sync::Arc::new(base_id.clone()),
                    format!("tab-focus-{idx}").into(),
                );
                keyed_focus_handle(&tab_id, "focus", window, cx)
            })
            .collect();

        h_flex()
            .id(self.id)
            .w_full()
            .h(px(26.))
            .bg(tokens.panel_bg)
            .border_b_1()
            .border_color(tokens.border)
            .children(self.tabs.into_iter().enumerate().map(|(idx, label)| {
                let active = idx == self.selected;
                let on_select = self.on_select.clone();
                let on_select_key = self.on_select.clone();
                let focus_handle = focus_handles[idx].clone();
                let is_focused = focus_handle.is_focused(window);
                let prev_focus = idx.checked_sub(1).map(|i| focus_handles[i].clone());
                let next_focus = (idx + 1 < tab_count).then(|| focus_handles[idx + 1].clone());

                div()
                    .id(("tweak-tab", idx))
                    .track_focus(&focus_handle.tab_stop(true))
                    .flex_1()
                    .h_full()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(is_focused, |this| {
                        this.border_1().border_color(tokens.accent)
                    })
                    .hover(|s| s.text_color(tokens.text))
                    .on_click(move |_, window, cx| {
                        perform_haptic(HapticPattern::Alignment);
                        on_select(idx, window, cx);
                    })
                    .on_key_down(move |event, window, cx| {
                        match event.keystroke.key.as_str() {
                            "left" if idx > 0 => {
                                cx.stop_propagation();
                                perform_haptic(HapticPattern::Alignment);
                                on_select_key(idx - 1, window, cx);
                                if let Some(prev) = &prev_focus {
                                    prev.focus(window, cx);
                                }
                            }
                            "right" if idx + 1 < tab_count => {
                                cx.stop_propagation();
                                perform_haptic(HapticPattern::Alignment);
                                on_select_key(idx + 1, window, cx);
                                if let Some(next) = &next_focus {
                                    next.focus(window, cx);
                                }
                            }
                            _ => {}
                        }
                    })
                    .child(
                        div()
                            .text_size(ui_text_size(10.5))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active { tokens.text } else { tokens.muted })
                            .child(label),
                    )
                    .when(active, |this| {
                        this.child(
                            div()
                                .absolute()
                                .bottom(px(0.))
                                .left(px(8.))
                                .right(px(8.))
                                .h(px(2.))
                                .rounded(px(1.))
                                .bg(tokens.accent),
                        )
                    })
            }))
    }
}

/// Collapsible Tweakpane-style folder with an accent pill, chevron, and left accent rail.
#[derive(IntoElement)]
pub struct TweakFolder {
    id: ElementId,
    title: SharedString,
    open: bool,
    on_toggle: Option<ClickCb>,
    trailing: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl TweakFolder {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, open: bool) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            open,
            on_toggle: None,
            trailing: None,
            children: Vec::new(),
        }
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    pub fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing = Some(el.into_any_element());
        self
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.children.push(el.into_any_element());
        self
    }

    pub fn children(mut self, els: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.children
            .extend(els.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl RenderOnce for TweakFolder {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let open = self.open;
        let on_toggle = self.on_toggle;
        let focus_handle = keyed_focus_handle(&self.id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);

        let header = h_flex()
            .id(self.id)
            .w_full()
            .h(px(24.))
            .px(px(10.))
            .items_center()
            .justify_between()
            .bg(tokens.header_bg)
            .border_b_1()
            .border_color(if is_focused { tokens.accent } else { tokens.border })
            .when(on_toggle.is_some(), |this| {
                let on_t = on_toggle.unwrap();
                let on_t_key = on_t.clone();
                this.track_focus(&focus_handle.tab_stop(true))
                    .cursor_pointer()
                    .hover(|s| s.bg(tokens.control_bg))
                    .on_click(move |e, window, cx| {
                        perform_haptic(HapticPattern::Alignment);
                        on_t(e, window, cx);
                    })
                    .on_key_down(move |event, window, cx| {
                        let wants_toggle = match event.keystroke.key.as_str() {
                            "right" => !open,
                            "left" => open,
                            _ => false,
                        };
                        if wants_toggle {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::Alignment);
                            on_t_key(&ClickEvent::default(), window, cx);
                        }
                    })
            })
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(
                        div()
                            .w(px(3.))
                            .h(px(6.))
                            .rounded(px(1.5))
                            .bg(tokens.accent),
                    )
                    .child(
                        div()
                            .text_size(ui_text_size(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens.muted)
                            .child(self.title),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .when_some(self.trailing, |this, el| this.child(el))
                    .child(
                        div()
                            .text_color(tokens.muted)
                            .child(if open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            }),
                    ),
            );

        v_flex()
            .w_full()
            .child(header)
            .when(open, |this| {
                this.child(
                    div()
                        .w_full()
                        .relative()
                        .py(px(3.))
                        .border_b_1()
                        .border_color(tokens.border)
                        .child(
                            div()
                                .absolute()
                                .left(px(4.))
                                .top(px(4.))
                                .bottom(px(4.))
                                .w(px(2.))
                                .rounded(px(1.))
                                .bg(tokens.rail_color),
                        )
                        .child(v_flex().w_full().children(self.children)),
                )
            })
    }
}

/// Standard two-column Tweakpane row (`label` + right `control`).
#[derive(IntoElement)]
pub struct TweakRow {
    label: SharedString,
    control: AnyElement,
}

impl TweakRow {
    pub fn new(label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            label: label.into(),
            control: control.into_any_element(),
        }
    }
}

impl RenderOnce for TweakRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        h_flex()
            .w_full()
            .min_h(px(24.))
            .pl(px(12.))
            .pr(px(10.))
            .py(px(1.5))
            .gap(px(6.))
            .items_center()
            .child(
                div()
                    .w(px(84.))
                    .flex_shrink_0()
                    .text_size(ui_text_size(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tokens.muted)
                    .truncate()
                    .child(self.label),
            )
            .child(div().flex_1().min_w_0().child(self.control))
    }
}

/// Subtle horizontal hairline divider inside a folder.
#[derive(IntoElement)]
pub struct TweakSeparator;

impl RenderOnce for TweakSeparator {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        div()
            .w_full()
            .pl(px(12.))
            .pr(px(10.))
            .py(px(4.))
            .child(div().w_full().h(px(1.)).bg(tokens.hairline))
    }
}

/// Interactive slider row with track, accent fill, circular thumb, step ticks, and mono value well.
#[derive(IntoElement)]
pub struct TweakSliderRow {
    id: ElementId,
    label: SharedString,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    ticks: usize,
    display_value: SharedString,
    on_change: ValueCb<f32>,
}

impl TweakSliderRow {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        display_value: impl Into<SharedString>,
        on_change: impl Fn(&f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value,
            min,
            max,
            step: step.max(0.001),
            ticks: 0,
            display_value: display_value.into(),
            on_change: Rc::new(on_change),
        }
    }

    pub fn ticks(mut self, count: usize) -> Self {
        self.ticks = count;
        self
    }
}

impl RenderOnce for TweakSliderRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let span = (self.max - self.min).max(0.001);
        let ratio = ((self.value - self.min) / span).clamp(0.0, 1.0);
        let id = self.id.clone();

        let bounds_cell = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(id.clone()), "slider-bounds".into()),
                cx,
                |_, _| Rc::new(Cell::new(Bounds::<Pixels>::default())),
            )
            .read(cx)
            .clone();
        let track_w = f32::from(bounds_cell.get().size.width).max(60.0);
        let thumb_left = (ratio * (track_w - 10.0).max(0.0)).clamp(0.0, (track_w - 10.0).max(0.0));
        let fill_w = (ratio * track_w).max(4.0).min(track_w);

        let focus_handle = keyed_focus_handle(&id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);
        let last_haptic_val = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(id.clone()), "haptic-val".into()),
                cx,
                |_, _| Rc::new(Cell::new(self.value)),
            )
            .read(cx)
            .clone();
        last_haptic_val.set(self.value);
        let scroll_accum = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(id.clone()), "scroll-accum".into()),
                cx,
                |_, _| Rc::new(Cell::new(0.0_f32)),
            )
            .read(cx)
            .clone();

        let min = self.min;
        let max = self.max;
        let step = self.step;
        let current_val = self.value;
        let on_change = self.on_change.clone();
        let emit_slider_change = Rc::new({
            let on_change = on_change.clone();
            move |next: f32, window: &mut Window, cx: &mut App| {
                let clamped = next.clamp(min, max);
                let prev = last_haptic_val.get();
                if (clamped - prev).abs() >= step * 0.4 {
                    last_haptic_val.set(clamped);
                    let at_edge = (clamped - min).abs() < step * 0.25
                        || (clamped - max).abs() < step * 0.25;
                    perform_haptic(if at_edge {
                        HapticPattern::Alignment
                    } else {
                        HapticPattern::LevelChange
                    });
                }
                on_change(&clamped, window, cx);
            }
        });
        let quantize_at = move |pos_x: Pixels, bounds: Bounds<Pixels>| -> f32 {
            let w = f32::from(bounds.size.width).max(1.0);
            let r = ((f32::from(pos_x) - f32::from(bounds.origin.x)) / w).clamp(0.0, 1.0);
            let raw = min + r * (max - min);
            let stepped = ((raw - min) / step).round() * step + min;
            stepped.clamp(min, max)
        };

        let bounds_for_prepaint = bounds_cell.clone();
        let bounds_for_down = bounds_cell.clone();
        let emit_down = emit_slider_change.clone();
        let bounds_for_drag = bounds_cell;
        let emit_drag = emit_slider_change.clone();
        let emit_key = emit_slider_change.clone();
        let emit_scroll = emit_slider_change;
        let drag_id = id.clone();

        let slider_track = div()
            .id(id.clone())
            .track_focus(&focus_handle.tab_stop(true))
            .flex_1()
            .h(px(20.))
            .rounded(px(3.))
            .relative()
            .flex()
            .items_center()
            .cursor_pointer()
            .when(is_focused, |this| {
                this.border_1().border_color(tokens.accent)
            })
            .on_prepaint(move |bounds, _, _| {
                bounds_for_prepaint.set(bounds);
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let bounds = bounds_for_down.get();
                let next = quantize_at(event.position.x, bounds);
                emit_down(next, window, cx);
            })
            .on_drag(DragTweakSlider(drag_id.clone()), |drag, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| drag.clone())
            })
            .on_drag_move::<DragTweakSlider>(move |event, window, cx| {
                if event.drag(cx).0 == drag_id {
                    let bounds = bounds_for_drag.get();
                    let next = quantize_at(event.event.position.x, bounds);
                    emit_drag(next, window, cx);
                }
            })
            .on_key_down(move |event, window, cx| {
                let mult = if event.keystroke.modifiers.shift {
                    5.0
                } else {
                    1.0
                };
                let next = match event.keystroke.key.as_str() {
                    "left" | "down" => Some(current_val - step * mult),
                    "right" | "up" => Some(current_val + step * mult),
                    "home" => Some(min),
                    "end" => Some(max),
                    _ => None,
                };
                if let Some(next_val) = next {
                    cx.stop_propagation();
                    let stepped = (((next_val - min) / step).round() * step + min).clamp(min, max);
                    emit_key(stepped, window, cx);
                }
            })
            .on_scroll(move |event, window, cx| {
                let ScrollDelta::Pixels(delta) = event.delta else {
                    return;
                };
                let dx = f32::from(delta.x);
                let dy = f32::from(delta.y);
                if dx.abs() <= dy.abs() * 1.2 {
                    return;
                }
                cx.stop_propagation();
                let acc = scroll_accum.get() + dx;
                let threshold = 10.0_f32;
                let steps = (acc / threshold).trunc();
                scroll_accum.set(acc - steps * threshold);
                if steps != 0.0 {
                    let raw = current_val + steps * step;
                    let stepped = (((raw - min) / step).round() * step + min).clamp(min, max);
                    emit_scroll(stepped, window, cx);
                }
            })
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(tokens.track_bg)
                    .relative()
                    .child(
                        div()
                            .h(px(4.))
                            .w(px(fill_w))
                            .rounded(px(2.))
                            .bg(tokens.accent),
                    ),
            )
            .when(self.ticks > 0, |this| {
                this.children((1..=self.ticks).map(|i| {
                    let frac = i as f32 / (self.ticks + 1) as f32;
                    let x = frac * track_w;
                    div()
                        .absolute()
                        .left(px(x))
                        .bottom(px(2.))
                        .w(px(1.))
                        .h(px(3.))
                        .bg(tokens.border)
                }))
            })
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px(5.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(tokens.thumb_color)
                    .border_1()
                    .border_color(tokens.border),
            );

        let value_box = div()
            .w(px(56.))
            .h(px(20.))
            .flex_shrink_0()
            .rounded(px(3.))
            .bg(tokens.well_bg)
            .border_1()
            .border_color(tokens.border)
            .flex()
            .items_center()
            .justify_end()
            .px(px(6.))
            .text_size(ui_text_size(9.5))
            .font_family(tokens.mono_font.clone())
            .text_color(tokens.text)
            .child(self.display_value);

        TweakRow::new(
            self.label,
            h_flex().w_full().gap(px(6.)).items_center().child(slider_track).child(value_box),
        )
    }
}

/// Stepper row (`-` | mono value well | `+`).
#[derive(IntoElement)]
pub struct TweakStepperRow {
    id: ElementId,
    label: SharedString,
    value_text: SharedString,
    can_dec: bool,
    can_inc: bool,
    on_dec: ClickCb,
    on_inc: ClickCb,
}

impl TweakStepperRow {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value_text: impl Into<SharedString>,
        on_dec: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_inc: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value_text: value_text.into(),
            can_dec: true,
            can_inc: true,
            on_dec: Rc::new(on_dec),
            on_inc: Rc::new(on_inc),
        }
    }

    pub fn can_dec(mut self, enabled: bool) -> Self {
        self.can_dec = enabled;
        self
    }

    pub fn can_inc(mut self, enabled: bool) -> Self {
        self.can_inc = enabled;
        self
    }
}

impl RenderOnce for TweakStepperRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let focus_handle = keyed_focus_handle(&self.id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);
        let scroll_accum = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "scroll-accum".into()),
                cx,
                |_, _| Rc::new(Cell::new(0.0_f32)),
            )
            .read(cx)
            .clone();
        let row_id = self.id.clone();
        let dec_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "dec".into());
        let inc_id = ElementId::NamedChild(std::sync::Arc::new(self.id), "inc".into());
        let on_dec = self.on_dec;
        let on_inc = self.on_inc;
        let on_dec_key = on_dec.clone();
        let on_inc_key = on_inc.clone();
        let on_dec_scroll = on_dec.clone();
        let on_inc_scroll = on_inc.clone();
        let can_dec = self.can_dec;
        let can_inc = self.can_inc;

        let step_btn = |btn_id: ElementId, glyph: &'static str, enabled: bool| {
            div()
                .id(btn_id)
                .size(px(20.))
                .flex_shrink_0()
                .rounded(px(3.))
                .bg(tokens.control_bg)
                .border_1()
                .border_color(tokens.border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(ui_text_size(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if enabled { tokens.text } else { tokens.muted.alpha(0.45) })
                .when(enabled, |this| {
                    this.cursor_pointer().hover(|s| s.bg(tokens.hover_row_bg))
                })
                .child(glyph)
        };

        TweakRow::new(
            self.label,
            h_flex()
                .id(row_id)
                .track_focus(&focus_handle.tab_stop(true))
                .w_full()
                .gap(px(4.))
                .items_center()
                .rounded(px(3.))
                .when(is_focused, |this| {
                    this.border_1().border_color(tokens.accent)
                })
                .on_key_down(move |event, window, cx| {
                    match event.keystroke.key.as_str() {
                        "left" | "down" | "-" if can_dec => {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            on_dec_key(&ClickEvent::default(), window, cx);
                        }
                        "right" | "up" | "+" | "=" if can_inc => {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            on_inc_key(&ClickEvent::default(), window, cx);
                        }
                        _ => {}
                    }
                })
                .on_scroll(move |event, window, cx| {
                    let ScrollDelta::Pixels(delta) = event.delta else {
                        return;
                    };
                    let dx = f32::from(delta.x);
                    let dy = f32::from(delta.y);
                    if dx.abs() <= dy.abs() * 1.2 {
                        return;
                    }
                    cx.stop_propagation();
                    let acc = scroll_accum.get() + dx;
                    let threshold = 16.0_f32;
                    if acc >= threshold {
                        scroll_accum.set(acc - threshold);
                        if can_inc {
                            perform_haptic(HapticPattern::LevelChange);
                            on_inc_scroll(&ClickEvent::default(), window, cx);
                        }
                    } else if acc <= -threshold {
                        scroll_accum.set(acc + threshold);
                        if can_dec {
                            perform_haptic(HapticPattern::LevelChange);
                            on_dec_scroll(&ClickEvent::default(), window, cx);
                        }
                    } else {
                        scroll_accum.set(acc);
                    }
                })
                .child(step_btn(dec_id, "−", can_dec).when(can_dec, |this| {
                    this.on_click(move |e, w, cx| {
                        perform_haptic(HapticPattern::LevelChange);
                        on_dec(e, w, cx);
                    })
                }))
                .child(
                    div()
                        .flex_1()
                        .h(px(20.))
                        .rounded(px(3.))
                        .bg(tokens.well_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(ui_text_size(10.))
                        .font_family(tokens.mono_font.clone())
                        .text_color(tokens.text)
                        .child(self.value_text),
                )
                .child(step_btn(inc_id, "+", can_inc).when(can_inc, |this| {
                    this.on_click(move |e, w, cx| {
                        perform_haptic(HapticPattern::LevelChange);
                        on_inc(e, w, cx);
                    })
                })),
        )
    }
}

/// Square 16x16 checkbox row matching Tweakpane boolean blades.
#[derive(IntoElement)]
pub struct TweakCheckboxRow {
    id: ElementId,
    label: SharedString,
    checked: bool,
    disabled: bool,
    on_toggle: ValueCb<bool>,
}

impl TweakCheckboxRow {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        checked: bool,
        on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked,
            disabled: false,
            on_toggle: Rc::new(on_toggle),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TweakCheckboxRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let focus_handle = keyed_focus_handle(&self.id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);
        let next = !self.checked;
        let disabled = self.disabled;
        let on_toggle = self.on_toggle;

        TweakRow::new(
            self.label,
            h_flex().w_full().items_center().child(
                div()
                    .id(self.id)
                    .track_focus(&focus_handle.tab_stop(!disabled))
                    .size(px(16.))
                    .rounded(px(3.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(self.checked, |this| {
                        this.bg(if disabled {
                            tokens.accent.alpha(0.45)
                        } else {
                            tokens.accent
                        })
                        .child(
                            div()
                                .text_size(ui_text_size(10.))
                                .text_color(if disabled {
                                    tokens.accent_fg.alpha(0.6)
                                } else {
                                    tokens.accent_fg
                                })
                                .child(IconName::Check),
                        )
                    })
                    .when(!self.checked, |this| {
                        this.bg(if disabled {
                            tokens.well_bg.alpha(0.45)
                        } else {
                            tokens.well_bg
                        })
                        .border_1()
                        .border_color(if disabled {
                            tokens.border.alpha(0.45)
                        } else if is_focused {
                            tokens.accent
                        } else {
                            tokens.border
                        })
                        .when(!disabled, |s| s.hover(|h| h.border_color(tokens.accent)))
                    })
                    .when(!disabled && is_focused && self.checked, |this| {
                        this.border_2().border_color(tokens.text)
                    })
                    .when(!disabled, |this| {
                        this.cursor_pointer().on_click(move |_, w, cx| {
                            perform_haptic(HapticPattern::Generic);
                            on_toggle(&next, w, cx);
                        })
                    }),
            ),
        )
    }
}

/// Compact segmented button row inside TweakPanel.
#[derive(IntoElement)]
pub struct TweakSegmentedRow {
    id: ElementId,
    label: SharedString,
    options: Vec<SharedString>,
    selected: usize,
    on_select: ValueCb<usize>,
}

impl TweakSegmentedRow {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: Vec<SharedString>,
        selected: usize,
        on_select: impl Fn(&usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            selected,
            on_select: Rc::new(on_select),
        }
    }
}

impl RenderOnce for TweakSegmentedRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let focus_handle = keyed_focus_handle(&self.id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);
        let count = self.options.len();
        let selected = self.selected;
        let on_select_key = self.on_select.clone();
        let row_id = self.id.clone();
        let base_id = std::sync::Arc::new(self.id);

        TweakRow::new(
            self.label,
            h_flex()
                .id(row_id)
                .track_focus(&focus_handle.tab_stop(true))
                .w_full()
                .gap(px(4.))
                .items_center()
                .rounded(px(4.))
                .when(is_focused, |this| {
                    this.border_1().border_color(tokens.accent)
                })
                .on_key_down(move |event, w, cx| {
                    let next = match event.keystroke.key.as_str() {
                        "left" if selected > 0 => Some(selected - 1),
                        "right" if selected + 1 < count => Some(selected + 1),
                        "home" if count > 0 => Some(0),
                        "end" if count > 0 => Some(count - 1),
                        _ => None,
                    };
                    if let Some(idx) = next {
                        cx.stop_propagation();
                        perform_haptic(HapticPattern::Alignment);
                        on_select_key(&idx, w, cx);
                    }
                })
                .children(self.options.into_iter().enumerate().map(|(idx, lbl)| {
                    let active = idx == self.selected;
                    let on_select = self.on_select.clone();
                    let opt_id = ElementId::NamedChild(base_id.clone(), format!("seg-{idx}").into());
                    div()
                        .id(opt_id)
                        .flex_1()
                        .h(px(20.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .px(px(4.))
                        .text_size(ui_text_size(10.))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .when(active, |this| {
                            this.bg(tokens.accent).text_color(tokens.accent_fg)
                        })
                        .when(!active, |this| {
                            this.bg(tokens.control_bg)
                                .border_1()
                                .border_color(tokens.border)
                                .text_color(tokens.muted)
                                .hover(|s| s.text_color(tokens.text))
                        })
                        .on_click(move |_, w, cx| {
                            perform_haptic(HapticPattern::Alignment);
                            on_select(&idx, w, cx);
                        })
                        .child(lbl)
                })),
        )
    }
}

/// Tape stock color swatch + mono summary row (`#FACC15 · 24mm`).
#[derive(IntoElement)]
pub struct TweakSwatchRow {
    id: ElementId,
    label: SharedString,
    swatch_color: Hsla,
    text: SharedString,
    on_click: Option<ClickCb>,
}

impl TweakSwatchRow {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        swatch_color: Hsla,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            swatch_color,
            text: text.into(),
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TweakSwatchRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let on_click = self.on_click;
        let focus_handle = keyed_focus_handle(&self.id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);

        TweakRow::new(
            self.label,
            h_flex()
                .id(self.id)
                .w_full()
                .gap(px(4.))
                .items_center()
                .rounded(px(3.))
                .when_some(on_click, |this, handler| {
                    this.track_focus(&focus_handle.tab_stop(true))
                        .cursor_pointer()
                        .when(is_focused, |this| {
                            this.border_1().border_color(tokens.accent)
                        })
                        .on_click(move |e, w, cx| {
                            perform_haptic(HapticPattern::Alignment);
                            handler(e, w, cx);
                        })
                })
                .child(
                    div()
                        .w(px(20.))
                        .h(px(18.))
                        .flex_shrink_0()
                        .rounded(px(3.))
                        .bg(self.swatch_color)
                        .border_1()
                        .border_color(tokens.border),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(20.))
                        .rounded(px(3.))
                        .bg(tokens.well_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .text_size(ui_text_size(9.5))
                        .font_family(tokens.mono_font.clone())
                        .text_color(tokens.text)
                        .truncate()
                        .child(self.text),
                ),
        )
    }
}

/// Live sparkline graph monitor row (e.g. `Strip Width`).
#[derive(IntoElement)]
pub struct TweakMonitorGraphRow {
    label: SharedString,
    values: Vec<f32>,
    reading: SharedString,
}

impl TweakMonitorGraphRow {
    pub fn new(
        label: impl Into<SharedString>,
        values: Vec<f32>,
        reading: impl Into<SharedString>,
    ) -> Self {
        Self {
            label: label.into(),
            values,
            reading: reading.into(),
        }
    }
}

impl RenderOnce for TweakMonitorGraphRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let values = self.values;
        let grid_color = tokens.grid_color;
        let line_color = tokens.accent;
        let fill_color = tokens.rail_color;

        let chart_well = div()
            .w_full()
            .h(px(44.))
            .rounded(px(4.))
            .bg(tokens.well_bg)
            .border_1()
            .border_color(tokens.border)
            .overflow_hidden()
            .relative()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        if w <= 2.0 || h <= 2.0 {
                            return;
                        }
                        // 3 horizontal gridlines
                        for frac in [0.25_f32, 0.5, 0.75] {
                            let y = bounds.origin.y + px(h * frac);
                            window.paint_quad(fill(
                                Bounds::new(point(bounds.origin.x, y), size(bounds.size.width, px(1.))),
                                grid_color,
                            ));
                        }

                        if values.is_empty() {
                            return;
                        }
                        let mut min_v = values.iter().copied().fold(f32::INFINITY, f32::min);
                        let mut max_v = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                        if (max_v - min_v).abs() < 1.0 {
                            min_v = (min_v - 5.0).max(0.0);
                            max_v += 5.0;
                        }
                        let range = (max_v - min_v).max(1.0);
                        let pad_x = 6.0_f32;
                        let pad_top = 12.0_f32;
                        let pad_bot = 4.0_f32;
                        let plot_w = (w - pad_x * 2.0).max(1.0);
                        let plot_h = (h - pad_top - pad_bot).max(1.0);
                        let bottom_y = bounds.origin.y + px(h - pad_bot);

                        let pts: Vec<Point<Pixels>> = if values.len() == 1 {
                            let norm = ((values[0] - min_v) / range).clamp(0.0, 1.0);
                            let y = bounds.origin.y + px(pad_top + (1.0 - norm) * plot_h);
                            vec![
                                point(bounds.origin.x + px(pad_x), y),
                                point(bounds.origin.x + px(pad_x + plot_w), y),
                            ]
                        } else {
                            let last = (values.len() - 1) as f32;
                            values
                                .iter()
                                .enumerate()
                                .map(|(i, v)| {
                                    let x = bounds.origin.x + px(pad_x + (i as f32 / last) * plot_w);
                                    let norm = ((*v - min_v) / range).clamp(0.0, 1.0);
                                    let y = bounds.origin.y + px(pad_top + (1.0 - norm) * plot_h);
                                    point(x, y)
                                })
                                .collect()
                        };

                        // Area fill
                        let mut fill_pb = PathBuilder::fill();
                        fill_pb.move_to(point(pts[0].x, bottom_y));
                        for p in &pts {
                            fill_pb.line_to(*p);
                        }
                        fill_pb.line_to(point(pts[pts.len() - 1].x, bottom_y));
                        fill_pb.line_to(point(pts[0].x, bottom_y));
                        if let Ok(path) = fill_pb.build() {
                            window.paint_path(path, fill_color);
                        }

                        // Polyline stroke
                        let mut stroke_pb = PathBuilder::stroke(px(1.5));
                        stroke_pb.move_to(pts[0]);
                        for p in &pts[1..] {
                            stroke_pb.line_to(*p);
                        }
                        if let Ok(path) = stroke_pb.build() {
                            window.paint_path(path, line_color);
                        }
                    },
                )
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .right(px(6.))
                    .text_size(ui_text_size(9.5))
                    .font_family(tokens.mono_font.clone())
                    .font_weight(FontWeight::BOLD)
                    .text_color(tokens.text)
                    .child(self.reading),
            );

        TweakRow::new(self.label, chart_well)
    }
}

/// Scrollable mono console log monitor row (e.g. `Printer Log`).
#[derive(IntoElement)]
pub struct TweakMonitorLogRow {
    id: ElementId,
    label: SharedString,
    lines: Vec<String>,
}

impl TweakMonitorLogRow {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        lines: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            lines,
        }
    }
}

impl RenderOnce for TweakMonitorLogRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());

        let log_well = div()
            .id(self.id)
            .w_full()
            .h(px(62.))
            .rounded(px(4.))
            .bg(tokens.well_bg)
            .border_1()
            .border_color(tokens.border)
            .px(px(6.))
            .py(px(4.))
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .gap(px(2.))
                    .children(self.lines.into_iter().map(|line| {
                        div()
                            .w_full()
                            .text_size(ui_text_size(8.5))
                            .line_height(px(12.))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.muted)
                            .truncate()
                            .child(line)
                    })),
            );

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
                    .pt(px(3.))
                    .flex_shrink_0()
                    .text_size(ui_text_size(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tokens.muted)
                    .child(self.label),
            )
            .child(div().flex_1().min_w_0().child(log_well))
    }
}

/// Full-width action button inside TweakPanel (`Print Label (⌘⏎)`, `Print Batch (12)`).
#[derive(IntoElement)]
pub struct TweakActionButton {
    id: ElementId,
    label: SharedString,
    primary: bool,
    danger: bool,
    disabled: bool,
    on_click: ClickCb,
}

impl TweakActionButton {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            primary: false,
            danger: false,
            disabled: false,
            on_click: Rc::new(on_click),
        }
    }

    pub fn primary(mut self, primary: bool) -> Self {
        self.primary = primary;
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TweakActionButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let focus_handle = keyed_focus_handle(&self.id, "focus", window, cx);
        let is_focused = focus_handle.is_focused(window);
        let on_click = self.on_click;
        let disabled = self.disabled;

        let (bg, fg, border_col) = if self.danger {
            (tokens.danger, tokens.accent_fg, tokens.danger)
        } else if self.primary {
            (tokens.accent, tokens.accent_fg, tokens.accent)
        } else {
            (tokens.control_bg, tokens.text, tokens.border)
        };

        div()
            .id(self.id)
            .track_focus(&focus_handle.tab_stop(!disabled))
            .w_full()
            .h(px(24.))
            .rounded(px(4.))
            .bg(if disabled { bg.alpha(0.45) } else { bg })
            .border_1()
            .border_color(if disabled {
                border_col.alpha(0.45)
            } else if is_focused {
                if self.primary || self.danger {
                    tokens.text
                } else {
                    tokens.accent
                }
            } else {
                border_col
            })
            .flex()
            .items_center()
            .justify_center()
            .px(px(8.))
            .text_size(ui_text_size(10.5))
            .font_weight(if self.primary || self.danger {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if disabled { fg.alpha(0.5) } else { fg })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_click(move |e, w, cx| {
                        perform_haptic(HapticPattern::Generic);
                        on_click(e, w, cx);
                    })
            })
            .child(self.label)
    }
}
