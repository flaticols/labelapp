use crate::model::{
    BarcodeSymbology, BlockKind, BlockTextAlign, BorderStyle, LabelBlock, LabelDesign,
    PrintOptions, QrEcLevel, TapeSpec,
};
use chrono::{DateTime, Utc};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

const MAX_HISTORY_ENTRIES: usize = 50;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("Could not resolve local application data directory")]
    NoDataDir,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),
    #[error("TOML parse error: {0}")]
    TomlDe(#[from] toml::de::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub const DEFAULT_UI_FONT_SIZE: u8 = 13;
pub const MIN_UI_FONT_SIZE: u8 = 11;
pub const MAX_UI_FONT_SIZE: u8 = 18;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiTypography {
    pub font_family: Option<String>,
    pub font_size: u8,
}

impl Default for UiTypography {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: DEFAULT_UI_FONT_SIZE,
        }
    }
}

fn default_haptic_feedback() -> bool {
    true
}

fn default_auto_check_updates() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    pub offline_tape: TapeSpec,
    pub show_left_sidebar: bool,
    pub show_right_inspector: bool,
    #[serde(default)]
    pub ui_typography: UiTypography,
    #[serde(default = "default_haptic_feedback")]
    pub haptic_feedback: bool,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub skipped_update_version: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            offline_tape: TapeSpec::default(),
            show_left_sidebar: true,
            show_right_inspector: true,
            ui_typography: UiTypography::default(),
            haptic_feedback: true,
            auto_check_updates: true,
            skipped_update_version: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateSummary {
    pub slug: String,
    pub name: String,
    pub tape_width_mm: u8,
    pub block_count: usize,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub printed_at: DateTime<Utc>,
    pub summary: String,
    pub tape: TapeSpec,
    pub printer_name: String,
    pub label_count: usize,
    pub design: LabelDesign,
}

/// Manages local templates (`*.toml`), print history (`history.json`), and preferences (`config.json`).
#[derive(Debug, Clone)]
pub struct LocalStore {
    root: PathBuf,
}

impl LocalStore {
    pub fn open_default() -> Result<Self, StorageError> {
        let dirs =
            ProjectDirs::from("dev", "labelapp", "labelapp").ok_or(StorageError::NoDataDir)?;
        Self::open_at(dirs.data_local_dir().to_path_buf())
    }

    pub fn open_at(root: PathBuf) -> Result<Self, StorageError> {
        let store = Self { root };
        fs::create_dir_all(store.templates_dir())?;
        store.seed_starter_templates()?;
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.root.join("templates")
    }

    fn history_path(&self) -> PathBuf {
        self.root.join("history.json")
    }

    fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn load_config(&self) -> AppConfig {
        let path = self.config_path();
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), StorageError> {
        fs::create_dir_all(&self.root)?;
        let json = serde_json::to_string_pretty(config)?;
        fs::write(self.config_path(), json)?;
        Ok(())
    }

