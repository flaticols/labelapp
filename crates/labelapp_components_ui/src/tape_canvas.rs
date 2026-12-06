use crate::theme::AppTokens;
use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::ScrollableElement as _, v_flex};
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

type IndexHandler = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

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
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let active_index = self.active_index;
        let on_select = self.on_select;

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
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens.muted)
                            .child(self.title),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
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
                        let idx = item.index;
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
                            .w(px(166.))
                            .h(px(48.))
                            .flex_shrink_0()
                            .p(px(9.))
                            .gap(px(4.))
                            .rounded(px(4.))
                            .bg(tokens.well_bg)
                            .border_1()
                            .border_color(if is_active {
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
                            .on_click(move |_, w, cx| on_sel(idx, w, cx))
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
                                            .text_size(px(9.))
                                            .font_family(tokens.mono_font.clone())
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(ink_fg)
                                            .truncate()
                                            .child(item.label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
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
        }
    }

    pub fn filmstrip(mut self, filmstrip: Option<BatchFilmstrip>) -> Self {
        self.filmstrip = filmstrip;
        self
    }
}

impl RenderOnce for TapePreviewCanvas {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = AppTokens::from_theme(cx.theme());
        let dot_color = tokens.grid_color;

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
                            .text_size(px(10.))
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
                            .text_size(px(10.))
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
                            .text_size(px(10.))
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
                        .text_size(px(10.5))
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
            .size_full()
            .bg(tokens.stage_bg)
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
    use super::PreviewZoom;

    #[test]
    fn preview_zoom_labels_and_factors() {
        assert_eq!(PreviewZoom::Fit.label(), "Fit");
        assert_eq!(PreviewZoom::Fit.factor(), None);
        assert_eq!(PreviewZoom::Scale100.label(), "1×");
        assert_eq!(PreviewZoom::Scale100.factor(), Some(1.0));
        assert_eq!(PreviewZoom::Scale200.factor(), Some(2.0));
        assert_eq!(PreviewZoom::Scale300.factor(), Some(3.0));
    }
}
