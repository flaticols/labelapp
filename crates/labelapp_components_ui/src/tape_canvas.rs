use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewZoom {
    Fit,
    Scale100,
    Scale200,
    Scale300,
}

impl PreviewZoom {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fit => "Fit",
            Self::Scale100 => "1×",
            Self::Scale200 => "2×",
            Self::Scale300 => "3×",
        }
    }

    pub fn factor(self) -> Option<f32> {
        match self {
            Self::Fit => None,
            Self::Scale100 => Some(1.0),
            Self::Scale200 => Some(2.0),
            Self::Scale300 => Some(3.0),
        }
    }
}

/// Center workbench displaying the physical TZe cassette preview, mm ruler,
/// zoom controls, and batch pager.
#[derive(IntoElement)]
pub struct TapePreviewCanvas {
    image: Option<Arc<RenderImage>>,
    width_px: u32,
    height_px: u32,
    length_mm: f32,
    tape_width_mm: u8,
    zoom: PreviewZoom,
    pixel_grid: bool,
    warnings: Vec<String>,
    batch_index: usize,
    batch_total: usize,
    on_zoom: Rc<dyn Fn(PreviewZoom, &mut Window, &mut App) + 'static>,
    on_toggle_grid: Rc<dyn Fn(&mut Window, &mut App) + 'static>,
    on_batch_prev: Rc<dyn Fn(&mut Window, &mut App) + 'static>,
    on_batch_next: Rc<dyn Fn(&mut Window, &mut App) + 'static>,
}

impl TapePreviewCanvas {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        image: Option<Arc<RenderImage>>,
        width_px: u32,
        height_px: u32,
        length_mm: f32,
        tape_width_mm: u8,
        zoom: PreviewZoom,
        pixel_grid: bool,
        warnings: Vec<String>,
        batch_index: usize,
        batch_total: usize,
        on_zoom: impl Fn(PreviewZoom, &mut Window, &mut App) + 'static,
        on_toggle_grid: impl Fn(&mut Window, &mut App) + 'static,
        on_batch_prev: impl Fn(&mut Window, &mut App) + 'static,
        on_batch_next: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            image,
            width_px,
            height_px,
            length_mm,
            tape_width_mm,
            zoom,
            pixel_grid,
            warnings,
            batch_index,
            batch_total,
            on_zoom: Rc::new(on_zoom),
            on_toggle_grid: Rc::new(on_toggle_grid),
            on_batch_prev: Rc::new(on_batch_prev),
            on_batch_next: Rc::new(on_batch_next),
        }
    }
}

impl RenderOnce for TapePreviewCanvas {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let on_zoom = self.on_zoom.clone();
        let on_grid = self.on_toggle_grid.clone();
        let on_prev = self.on_batch_prev.clone();
        let on_next = self.on_batch_next.clone();

        v_flex()
            .size_full()
            .bg(theme.background)
            .child(
                // Compact 30px Zed pane header matching left/right docks
                h_flex()
                    .w_full()
                    .h(px(30.))
                    .px_3()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.muted)
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.muted_foreground)
                                    .child("TAPE PREVIEW"),
                            )
                            .child(div().w(px(1.)).h(px(12.)).bg(theme.border))
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.foreground)
                                    .child(format!(
                                        "{:.1} × {} mm",
                                        self.length_mm, self.tape_width_mm
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .when(self.batch_total > 1, |this| {
                                let idx = self.batch_index;
                                let tot = self.batch_total;
                                this.child(
                                    h_flex()
                                        .mr_2()
                                        .gap_1()
                                        .items_center()
                                        .child(
                                            Button::new("batch-prev")
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::ChevronLeft)
                                                .disabled(idx == 0)
                                                .on_click(move |_, w, cx| on_prev(w, cx)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(theme.mono_font_family.clone())
                                                .text_color(theme.foreground)
                                                .child(format!("{} / {}", idx + 1, tot)),
                                        )
                                        .child(
                                            Button::new("batch-next")
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::ChevronRight)
                                                .disabled(idx + 1 >= tot)
                                                .on_click(move |_, w, cx| on_next(w, cx)),
                                        ),
                                )
                            })
                            .children(
                                [
                                    PreviewZoom::Fit,
                                    PreviewZoom::Scale100,
                                    PreviewZoom::Scale200,
                                    PreviewZoom::Scale300,
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(i, z)| {
                                    let on_zoom = on_zoom.clone();
                                    let mut b = Button::new(("zoom", i))
                                        .xsmall()
                                        .label(z.label())
                                        .on_click(move |_, w, cx| on_zoom(z, w, cx));
                                    if self.zoom == z {
                                        b = b.primary();
                                    } else {
                                        b = b.ghost();
                                    }
                                    b
                                }),
                            )
                            .child({
                                let mut b = Button::new("toggle-pixel-grid")
                                    .xsmall()
                                    .icon(IconName::Grid2x2)
                                    .tooltip("Toggle 180 DPI Pixel Grid")
                                    .on_click(move |_, w, cx| on_grid(w, cx));
                                if self.pixel_grid {
                                    b = b.primary();
                                } else {
                                    b = b.ghost();
                                }
                                b
                            }),
                    ),
            )
            .child({
                let stage = v_flex()
                    .flex_1()
                    .w_full()
                    .p_5()
                    .items_center()
                    .justify_center()
                    .gap_3()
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
                                    .max_h(px(150.))
                                    .object_fit(ObjectFit::Contain),
                            ),
                        };

                        this.child(
                            container_w
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .px_0p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(theme.mono_font_family.clone())
                                                .text_color(theme.muted_foreground)
                                                .child("0 mm"),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .mx_2()
                                                .h(px(1.))
                                                .bg(theme.border),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(theme.mono_font_family.clone())
                                                .text_color(theme.muted_foreground)
                                                .child(format!("{:.1} mm", self.length_mm)),
                                        ),
                                )
                                .child(
                                    div()
                                        .max_w_full()
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(theme.border)
                                        .overflow_hidden()
                                        .child(img_el),
                                ),
                        )
                    })
                    .when(!self.warnings.is_empty(), |this| {
                        this.child(
                            div()
                                .px_2p5()
                                .py_1()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(theme.warning)
                                .bg(theme.muted)
                                .text_xs()
                                .text_color(theme.warning)
                                .child(self.warnings.join(" · ")),
                        )
                    });

                if self.zoom.factor().is_some() {
                    stage.overflow_x_scrollbar().into_any_element()
                } else {
                    stage.into_any_element()
                }
            })
    }
}
