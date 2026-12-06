use crate::model::TapeSpec;
use crate::render::RenderedLabel;

/// Physical RGB palette of a TZe tape cassette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapePalette {
    pub tape_rgb: [u8; 3],
    pub ink_rgb: [u8; 3],
    pub is_clear: bool,
}

/// BGRA buffer ready to upload into GPUI's `RenderImage`.
#[derive(Debug, Clone)]
pub struct PreviewComposite {
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub tape_height_px: u32,
    pub printable_offset_y: u32,
}

impl PreviewComposite {
    pub fn into_rgba(self) -> Option<image::RgbaImage> {
        let mut rgba = self.bgra;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        image::RgbaImage::from_raw(self.width, self.height, rgba)
    }
}

/// Map Brother TZe `tape_color` and `text_color` bytes to realistic RGB values.
pub fn tape_palette(tape: TapeSpec) -> TapePalette {
    let (tape_rgb, is_clear) = match tape.tape_color {
        0x01 => ([247, 247, 245], false), // White
        0x03 => ([226, 232, 238], true),  // Clear
        0x04 => ([214, 52, 52], false),   // Red
        0x05 => ([42, 108, 204], false),  // Blue
        0x06 => ([246, 212, 46], false),  // Yellow
        0x07 => ([46, 152, 82], false),   // Green
        0x08 => ([28, 30, 34], false),    // Black
        0x09 => ([226, 232, 238], true),  // Clear (white text)
        0x20 => ([242, 241, 237], false), // Matte White
        0x21 => ([220, 226, 232], true),  // Matte Clear
        0x22 => ([198, 202, 208], false), // Matte Silver
        0x23 => ([214, 184, 114], false), // Satin Gold
        0x24 => ([206, 210, 216], false), // Satin Silver
        0x30 => ([54, 118, 204], false),  // Blue (D)
        0x31 => ([210, 62, 62], false),   // Red (D)
        0x40 => ([255, 118, 34], false),  // Fluorescent Orange
        0x41 => ([238, 248, 56], false),  // Fluorescent Yellow
        0x50 => ([224, 102, 150], false), // Berry Pink (S)
        0x51 => ([214, 218, 222], false), // Light Gray (S)
        0x52 => ([146, 212, 72], false),  // Lime Green (S)
        0x60 => ([245, 222, 102], false), // Yellow (F)
        0x61 => ([244, 158, 186], false), // Pink (F)
        0x62 => ([116, 176, 238], false), // Blue (F)
        0x70 | 0x71 => ([248, 248, 246], false), // Heat-shrink tube
        0x90 => ([247, 247, 245], false), // Flex ID White
        0x91 => ([246, 212, 46], false),  // Flex ID Yellow
        _ => ([244, 244, 242], false),
    };

    let ink_rgb = match tape.text_color {
        0x01 => [252, 252, 252], // White
        0x04 => [206, 36, 36],   // Red
        0x05 => [30, 88, 186],   // Blue
        0x0A => [212, 174, 74],  // Gold
        _ => [18, 20, 24],       // Black (0x08 & default)
    };

    TapePalette {
        tape_rgb,
        ink_rgb,
        is_clear,
    }
}

/// Composite a 1-bit [`RenderedLabel`] onto a full physical-height TZe tape strip (BGRA).
pub fn composite_tape_preview(
    rendered: &RenderedLabel,
    tape: TapeSpec,
    show_pixel_grid: bool,
) -> PreviewComposite {
    let palette = tape_palette(tape);
    let phys_h = (((tape.width_mm as f32) * (rendered.dpi as f32)) / 25.4)
        .round()
        .max(rendered.bitmap.height() as f32) as u32;
    let width = rendered.bitmap.width().max(1);
    let bmp_h = rendered.bitmap.height();
    let offset_y = phys_h.saturating_sub(bmp_h) / 2;

    let mut bgra = vec![0u8; (width * phys_h * 4) as usize];

    for y in 0..phys_h {
        let is_edge = y == 0 || y + 1 == phys_h;
        let is_printable_border = y == offset_y || y + 1 == offset_y + bmp_h;

        for x in 0..width {
            let mut rgb = palette.tape_rgb;

            if palette.is_clear {
                let checker = ((x / 6) + (y / 6)) % 2 == 0;
                if checker {
                    rgb = [
                        rgb[0].saturating_sub(14),
                        rgb[1].saturating_sub(14),
                        rgb[2].saturating_sub(12),
                    ];
                }
            }

            if is_edge {
                rgb = [
                    rgb[0].saturating_sub(36),
                    rgb[1].saturating_sub(36),
                    rgb[2].saturating_sub(36),
                ];
            } else if is_printable_border && show_pixel_grid {
                rgb = [
                    rgb[0].saturating_sub(18),
                    rgb[1].saturating_sub(18),
                    rgb[2].saturating_sub(18),
                ];
            }

            if y >= offset_y && y < offset_y + bmp_h {
                let bmp_y = y - offset_y;
                if rendered.bitmap.get_pixel(x, bmp_y) {
                    rgb = palette.ink_rgb;
                } else if show_pixel_grid && (x % 2 == 0 || bmp_y % 2 == 0) {
                    rgb = [
                        rgb[0].saturating_sub(6),
                        rgb[1].saturating_sub(6),
                        rgb[2].saturating_sub(6),
                    ];
                }
            }

            let idx = ((y * width + x) * 4) as usize;
            // GPUI RenderImage expects BGRA byte ordering.
            bgra[idx] = rgb[2];
            bgra[idx + 1] = rgb[1];
            bgra[idx + 2] = rgb[0];
            bgra[idx + 3] = 255;
        }
    }

    PreviewComposite {
        bgra,
        width,
        height: phys_h,
        tape_height_px: phys_h,
        printable_offset_y: offset_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LabelDesign;
    use crate::render::{StripRenderer, default_e720bt_device_info};

    #[test]
    fn composite_matches_physical_tape_height_and_bgra_layout() {
        let mut renderer = StripRenderer::new();
        let dev = default_e720bt_device_info();
        let mut design = LabelDesign::default();
        design.tape = TapeSpec {
            width_mm: 12,
            tape_color: 0x06, // Yellow
            text_color: 0x08, // Black
        };

        let rendered = renderer.render(&design, &dev).unwrap();
        let comp = composite_tape_preview(&rendered, design.tape, false);

        assert_eq!(comp.width, rendered.bitmap.width());
        assert!(comp.height >= rendered.bitmap.height());
        assert_eq!(comp.bgra.len(), (comp.width * comp.height * 4) as usize);
        // Check a background pixel inside row 1 is yellowish in BGRA order (R > B).
        let idx = (comp.width as usize + 2) * 4;
        assert!(comp.bgra[idx + 2] > comp.bgra[idx]);
        assert_eq!(comp.bgra[idx + 3], 255);
    }
}
