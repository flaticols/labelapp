use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Alignment of text lines inside a text block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BlockTextAlign {
    Left,
    #[default]
    Center,
    Right,
}

impl From<BlockTextAlign> for ptouch_render::text::TextAlign {
    fn from(value: BlockTextAlign) -> Self {
        match value {
            BlockTextAlign::Left => ptouch_render::text::TextAlign::Left,
            BlockTextAlign::Center => ptouch_render::text::TextAlign::Center,
            BlockTextAlign::Right => ptouch_render::text::TextAlign::Right,
        }
    }
}

/// QR error correction level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QrEcLevel {
    L,
    #[default]
    M,
    Q,
    H,
}

impl From<QrEcLevel> for qrcode::EcLevel {
    fn from(value: QrEcLevel) -> Self {
        match value {
            QrEcLevel::L => qrcode::EcLevel::L,
            QrEcLevel::M => qrcode::EcLevel::M,
            QrEcLevel::Q => qrcode::EcLevel::Q,
            QrEcLevel::H => qrcode::EcLevel::H,
        }
    }
}

/// 1D barcode symbology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BarcodeSymbology {
    #[default]
    Code128,
    Code39,
    Ean13,
}

impl BarcodeSymbology {
    pub fn label(self) -> &'static str {
        match self {
            Self::Code128 => "Code 128",
            Self::Code39 => "Code 39",
            Self::Ean13 => "EAN-13",
        }
    }
}

/// Image binarization strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImageBinarize {
    #[default]
    Auto,
    Threshold,
    Dither,
}

impl From<ImageBinarize> for ptouch_render::image_loader::BinarizeMode {
    fn from(value: ImageBinarize) -> Self {
        match value {
            ImageBinarize::Auto => ptouch_render::image_loader::BinarizeMode::Auto,
            ImageBinarize::Threshold => ptouch_render::image_loader::BinarizeMode::Threshold,
            ImageBinarize::Dither => ptouch_render::image_loader::BinarizeMode::Dither,
        }
    }
}

/// Outer frame style around the label content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    #[default]
    None,
    Solid,
    Rounded,
    Dashed,
}

impl BorderStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Solid => "Solid Box",
            Self::Rounded => "Rounded Box",
            Self::Dashed => "Dashed Box",
        }
    }
}

/// Physical tape specification (either detected from printer or simulated offline).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapeSpec {
    /// Nominal TZe tape width in mm (4/6/9/12/18/24).
    pub width_mm: u8,
    /// Brother tape color code (e.g., 0x01 = White, 0x06 = Yellow).
    pub tape_color: u8,
    /// Brother text/ink color code (e.g., 0x08 = Black, 0x01 = White).
    pub text_color: u8,
}

impl Default for TapeSpec {
    fn default() -> Self {
        Self {
            width_mm: 12,
            tape_color: 0x01, // White
            text_color: 0x08, // Black
        }
    }
}

impl TapeSpec {
    pub fn preset_catalog() -> &'static [(&'static str, TapeSpec)] {
        &[
            (
                "White / Black",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x01,
                    text_color: 0x08,
                },
            ),
            (
                "Yellow / Black",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x06,
                    text_color: 0x08,
                },
            ),
            (
                "Clear / Black",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x03,
                    text_color: 0x08,
                },
            ),
            (
                "Black / White",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x08,
                    text_color: 0x01,
                },
            ),
            (
                "Red / White",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x04,
                    text_color: 0x01,
                },
            ),
            (
                "Blue / White",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x05,
                    text_color: 0x01,
                },
            ),
            (
                "Matte Silver / Black",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x22,
                    text_color: 0x08,
                },
            ),
            (
                "Fl. Orange / Black",
                TapeSpec {
                    width_mm: 12,
                    tape_color: 0x40,
                    text_color: 0x08,
                },
            ),
        ]
    }

    pub fn supported_widths_mm() -> &'static [u8] {
        &[4, 6, 9, 12, 18, 24]
    }
}