    pub fn list_templates(&self) -> Result<Vec<TemplateSummary>, StorageError> {
        let mut items = Vec::new();
        for entry in fs::read_dir(self.templates_dir())? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(design) = toml::from_str::<LabelDesign>(&raw) {
                    let slug = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("template")
                        .to_string();
                    items.push(TemplateSummary {
                        slug,
                        name: design.name.clone(),
                        tape_width_mm: design.tape.width_mm,
                        block_count: design.blocks.len(),
                        path,
                    });
                }
            }
        }
        items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(items)
    }

    pub fn load_template(&self, slug: &str) -> Result<LabelDesign, StorageError> {
        let path = self.templates_dir().join(format!("{slug}.toml"));
        Self::load_template_path(&path)
    }

    pub fn load_template_path(path: &Path) -> Result<LabelDesign, StorageError> {
        let raw = fs::read_to_string(path)?;
        let design = toml::from_str(&raw)?;
        Ok(design)
    }

    pub fn save_template(&self, design: &LabelDesign) -> Result<TemplateSummary, StorageError> {
        let toml_str = toml::to_string_pretty(design)?;
        // Look up the name before allocating a slug: a lower suffix may now be free.
        let (slug, path) = if let Some(existing) = self
            .list_templates()?
            .into_iter()
            .find(|template| template.name == design.name)
        {
            fs::write(&existing.path, toml_str)?;
            (existing.slug, existing.path)
        } else {
            let dir = self.templates_dir();
            let base_slug = slugify(&design.name);
            let mut slug = base_slug.clone();
            let mut suffix = 2;
            loop {
                let path = dir.join(format!("{slug}.toml"));
                match fs::File::create_new(&path) {
                    Ok(mut file) => {
                        file.write_all(toml_str.as_bytes())?;
                        break (slug, path);
                    }
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                        slug = format!("{base_slug}-{suffix}");
                        suffix += 1;
                    }
                    Err(err) => return Err(err.into()),
                }
            }
        };
        Ok(TemplateSummary {
            slug,
            name: design.name.clone(),
            tape_width_mm: design.tape.width_mm,
            block_count: design.blocks.len(),
            path,
        })
    }

    pub fn delete_template(&self, slug: &str) -> Result<(), StorageError> {
        let path = self.templates_dir().join(format!("{slug}.toml"));
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn load_history(&self) -> Vec<HistoryEntry> {
        let path = self.history_path();
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn record_history(
        &self,
        design: &LabelDesign,
        printer_name: &str,
        label_count: usize,
    ) -> Result<Vec<HistoryEntry>, StorageError> {
        let mut history = self.load_history();
        let now = Utc::now();
        let entry = HistoryEntry {
            id: format!("{}", now.timestamp_millis()),
            printed_at: now,
            summary: design.summary(),
            tape: design.tape,
            printer_name: printer_name.to_string(),
            label_count,
            design: design.clone(),
        };
        history.insert(0, entry);
        history.truncate(MAX_HISTORY_ENTRIES);
        let json = serde_json::to_string_pretty(&history)?;
        fs::write(self.history_path(), json)?;
        Ok(history)
    }

    fn seed_starter_templates(&self) -> Result<(), StorageError> {
        let marker = self.root.join(".seeded_v1");
        if marker.exists() {
            return Ok(());
        }
        let existing = fs::read_dir(self.templates_dir())?.next().is_some();
        if !existing {
            for tpl in starter_templates() {
                self.save_template(&tpl)?;
            }
        }
        fs::write(marker, b"1")?;
        Ok(())
    }
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "untitled-label".to_string()
    } else {
        trimmed
    }
}

