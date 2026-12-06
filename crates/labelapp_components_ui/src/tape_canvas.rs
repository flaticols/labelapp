use crate::haptics::{HapticPattern, perform_haptic};
use crate::theme::{AppTokens, ui_text_size};
use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewZoom {
    Fit,
    Scale100,
    Scale200,
    Scale300,
    /// Continuous zoom percentage (50..=400), e.g. from trackpad pinch-to-zoom.
    Custom(u16),
}

impl PreviewZoom {
    pub fn from_percent(percent: u16) -> Self {
        match percent.clamp(50, 400) {
            100 => Self::Scale100,
            200 => Self::Scale200,
            300 => Self::Scale300,
            other => Self::Custom(other),
        }
    }

    pub fn label(self) -> SharedString {
        match self {
            Self::Fit => "Fit".into(),
            Self::Scale100 => "1×".into(),
            Self::Scale200 => "2×".into(),
            Self::Scale300 => "3×".into(),
            Self::Custom(pct) => {
                if pct % 100 == 0 {
                    format!("{}×", pct / 100).into()
                } else if pct % 10 == 0 {
                    format!("{:.1}×", pct as f32 / 100.0).into()
                } else {
                    format!("{pct}%").into()
                }
            }
        }
    }

    pub fn factor(self) -> Option<f32> {
        match self {
            Self::Fit => None,
            Self::Scale100 => Some(1.0),
            Self::Scale200 => Some(2.0),
            Self::Scale300 => Some(3.0),
            Self::Custom(pct) => Some(pct as f32 / 100.0),
        }
    }

    pub fn zoom_in(self) -> Self {
        match self {
            Self::Fit => Self::Scale100,
            Self::Scale100 => Self::Scale200,
            Self::Scale200 => Self::Scale300,
            Self::Scale300 => Self::Custom(400),
            Self::Custom(pct) => {
                if pct < 100 {
                    Self::Scale100
                } else if pct < 200 {
                    Self::Scale200
                } else if pct < 300 {
                    Self::Scale300
                } else {
                    Self::Custom(400)
                }
            }
        }
    }

    pub fn zoom_out(self) -> Self {
        match self {
            Self::Fit => Self::Fit,
            Self::Scale100 => Self::Fit,
            Self::Scale200 => Self::Scale100,
            Self::Scale300 => Self::Scale200,
            Self::Custom(pct) => {
                if pct <= 100 {
                    Self::Fit
                } else if pct <= 200 {
                    Self::Scale100
                } else if pct <= 300 {
                    Self::Scale200
                } else {
                    Self::Scale300
                }
            }
        }
    }

    pub fn is_detent(self) -> bool {
        matches!(
            self,
            Self::Fit | Self::Scale100 | Self::Scale200 | Self::Scale300
        )
    }
}

/// Pure state machine translating Magic Trackpad pinch gestures into [`PreviewZoom`] updates
/// with magnetic haptic detents at `Fit`, `1×`, `2×`, and `3×`.
#[derive(Debug, Clone, Default)]
pub struct PinchZoomTracker {
    active_scale: Option<f32>,
    last_detent: Option<PreviewZoom>,
}

