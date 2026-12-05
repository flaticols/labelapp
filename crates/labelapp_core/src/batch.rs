use crate::model::{BlockKind, LabelDesign};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum number of labels expanded in one batch to prevent runaway print jobs.
pub const MAX_BATCH_LABELS: usize = 200;

pub const SEQUENCE_PLACEHOLDER: &str = "{n}";
pub const LIST_PLACEHOLDER: &str = "{item}";

#[derive(Debug, Error)]
pub enum BatchError {
    #[error("Step must be greater than zero")]
    ZeroStep,
    #[error("Sequence range produced 0 labels (start={start}, end={end})")]
    EmptySequence { start: i32, end: i32 },
    #[error("Batch exceeds {MAX_BATCH_LABELS} labels ({count} requested)")]
    TooManyLabels { count: usize },
    #[error("Batch list has no non-empty lines")]
    EmptyList,
}

/// Batch/sequence generation mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum BatchMode {
    #[default]
    Single,
    Sequence {
        start: i32,
        end: i32,
        step: u32,
        zero_pad: u8,
    },
    List {
        items: String,
    },
}

/// Batch specification attached to an editor session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchSpec {
    pub mode: BatchMode,
}

impl Default for BatchSpec {
    fn default() -> Self {
        Self {
            mode: BatchMode::Single,
        }
    }
}

impl BatchSpec {
    pub fn sequence_default() -> Self {
        Self {
            mode: BatchMode::Sequence {
                start: 1,
                end: 5,
                step: 1,
                zero_pad: 2,
            },
        }
    }

    pub fn list_default() -> Self {
        Self {
            mode: BatchMode::List {
                items: "ETH-01\nETH-02\nETH-03".to_string(),
            },
        }
    }

    /// Expand a template `LabelDesign` into concrete label designs.
    pub fn expand(&self, template: &LabelDesign) -> Result<Vec<LabelDesign>, BatchError> {
        match &self.mode {
            BatchMode::Single => Ok(vec![template.clone()]),
            BatchMode::Sequence {
                start,
                end,
                step,
                zero_pad,
            } => {
                if *step == 0 {
                    return Err(BatchError::ZeroStep);
                }
                let step_i = *step as i64;
                let start_i = *start as i64;
                let end_i = *end as i64;

                let mut values = Vec::new();
                if start_i <= end_i {
                    let mut cur = start_i;
                    while cur <= end_i {
                        values.push(cur);
                        if values.len() > MAX_BATCH_LABELS {
                            return Err(BatchError::TooManyLabels {
                                count: values.len(),
                            });
                        }
                        cur += step_i;
                    }
                } else {
                    let mut cur = start_i;
                    while cur >= end_i {
                        values.push(cur);
                        if values.len() > MAX_BATCH_LABELS {
                            return Err(BatchError::TooManyLabels {
                                count: values.len(),
                            });
                        }
                        cur -= step_i;
                    }
                }

                if values.is_empty() {
                    return Err(BatchError::EmptySequence {
                        start: *start,
                        end: *end,
                    });
                }

                let pad = (*zero_pad).min(12) as usize;
                let designs = values
                    .into_iter()
                    .map(|val| {
                        let formatted = format_padded(val, pad);
                        substitute_placeholder(template, SEQUENCE_PLACEHOLDER, &formatted, false)
                    })
                    .collect();
                Ok(designs)
            }
            BatchMode::List { items } => {
                let entries: Vec<&str> = items
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect();
                if entries.is_empty() {
                    return Err(BatchError::EmptyList);
                }
                if entries.len() > MAX_BATCH_LABELS {
                    return Err(BatchError::TooManyLabels {
                        count: entries.len(),
                    });
                }
                let designs = entries
                    .into_iter()
                    .map(|item| substitute_placeholder(template, LIST_PLACEHOLDER, item, true))
                    .collect();
                Ok(designs)
            }
        }
    }
}

fn format_padded(value: i64, pad: usize) -> String {
    if pad == 0 {
        value.to_string()
    } else if value < 0 {
        format!("-{:0width$}", value.unsigned_abs(), width = pad)
    } else {
        format!("{:0width$}", value, width = pad)
    }
}

fn substitute_placeholder(
    template: &LabelDesign,
    token: &str,
    replacement: &str,
    fallback_first_block: bool,
) -> LabelDesign {
    let mut out = template.clone();
    let mut replaced_any = false;

    for block in &mut out.blocks {
        if !block.enabled {
            continue;
        }
        match &mut block.kind {
            BlockKind::Text { content, .. } => {
                replaced_any |= replace_token(content, token, replacement);
            }
            BlockKind::QrCode { data, caption, .. } => {
                replaced_any |= replace_token(data, token, replacement);
                replaced_any |= replace_token(caption, token, replacement);
            }
            BlockKind::Barcode {
                data,
                caption,
                show_text,
                ..
            } => {
                replaced_any |= replace_token(data, token, replacement);
                if *show_text {
                    replaced_any |= replace_token(caption, token, replacement);
                }
            }
            BlockKind::Image { .. } | BlockKind::Spacer { .. } => {}
        }
    }

    if !replaced_any && fallback_first_block {
        for block in &mut out.blocks {
            if !block.enabled {
                continue;
            }
            match &mut block.kind {
                BlockKind::Text { content, .. } => {
                    *content = replacement.to_string();
                    break;
                }
                BlockKind::QrCode { data, .. } | BlockKind::Barcode { data, .. } => {
                    *data = replacement.to_string();
                    break;
                }
                _ => {}
            }
        }
    }

    out
}