/// Print job flags sent to `ptouch-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintOptions {
    pub copies: u16,
    pub chain_print: bool,
    pub precut: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            copies: 1,
            chain_print: false,
            precut: true,
        }
    }
}

impl PrintOptions {
    /// Whether each printed label should automatically eject and cut after printing.
    pub fn auto_cut(&self) -> bool {
        !self.chain_print
    }

    /// Enable or disable automatic cutting after each printed label.
    ///
    /// Enabling auto-cut disables chain printing and enables the hardware
    /// auto-cut/precut bit (`ESC i M 0x40`). Disabling it enables chain printing
    /// and disables precut so chained labels print without intermediate cuts.
    pub fn set_auto_cut(&mut self, enabled: bool) {
        self.chain_print = !enabled;
        self.precut = enabled;
    }

    /// Effective `precut` (`ESC i M 0x40`) flag to send to `ptouch-core`.
    ///
    /// When auto-cut is active (`!chain_print`), `ESC i M 0x40` must be sent so
    /// printers with `HAS_PRECUT` (including PT-E720BT) engage the cutter.
    pub fn effective_precut(&self) -> bool {
        self.auto_cut() || self.precut
    }
}

/// Content variants for a block in the horizontal label strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlockKind {
    Text {
        content: String,
        font_family: String,
        /// `None` auto-fits the text height to the loaded tape.
        font_size_px: Option<f32>,
        align: BlockTextAlign,
        vertical_margin_px: u32,
        /// Center the visible glyphs rather than the text layout box.
        #[serde(default)]
        center_vertically: bool,
        /// White-on-black badge styling.
        invert: bool,
    },
    QrCode {
        data: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        caption: String,
        ec_level: QrEcLevel,
        quiet_zone: u8,
    },
    Barcode {
        data: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        caption: String,
        symbology: BarcodeSymbology,
        module_width_px: u8,
        show_text: bool,
    },
    Image {
        path: Option<PathBuf>,
        binarize: ImageBinarize,
        auto_invert: bool,
        scale_pct: u8,
    },
    Spacer {
        width_mm: f32,
        cut_mark: bool,
    },
}

impl BlockKind {
    pub fn default_text() -> Self {
        Self::Text {
            content: "PATCH-A01".to_string(),
            font_family: default_font_family(),
            font_size_px: None,
            align: BlockTextAlign::Center,
            vertical_margin_px: 2,
            center_vertically: false,
            invert: false,
        }
    }

    pub fn default_qr() -> Self {
        Self::QrCode {
            data: "https://example.local/node/01".to_string(),
            caption: String::new(),
            ec_level: QrEcLevel::M,
            quiet_zone: 2,
        }
    }

    pub fn default_barcode() -> Self {
        Self::Barcode {
            data: "PT-E720BT".to_string(),
            caption: String::new(),
            symbology: BarcodeSymbology::Code128,
            module_width_px: 2,
            show_text: true,
        }
    }

    pub fn default_image() -> Self {
        Self::Image {
            path: None,
            binarize: ImageBinarize::Auto,
            auto_invert: true,
            scale_pct: 90,
        }
    }

    pub fn default_spacer() -> Self {
        Self::Spacer {
            width_mm: 3.0,
            cut_mark: false,
        }
    }

    pub fn type_label(&self) -> &'static str {
        match self {
            Self::Text { .. } => "Text",
            Self::QrCode { .. } => "QR",
            Self::Barcode { .. } => "Barcode",
            Self::Image { .. } => "Image",
            Self::Spacer { cut_mark: true, .. } => "Cut Mark",
            Self::Spacer { .. } => "Spacer",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Text { content, .. } => {
                let first = content.lines().next().unwrap_or("").trim();
                if first.is_empty() {
                    "(empty text)".to_string()
                } else {
                    first.chars().take(28).collect()
                }
            }
            Self::QrCode { data, .. } => {
                if data.trim().is_empty() {
                    "(empty QR)".to_string()
                } else {
                    data.trim().chars().take(28).collect()
                }
            }
            Self::Barcode {
                data, symbology, ..
            } => {
                if data.trim().is_empty() {
                    format!("{} (empty)", symbology.label())
                } else {
                    format!("{}: {}", symbology.label(), data.trim())
                }
            }
            Self::Image { path, .. } => path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "No image selected".to_string()),
            Self::Spacer {
                width_mm,
                cut_mark: true,
            } => format!("Cut mark ({width_mm:.1} mm)"),
            Self::Spacer { width_mm, .. } => format!("{width_mm:.1} mm gap"),
        }
    }
}