impl PinchZoomTracker {
    pub fn handle_pinch(
        &mut self,
        phase: TouchPhase,
        delta: f32,
        current: PreviewZoom,
    ) -> Option<(PreviewZoom, Option<HapticPattern>)> {
        match phase {
            TouchPhase::Started => {
                let start_scale = current.factor().unwrap_or(0.85);
                self.active_scale = Some(start_scale);
                self.last_detent = current.is_detent().then_some(current);
                None
            }
            TouchPhase::Moved => {
                let prev_scale = self
                    .active_scale
                    .unwrap_or_else(|| current.factor().unwrap_or(0.85));
                let next_scale = (prev_scale * (1.0 + delta)).clamp(0.45, 4.0);
                self.active_scale = Some(next_scale);

                let next_zoom = if next_scale < 0.72 {
                    PreviewZoom::Fit
                } else if (next_scale - 1.0).abs() <= 0.06 {
                    PreviewZoom::Scale100
                } else if (next_scale - 2.0).abs() <= 0.08 {
                    PreviewZoom::Scale200
                } else if (next_scale - 3.0).abs() <= 0.10 {
                    PreviewZoom::Scale300
                } else {
                    PreviewZoom::from_percent((next_scale * 100.0).round() as u16)
                };

                if next_zoom == current {
                    return None;
                }

                let haptic = if next_zoom.is_detent() {
                    if self.last_detent != Some(next_zoom) {
                        self.last_detent = Some(next_zoom);
                        Some(HapticPattern::Alignment)
                    } else {
                        None
                    }
                } else {
                    self.last_detent = None;
                    None
                };

                Some((next_zoom, haptic))
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.active_scale = None;
                self.last_detent = None;
                None
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct SwipeAccumulator {
    accum_x: f32,
    fired: bool,
}

impl SwipeAccumulator {
    fn feed(&mut self, phase: TouchPhase, dx: f32, dy: f32) -> isize {
        match phase {
            TouchPhase::Started => {
                self.accum_x = 0.0;
                self.fired = false;
                0
            }
            TouchPhase::Moved => {
                if self.fired || dx.abs() <= dy.abs() * 1.25 {
                    return 0;
                }
                self.accum_x += dx;
                if self.accum_x <= -48.0 {
                    self.fired = true;
                    1
                } else if self.accum_x >= 48.0 {
                    self.fired = true;
                    -1
                } else {
                    0
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.accum_x = 0.0;
                self.fired = false;
                0
            }
        }
    }
}

type IndexHandler = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ZoomHandler = Rc<dyn Fn(PreviewZoom, &mut Window, &mut App) + 'static>;
type StepHandler = Rc<dyn Fn(isize, &mut Window, &mut App) + 'static>;
type ForceHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Summary card data for one label inside the bottom batch filmstrip.
#[derive(Debug, Clone)]
pub struct BatchFilmstripItem {
    pub index: usize,
    pub label: String,
    pub length_mm: f32,
    pub tape_rgb: [u8; 3],
    pub ink_rgb: [u8; 3],
    pub is_clear: bool,
}

/// Bottom batch filmstrip showing queued labels with mini tape swatches.
#[derive(IntoElement)]
pub struct BatchFilmstrip {
    title: SharedString,
    count_label: SharedString,
    items: Vec<BatchFilmstripItem>,
    active_index: usize,
    on_select: IndexHandler,
}

impl BatchFilmstrip {
    pub fn new(
        title: impl Into<SharedString>,
        count_label: impl Into<SharedString>,
        items: Vec<BatchFilmstripItem>,
        active_index: usize,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            count_label: count_label.into(),
            items,
            active_index,
            on_select: Rc::new(on_select),
        }
    }
}

fn rgb_from_bytes(c: [u8; 3]) -> Rgba {
    rgb(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32))
}

impl RenderOnce for BatchFilmstrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let active_index = self.active_index;
        let on_select = self.on_select;
        let total_items = self.items.len();

        v_flex()
            .w_full()
            .rounded(px(6.))
            .bg(tokens.panel_bg)
            .border_1()
            .border_color(tokens.border)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .h(px(26.))
                    .px(px(12.))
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
                            .child(self.title),
                    )
                    .child(
                        div()
                            .text_size(ui_text_size(10.))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.accent)
                            .child(self.count_label),
                    ),
            )
            .child(
                h_flex()
                    .id("batch-filmstrip-scroll")
                    .w_full()
                    .h(px(70.))
                    .px(px(12.))
                    .gap(px(10.))
                    .items_center()
                    .overflow_x_scrollbar()
                    .children(self.items.into_iter().map(|item| {
                        let is_active = item.index == active_index;
                        let on_sel = on_select.clone();
                        let on_sel_key = on_select.clone();
                        let idx = item.index;
                        let card_focus = window
                            .use_keyed_state(
                                ElementId::NamedInteger("batch-card-focus".into(), idx as u64),
                                cx,
                                |_, cx| cx.focus_handle(),
                            )
                            .read(cx)
                            .clone();
                        let is_focused = card_focus.is_focused(window);
                        let swatch_bg = if item.is_clear {
                            Hsla::from(rgb(0xd8dfe6))
                        } else {
                            Hsla::from(rgb_from_bytes(item.tape_rgb))
                        };
                        let ink_fg: Hsla = rgb_from_bytes(item.ink_rgb).into();
                        let meta = if is_active {
                            format!("#{} · {:.1} mm (active)", idx + 1, item.length_mm)
                        } else {
                            format!("#{} · {:.1} mm", idx + 1, item.length_mm)
                        };

                        v_flex()
                            .id(("batch-card", idx))
                            .track_focus(&card_focus.tab_stop(true))
                            .w(px(166.))
                            .h(px(48.))
                            .flex_shrink_0()
                            .p(px(9.))
                            .gap(px(4.))
                            .rounded(px(4.))
                            .bg(tokens.well_bg)
                            .border_1()
                            .border_color(if is_focused || is_active {
                                tokens.accent
                            } else {
                                tokens.border
                            })
                            .cursor_pointer()
                            .hover(|s| {
                                if is_active {
                                    s
                                } else {
                                    s.border_color(tokens.muted)
                                }
                            })
                            .on_click(move |_, w, cx| {
                                perform_haptic(HapticPattern::LevelChange);
                                on_sel(idx, w, cx);
                            })
                            .on_key_down(move |event, w, cx| {
                                match event.keystroke.key.as_str() {
                                    "enter" | "space" => {
                                        cx.stop_propagation();
                                        perform_haptic(HapticPattern::LevelChange);
                                        on_sel_key(idx, w, cx);
                                    }
                                    "left" if idx > 0 => {
                                        cx.stop_propagation();
                                        perform_haptic(HapticPattern::LevelChange);
                                        on_sel_key(idx - 1, w, cx);
                                    }
                                    "right" if idx + 1 < total_items => {
                                        cx.stop_propagation();
                                        perform_haptic(HapticPattern::LevelChange);
                                        on_sel_key(idx + 1, w, cx);
                                    }
                                    _ => {}
                                }
                            })
                            .child(
                                div()
                                    .w_full()
                                    .h(px(16.))
                                    .px(px(5.))
                                    .rounded(px(2.))
                                    .bg(swatch_bg)
                                    .flex()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(ui_text_size(9.))
                                            .font_family(tokens.mono_font.clone())
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(ink_fg)
                                            .truncate()
                                            .child(item.label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(ui_text_size(9.))
                                    .font_family(tokens.mono_font.clone())
                                    .text_color(if is_active {
                                        tokens.text
                                    } else {
                                        tokens.muted
                                    })
                                    .truncate()
                                    .child(meta),
                            )
                    })),
            )
    }
}