fn replace_token(value: &mut String, token: &str, replacement: &str) -> bool {
    if value.contains(token) {
        *value = value.replace(token, replacement);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BarcodeSymbology, QrEcLevel};

    #[test]
    fn sequence_substitutes_padded_placeholder() {
        let mut design = LabelDesign::default();
        if let BlockKind::Text { content, .. } = &mut design.blocks[0].kind {
            *content = "Cable {n}".to_string();
        }
        design.add_block(BlockKind::QrCode {
            data: "https://rack/{n}".into(),
            caption: "Rack {n}".into(),
            ec_level: QrEcLevel::M,
            quiet_zone: 2,
        });
        design.add_block(BlockKind::Barcode {
            data: "BIN-{n}".into(),
            caption: "Hidden {n}".into(),
            symbology: BarcodeSymbology::Code128,
            module_width_px: 2,
            show_text: false,
        });

        let spec = BatchSpec {
            mode: BatchMode::Sequence {
                start: 1,
                end: 3,
                step: 1,
                zero_pad: 2,
            },
        };
        let labels = spec.expand(&design).expect("expand sequence");
        assert_eq!(labels.len(), 3);
        assert_eq!(labels[0].blocks[0].kind.summary(), "Cable 01");
        assert_eq!(labels[2].blocks[0].kind.summary(), "Cable 03");
        assert!(matches!(
            &labels[1].blocks[1].kind,
            BlockKind::QrCode { data, caption, .. }
                if data == "https://rack/02" && caption == "Rack 02"
        ));
        assert!(matches!(
            &labels[1].blocks[2].kind,
            BlockKind::Barcode { data, caption, .. }
                if data == "BIN-02" && caption == "Hidden {n}"
        ));
    }

    #[test]
    fn list_substitutes_visible_caption_without_overwriting_payload() {
        let spec = BatchSpec {
            mode: BatchMode::List {
                items: "PORT-A".into(),
            },
        };
        for kind in [
            BlockKind::QrCode {
                data: "STATIC".into(),
                caption: "Port {item}".into(),
                ec_level: QrEcLevel::M,
                quiet_zone: 2,
            },
            BlockKind::Barcode {
                data: "STATIC".into(),
                caption: "Port {item}".into(),
                symbology: BarcodeSymbology::Code128,
                module_width_px: 2,
                show_text: true,
            },
        ] {
            let mut design = LabelDesign::default();
            design.blocks[0].kind = kind;
            let labels = spec.expand(&design).expect("expand list");
            assert!(matches!(
                &labels[0].blocks[0].kind,
                BlockKind::QrCode { data, caption, .. } | BlockKind::Barcode { data, caption, .. }
                    if data == "STATIC" && caption == "Port PORT-A"
            ));
        }
    }

    #[test]
    fn list_ignores_hidden_barcode_caption_and_uses_payload_fallback() {
        let mut design = LabelDesign::default();
        design.blocks[0].kind = BlockKind::Barcode {
            data: "STATIC".into(),
            caption: "Port {item}".into(),
            symbology: BarcodeSymbology::Code128,
            module_width_px: 2,
            show_text: false,
        };
        let spec = BatchSpec {
            mode: BatchMode::List {
                items: "PORT-A".into(),
            },
        };
        let labels = spec.expand(&design).expect("expand list");
        assert!(matches!(
            &labels[0].blocks[0].kind,
            BlockKind::Barcode { data, caption, .. } if data == "PORT-A" && caption == "Port {item}"
        ));
    }

    #[test]
    fn list_falls_back_to_first_enabled_block_without_placeholder() {
        let design = LabelDesign::default();
        let spec = BatchSpec {
            mode: BatchMode::List {
                items: "PORT-A\n\nPORT-B\n".to_string(),
            },
        };
        let labels = spec.expand(&design).expect("expand list");
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].blocks[0].kind.summary(), "PORT-A");
        assert_eq!(labels[1].blocks[0].kind.summary(), "PORT-B");
    }

    #[test]
    fn list_ignores_disabled_placeholder_and_uses_visible_fallback() {
        let mut design = LabelDesign::default();
        design.blocks[0].enabled = false;
        if let BlockKind::Text { content, .. } = &mut design.blocks[0].kind {
            *content = "Hidden {item}".to_string();
        }
        design.add_block(BlockKind::QrCode {
            data: "unchanged".into(),
            caption: String::new(),
            ec_level: QrEcLevel::M,
            quiet_zone: 2,
        });
        let spec = BatchSpec {
            mode: BatchMode::List {
                items: "PORT-A\nPORT-B".to_string(),
            },
        };

        let labels = spec.expand(&design).expect("expand list");
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].blocks[1].kind.summary(), "PORT-A");
        assert_eq!(labels[1].blocks[1].kind.summary(), "PORT-B");
        for label in &labels {
            assert_eq!(label.blocks[0].kind.summary(), "Hidden {item}");
        }
    }

    #[test]
    fn rejects_zero_step_and_oversized_batch() {
        let design = LabelDesign::default();
        let zero = BatchSpec {
            mode: BatchMode::Sequence {
                start: 1,
                end: 5,
                step: 0,
                zero_pad: 0,
            },
        };
        assert!(matches!(zero.expand(&design), Err(BatchError::ZeroStep)));

        let too_big = BatchSpec {
            mode: BatchMode::Sequence {
                start: 1,
                end: 500,
                step: 1,
                zero_pad: 0,
            },
        };
        assert!(matches!(
            too_big.expand(&design),
            Err(BatchError::TooManyLabels { .. })
        ));
    }
}