/// One ordered block in a label strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelBlock {
    pub id: u64,
    pub enabled: bool,
    #[serde(flatten)]
    pub kind: BlockKind,
}

impl LabelBlock {
    pub fn new(id: u64, kind: BlockKind) -> Self {
        Self {
            id,
            enabled: true,
            kind,
        }
    }
}

/// Complete serializable label document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelDesign {
    pub name: String,
    pub tape: TapeSpec,
    pub left_margin_mm: f32,
    pub right_margin_mm: f32,
    pub block_gap_mm: f32,
    pub border: BorderStyle,
    pub print: PrintOptions,
    pub blocks: Vec<LabelBlock>,
    #[serde(default = "default_next_block_id")]
    pub next_block_id: u64,
}

fn default_next_block_id() -> u64 {
    100
}

pub fn default_font_family() -> String {
    "Helvetica".to_string()
}

impl Default for LabelDesign {
    fn default() -> Self {
        Self {
            name: "Untitled Label".to_string(),
            tape: TapeSpec::default(),
            left_margin_mm: 2.0,
            right_margin_mm: 2.0,
            block_gap_mm: 2.0,
            border: BorderStyle::None,
            print: PrintOptions::default(),
            blocks: vec![LabelBlock::new(
                1,
                BlockKind::Text {
                    content: "RACK-A / SW-01".to_string(),
                    font_family: default_font_family(),
                    font_size_px: None,
                    align: BlockTextAlign::Center,
                    vertical_margin_px: 2,
                    center_vertically: false,
                    invert: false,
                },
            )],
            next_block_id: 2,
        }
    }
}

impl LabelDesign {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_block_id.max(1);
        self.next_block_id = id + 1;
        id
    }

    pub fn add_block(&mut self, kind: BlockKind) -> u64 {
        let id = self.alloc_id();
        self.blocks.push(LabelBlock::new(id, kind));
        id
    }

    pub fn summary(&self) -> String {
        let parts: Vec<String> = self
            .blocks
            .iter()
            .filter(|b| b.enabled)
            .take(2)
            .map(|b| b.kind.summary())
            .collect();
        if parts.is_empty() {
            self.name.clone()
        } else {
            parts.join(" · ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_options_default_enables_auto_cut_and_hardware_precut() {
        let opts = PrintOptions::default();
        assert!(opts.auto_cut());
        assert!(!opts.chain_print);
        assert!(opts.precut);
        assert!(opts.effective_precut());
    }

    #[test]
    fn set_auto_cut_keeps_chain_print_and_precut_consistent() {
        let mut opts = PrintOptions::default();
        opts.set_auto_cut(false);
        assert!(!opts.auto_cut());
        assert!(opts.chain_print);
        assert!(!opts.precut);
        assert!(!opts.effective_precut());

        opts.precut = true;
        assert!(opts.chain_print);
        assert!(opts.effective_precut());

        opts.set_auto_cut(true);
        assert!(opts.auto_cut());
        assert!(!opts.chain_print);
        assert!(opts.precut);
        assert!(opts.effective_precut());
    }

    #[test]
    fn legacy_saved_auto_cut_design_still_enables_effective_precut() {
        let legacy = PrintOptions {
            copies: 2,
            chain_print: false,
            precut: false,
        };
        assert!(legacy.auto_cut());
        assert!(legacy.effective_precut());
    }
}