/// Center workbench displaying the physical TZe cassette preview on a CAD dot-grid stage,
/// mm ruler, spec pill, and optional bottom batch filmstrip.
#[derive(IntoElement)]
pub struct TapePreviewCanvas {
    image: Option<Arc<RenderImage>>,
    width_px: u32,
    height_px: u32,
    printable_px: u16,
    dpi: u16,
    length_mm: f32,
    zoom: PreviewZoom,
    warnings: Vec<String>,
    filmstrip: Option<BatchFilmstrip>,
    on_zoom_change: Option<ZoomHandler>,
    on_batch_step: Option<StepHandler>,
    on_force_press: Option<ForceHandler>,
}

impl TapePreviewCanvas {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        image: Option<Arc<RenderImage>>,
        width_px: u32,
        height_px: u32,
        printable_px: u16,
        dpi: u16,
        length_mm: f32,
        zoom: PreviewZoom,
        warnings: Vec<String>,
    ) -> Self {
        Self {
            image,
            width_px,
            height_px,
            printable_px,
            dpi,
            length_mm,
            zoom,
            warnings,
            filmstrip: None,
            on_zoom_change: None,
            on_batch_step: None,
            on_force_press: None,
        }
    }

    pub fn filmstrip(mut self, filmstrip: Option<BatchFilmstrip>) -> Self {
        self.filmstrip = filmstrip;
        self
    }

    pub fn on_zoom_change(
        mut self,
        handler: impl Fn(PreviewZoom, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_zoom_change = Some(Rc::new(handler));
        self
    }

    pub fn on_batch_step(
        mut self,
        handler: impl Fn(isize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_batch_step = Some(Rc::new(handler));
        self
    }

    pub fn on_force_press(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_force_press = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TapePreviewCanvas {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let dot_color = tokens.grid_color;
        let current_zoom = self.zoom;
        let has_batch = self.filmstrip.is_some();

        let pinch_state = window
            .use_keyed_state("tape-canvas-pinch", cx, |_, _| {
                Rc::new(std::cell::RefCell::new(PinchZoomTracker::default()))
            })
            .read(cx)
            .clone();
        let swipe_state = window
            .use_keyed_state("tape-canvas-swipe", cx, |_, _| {
                Rc::new(Cell::new(SwipeAccumulator::default()))
            })
            .read(cx)
            .clone();
        let force_state = window
            .use_keyed_state("tape-canvas-force", cx, |_, _| Rc::new(Cell::new(false)))
            .read(cx)
            .clone();

        let on_zoom_change = self.on_zoom_change;
        let on_batch_step = self.on_batch_step;
        let on_force_press = self.on_force_press;

        let stage_inner = v_flex()
            .flex_1()
            .w_full()
            .p_5()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .when_some(self.image, |this, render_img| {
                let factor = self.zoom.factor();
                let (container_w, img_el) = match factor {
                    Some(scale) => {
                        let w = px(self.width_px as f32 * scale);
                        let h = px(self.height_px as f32 * scale);
                        (div().w(w), img(render_img).w(w).h(h))
                    }
                    None => (
                        div().max_w_full(),
                        img(render_img)
                            .max_w_full()
                            .max_h(px(160.))
                            .object_fit(ObjectFit::Contain),
                    ),
                };

                let ruler_tick_color = tokens.border;
                let ruler = h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(ui_text_size(10.))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.muted)
                            .flex_shrink_0()
                            .child("0 mm"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(8.))
                            .relative()
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |bounds, _, window, _| {
                                        let w = f32::from(bounds.size.width);
                                        if w <= 4.0 {
                                            return;
                                        }
                                        let mid_y = bounds.origin.y + px(3.5);
                                        window.paint_quad(fill(
                                            Bounds::new(
                                                point(bounds.origin.x, mid_y),
                                                size(bounds.size.width, px(1.)),
                                            ),
                                            ruler_tick_color,
                                        ));
                                        let steps = ((w / 32.0).floor() as usize).clamp(4, 18);
                                        for i in 0..=steps {
                                            let x = bounds.origin.x
                                                + px((i as f32 / steps as f32) * (w - 1.0));
                                            window.paint_quad(fill(
                                                Bounds::new(
                                                    point(x, bounds.origin.y + px(1.)),
                                                    size(px(1.), px(6.)),
                                                ),
                                                ruler_tick_color,
                                            ));
                                        }
                                    },
                                )
                                .size_full(),
                            ),
                    )
                    .child(
                        div()
                            .text_size(ui_text_size(10.))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.muted)
                            .flex_shrink_0()
                            .child(format!("{:.1} mm", self.length_mm)),
                    );

                let tape_strip = div()
                    .max_w_full()
                    .relative()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgba(0x00000044))
                    .overflow_hidden()
                    .shadow_md()
                    .child(img_el)
                    .child(
                        div()
                            .absolute()
                            .top(px(1.))
                            .left(px(2.))
                            .right(px(2.))
                            .h(px(2.))
                            .rounded(px(1.))
                            .bg(rgba(0xffffff33)),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(px(1.))
                            .left(px(2.))
                            .right(px(2.))
                            .h(px(2.))
                            .rounded(px(1.))
                            .bg(rgba(0x00000018)),
                    );

                this.child(
                    container_w
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(ruler)
                        .child(tape_strip),
                )
            })
            .child(
                h_flex()
                    .h(px(24.))
                    .px(px(10.))
                    .gap(px(7.))
                    .items_center()
                    .rounded(px(4.))
                    .bg(tokens.pill_bg)
                    .border_1()
                    .border_color(tokens.border)
                    .child(div().size(px(6.)).rounded_full().bg(tokens.accent))
                    .child(
                        div()
                            .text_size(ui_text_size(10.))
                            .font_family(tokens.mono_font.clone())
                            .text_color(tokens.text)
                            .child(format!(
                                "{} DPI Thermal · {} × {} px",
                                self.dpi, self.width_px, self.printable_px
                            )),
                    ),
            )
            .when(!self.warnings.is_empty(), |this| {
                this.child(
                    div()
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(tokens.warning)
                        .bg(tokens.panel_bg)
                        .text_size(ui_text_size(10.5))
                        .text_color(tokens.warning)
                        .child(self.warnings.join(" · ")),
                )
            });

        let stage_area: AnyElement = if self.zoom.factor().is_some() {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_x_scrollbar()
                .child(stage_inner)
                .into_any_element()
        } else {
            stage_inner.into_any_element()
        };

        v_flex()
            .id("tape-preview-stage")
            .size_full()
            .bg(tokens.stage_bg)
            .when_some(on_zoom_change, |this, handler| {
                let pinch = pinch_state.clone();
                this.on_pinch(move |event, window, cx| {
                    cx.stop_propagation();
                    let update = pinch.borrow_mut().handle_pinch(
                        event.phase,
                        event.delta,
                        current_zoom,
                    );
                    if let Some((next_zoom, haptic)) = update {
                        if let Some(pattern) = haptic {
                            perform_haptic(pattern);
                        }
                        handler(next_zoom, window, cx);
                    }
                })
            })
            .when_some(on_batch_step.clone(), |this, handler| {
                let swipe = swipe_state.clone();
                let handler_nav = handler.clone();
                this.when(current_zoom == PreviewZoom::Fit && has_batch, |this| {
                    this.on_scroll(move |event, window, cx| {
                        let ScrollDelta::Pixels(delta) = event.delta else {
                            return;
                        };
                        let mut acc = swipe.get();
                        let step = acc.feed(
                            event.touch_phase,
                            f32::from(delta.x),
                            f32::from(delta.y),
                        );
                        swipe.set(acc);
                        if step != 0 {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            handler(step, window, cx);
                        }
                    })
                })
                .when(has_batch, |this| {
                    this.on_any_mouse_down(move |event, window, cx| match event.button {
                        MouseButton::Navigate(NavigationDirection::Back) => {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            handler_nav(-1, window, cx);
                        }
                        MouseButton::Navigate(NavigationDirection::Forward) => {
                            cx.stop_propagation();
                            perform_haptic(HapticPattern::LevelChange);
                            handler_nav(1, window, cx);
                        }
                        _ => {}
                    })
                })
            })
            .when_some(on_force_press, |this, handler| {
                let force = force_state.clone();
                this.on_mouse_pressure(move |event, window, cx| {
                    let is_force = event.stage == PressureStage::Force;
                    let prev = force.replace(is_force);
                    if is_force && !prev {
                        cx.stop_propagation();
                        perform_haptic(HapticPattern::Alignment);
                        handler(window, cx);
                    }
                })
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |bounds, _, window, _| {
                                        let step = 30.0_f32;
                                        let mut y = step;
                                        let h = f32::from(bounds.size.height);
                                        let w = f32::from(bounds.size.width);
                                        while y < h {
                                            let mut x = step;
                                            while x < w {
                                                window.paint_quad(fill(
                                                    Bounds::new(
                                                        point(
                                                            bounds.origin.x + px(x),
                                                            bounds.origin.y + px(y),
                                                        ),
                                                        size(px(1.5), px(1.5)),
                                                    ),
                                                    dot_color,
                                                ));
                                                x += step;
                                            }
                                            y += step;
                                        }
                                    },
                                )
                                .size_full(),
                            ),
                    )
                    .child(stage_area)
                    .when_some(self.filmstrip, |this, filmstrip| {
                        this.child(
                            div()
                                .w_full()
                                .px(px(24.))
                                .pb(px(16.))
                                .flex_shrink_0()
                                .child(filmstrip),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{PinchZoomTracker, PreviewZoom, SwipeAccumulator};
    use crate::haptics::HapticPattern;
    use gpui_kit::TouchPhase;

    #[test]
    fn preview_zoom_labels_and_factors() {
        assert_eq!(PreviewZoom::Fit.label(), "Fit");
        assert_eq!(PreviewZoom::Fit.factor(), None);
        assert_eq!(PreviewZoom::Scale100.label(), "1×");
        assert_eq!(PreviewZoom::Scale100.factor(), Some(1.0));
        assert_eq!(PreviewZoom::Scale200.factor(), Some(2.0));
        assert_eq!(PreviewZoom::Scale300.factor(), Some(3.0));
        assert_eq!(PreviewZoom::from_percent(150).label(), "1.5×");
        assert_eq!(PreviewZoom::from_percent(200), PreviewZoom::Scale200);
        assert_eq!(PreviewZoom::Fit.zoom_in(), PreviewZoom::Scale100);
        assert_eq!(PreviewZoom::Scale100.zoom_out(), PreviewZoom::Fit);
        assert_eq!(PreviewZoom::Custom(150).zoom_in(), PreviewZoom::Scale200);
        assert_eq!(PreviewZoom::Custom(150).zoom_out(), PreviewZoom::Scale100);
    }

    #[test]
    fn pinch_tracker_snaps_with_alignment_haptic_at_detents() {
        let mut tracker = PinchZoomTracker::default();
        assert!(
            tracker
                .handle_pinch(TouchPhase::Started, 0.0, PreviewZoom::Fit)
                .is_none()
        );
        // Pinch out past 1.0x detent (~0.85 * 1.18 = 1.003 -> Scale100)
        let res = tracker.handle_pinch(TouchPhase::Moved, 0.18, PreviewZoom::Fit);
        assert_eq!(
            res,
            Some((PreviewZoom::Scale100, Some(HapticPattern::Alignment)))
        );
        // Continue moving past 1.0x without re-triggering detent haptic
        let res2 = tracker.handle_pinch(TouchPhase::Moved, 0.35, PreviewZoom::Scale100);
        assert_eq!(res2, Some((PreviewZoom::Custom(135), None)));
        // Pinch back in below 0.72 -> Fit with Alignment haptic
        let res3 = tracker.handle_pinch(TouchPhase::Moved, -0.55, PreviewZoom::Custom(135));
        assert_eq!(
            res3,
            Some((PreviewZoom::Fit, Some(HapticPattern::Alignment)))
        );
        assert!(
            tracker
                .handle_pinch(TouchPhase::Ended, 0.0, PreviewZoom::Fit)
                .is_none()
        );
    }

    #[test]
    fn horizontal_swipe_accumulator_fires_once_per_gesture() {
        let mut acc = SwipeAccumulator::default();
        assert_eq!(acc.feed(TouchPhase::Started, 0.0, 0.0), 0);
        // Vertical scroll does not trigger horizontal batch flip
        assert_eq!(acc.feed(TouchPhase::Moved, -30.0, -40.0), 0);
        // Horizontal swipe left past threshold fires +1 once
        assert_eq!(acc.feed(TouchPhase::Moved, -55.0, 2.0), 1);
        assert_eq!(acc.feed(TouchPhase::Moved, -40.0, 0.0), 0);
        // Ending resets for next swipe
        assert_eq!(acc.feed(TouchPhase::Ended, 0.0, 0.0), 0);
        assert_eq!(acc.feed(TouchPhase::Started, 0.0, 0.0), 0);
        assert_eq!(acc.feed(TouchPhase::Moved, 52.0, 0.0), -1);
    }
}