pub fn starter_templates() -> Vec<LabelDesign> {
    vec![
        LabelDesign {
            name: "Cable Tag".to_string(),
            tape: TapeSpec {
                width_mm: 12,
                tape_color: 0x06,
                text_color: 0x08,
            },
            left_margin_mm: 2.0,
            right_margin_mm: 2.0,
            block_gap_mm: 2.5,
            border: BorderStyle::Rounded,
            print: PrintOptions::default(),
            blocks: vec![
                LabelBlock::new(
                    1,
                    BlockKind::Text {
                        content: "SW1:01".to_string(),
                        font_family: "Menlo".to_string(),
                        font_size_px: None,
                        align: BlockTextAlign::Center,
                        vertical_margin_px: 3,
                        center_vertically: false,
                        invert: true,
                    },
                ),
                LabelBlock::new(
                    2,
                    BlockKind::Text {
                        content: "UPLINK\n10G SFP+".to_string(),
                        font_family: "Helvetica".to_string(),
                        font_size_px: None,
                        align: BlockTextAlign::Left,
                        vertical_margin_px: 2,
                        center_vertically: false,
                        invert: false,
                    },
                ),
            ],
            next_block_id: 3,
        },
        LabelDesign {
            name: "Asset QR".to_string(),
            tape: TapeSpec {
                width_mm: 18,
                tape_color: 0x01,
                text_color: 0x08,
            },
            left_margin_mm: 2.0,
            right_margin_mm: 2.0,
            block_gap_mm: 3.0,
            border: BorderStyle::Solid,
            print: PrintOptions::default(),
            blocks: vec![
                LabelBlock::new(
                    1,
                    BlockKind::QrCode {
                        data: "https://inv.local/asset/0042".to_string(),
                        caption: String::new(),
                        ec_level: QrEcLevel::M,
                        quiet_zone: 1,
                    },
                ),
                LabelBlock::new(
                    2,
                    BlockKind::Text {
                        content: "ASSET #0042\nLAB BENCH".to_string(),
                        font_family: "Helvetica".to_string(),
                        font_size_px: None,
                        align: BlockTextAlign::Left,
                        vertical_margin_px: 4,
                        center_vertically: false,
                        invert: false,
                    },
                ),
            ],
            next_block_id: 3,
        },
        LabelDesign {
            name: "Storage Bin Barcode".to_string(),
            tape: TapeSpec {
                width_mm: 24,
                tape_color: 0x01,
                text_color: 0x08,
            },
            left_margin_mm: 2.5,
            right_margin_mm: 2.5,
            block_gap_mm: 3.0,
            border: BorderStyle::None,
            print: PrintOptions::default(),
            blocks: vec![
                LabelBlock::new(
                    1,
                    BlockKind::Text {
                        content: "M3 × 8mm\nHEX SOCKET".to_string(),
                        font_family: "Helvetica".to_string(),
                        font_size_px: None,
                        align: BlockTextAlign::Left,
                        vertical_margin_px: 4,
                        center_vertically: false,
                        invert: false,
                    },
                ),
                LabelBlock::new(
                    2,
                    BlockKind::Barcode {
                        data: "BIN-M3-08".to_string(),
                        caption: String::new(),
                        symbology: BarcodeSymbology::Code128,
                        module_width_px: 2,
                        show_text: true,
                    },
                ),
            ],
            next_block_id: 3,
        },
        LabelDesign {
            name: "Patch Panel Sequence".to_string(),
            tape: TapeSpec {
                width_mm: 9,
                tape_color: 0x01,
                text_color: 0x08,
            },
            left_margin_mm: 1.5,
            right_margin_mm: 1.5,
            block_gap_mm: 2.0,
            border: BorderStyle::None,
            print: PrintOptions::default(),
            blocks: vec![LabelBlock::new(
                1,
                BlockKind::Text {
                    content: "PP-A{n}".to_string(),
                    font_family: "Menlo".to_string(),
                    font_size_px: None,
                    align: BlockTextAlign::Center,
                    vertical_margin_px: 2,
                    center_vertically: false,
                    invert: false,
                },
            )],
            next_block_id: 2,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("labelapp_test_{name}_{nanos}"))
    }

    #[test]
    fn colliding_template_names_keep_their_slugs_on_resave() {
        let dir = temp_dir("template_collisions");
        let store = LocalStore::open_at(dir.clone()).unwrap();
        let first = LabelDesign {
            name: "Rack A".into(),
            ..LabelDesign::default()
        };
        let mut second = LabelDesign {
            name: "Rack-A".into(),
            ..LabelDesign::default()
        };

        let first_slug = store.save_template(&first).unwrap().slug;
        let second_slug = store.save_template(&second).unwrap().slug;
        assert_eq!(first_slug, "rack-a");
        assert_eq!(second_slug, "rack-a-2");
        assert_eq!(store.load_template(&first_slug).unwrap(), first);
        assert_eq!(store.load_template(&second_slug).unwrap(), second);

        second.left_margin_mm += 1.0;
        assert_eq!(store.save_template(&second).unwrap().slug, second_slug);
        assert_eq!(store.load_template(&second_slug).unwrap(), second);
        assert_eq!(store.load_template(&first_slug).unwrap(), first);

        store.delete_template(&first_slug).unwrap();
        second.left_margin_mm += 1.0;
        assert_eq!(store.save_template(&second).unwrap().slug, second_slug);
        assert_eq!(store.load_template(&second_slug).unwrap(), second);
        assert!(!store.templates_dir().join("rack-a.toml").exists());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_templates_skips_malformed_and_unreadable_files() {
        let dir = temp_dir("occupied_template_slugs");
        let store = LocalStore::open_at(dir.clone()).unwrap();
        let malformed = store.templates_dir().join("rack-a.toml");
        let unreadable = store.templates_dir().join("rack-a-2.toml");
        fs::write(&malformed, "not valid TOML").unwrap();
        fs::write(&unreadable, [0xff]).unwrap();
        let design = LabelDesign {
            name: "Rack A".into(),
            ..LabelDesign::default()
        };

        let saved = store.save_template(&design).unwrap();
        assert_eq!(saved.slug, "rack-a-3");
        assert_eq!(store.load_template(&saved.slug).unwrap(), design);
        assert_eq!(fs::read_to_string(malformed).unwrap(), "not valid TOML");
        assert_eq!(fs::read(unreadable).unwrap(), [0xff]);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ignores_legacy_theme_without_resetting_other_preferences() {
        let mut json = serde_json::to_value(AppConfig::default()).unwrap();
        json.as_object_mut().unwrap().remove("ui_typography");
        json["theme"] = serde_json::json!("zed_one_dark");
        json["show_left_sidebar"] = serde_json::json!(false);
        json["offline_tape"]["width_mm"] = serde_json::json!(24);

        let config: AppConfig = serde_json::from_value(json).unwrap();
        assert!(!config.show_left_sidebar);
        assert_eq!(config.offline_tape.width_mm, 24);
        assert_eq!(config.ui_typography, UiTypography::default());
        assert!(serde_json::to_value(config).unwrap().get("theme").is_none());
    }

    #[test]
    fn saves_ui_typography_with_other_preferences() {
        let dir = temp_dir("ui_typography");
        let store = LocalStore::open_at(dir.clone()).unwrap();
        let config = AppConfig {
            show_right_inspector: false,
            ui_typography: UiTypography {
                font_family: Some("Helvetica".into()),
                font_size: 16,
            },
            haptic_feedback: false,
            ..Default::default()
        };
        store.save_config(&config).unwrap();
        assert_eq!(store.load_config(), config);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn haptic_feedback_defaults_on_for_legacy_configs() {
        let legacy = r#"{
            "offline_tape": {"width_mm": 12, "tape_color": 1, "text_color": 8},
            "show_left_sidebar": true,
            "show_right_inspector": true
        }"#;
        let config: AppConfig = serde_json::from_str(legacy).unwrap();
        assert!(config.haptic_feedback);
        assert!(config.auto_check_updates);
        assert!(config.skipped_update_version.is_none());
    }

    #[test]
    fn loads_templates_without_captions() {
        let dir = temp_dir("template_without_captions");
        let store = LocalStore::open_at(dir.clone()).unwrap();
        let mut design = LabelDesign::default();
        design.add_block(BlockKind::default_qr());
        design.add_block(BlockKind::default_barcode());

        let saved = store.save_template(&design).unwrap();
        let raw = fs::read_to_string(&saved.path).unwrap();
        assert!(!raw.contains("caption"));
        assert_eq!(store.load_template(&saved.slug).unwrap(), design);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn text_centering_defaults_off_for_legacy_templates_and_round_trips() {
        let design = LabelDesign::default();
        let saved = toml::to_string(&design).unwrap();
        let legacy = saved.replace("center_vertically = false\n", "");
        assert_ne!(saved, legacy);
        let mut loaded: LabelDesign = toml::from_str(&legacy).unwrap();
        assert_eq!(loaded, design);

        let BlockKind::Text {
            center_vertically, ..
        } = &mut loaded.blocks[0].kind
        else {
            panic!("expected a text block");
        };
        *center_vertically = true;
        let round_trip: LabelDesign = toml::from_str(&toml::to_string(&loaded).unwrap()).unwrap();
        assert_eq!(round_trip, loaded);
    }

    #[test]
    fn round_trips_templates_and_caps_history() {
        let dir = temp_dir("storage");
        let store = LocalStore::open_at(dir.clone()).expect("open store");

        let starters = store.list_templates().expect("list templates");
        assert!(starters.len() >= 4);

        let mut custom = LabelDesign::default();
        custom.name = "My Bench Label".to_string();
        custom.add_block(BlockKind::QrCode {
            data: "https://inv.local/asset/0042".into(),
            caption: "Asset 0042".into(),
            ec_level: QrEcLevel::M,
            quiet_zone: 2,
        });
        custom.add_block(BlockKind::Barcode {
            data: "BENCH-01".into(),
            caption: "Bench 01".into(),
            symbology: BarcodeSymbology::Code128,
            module_width_px: 2,
            show_text: true,
        });
        let saved = store.save_template(&custom).expect("save template");
        assert_eq!(saved.slug, "my-bench-label");

        let loaded = store
            .load_template("my-bench-label")
            .expect("load template");
        assert_eq!(loaded, custom);

        for i in 0..55 {
            custom.name = format!("Job {i}");
            store
                .record_history(&custom, "PT-E720BT", 1)
                .expect("record history");
        }
        let history = store.load_history();
        assert_eq!(history.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(history[0].design, custom);

        let _ = fs::remove_dir_all(dir);
    }
}
