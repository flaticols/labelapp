use gpui_kit::component::theme::{Theme, ThemeRegistry};
use gpui_kit::{App, Hsla, Rems, SharedString, rems, rgb, rgba};
use labelapp_core::storage::DEFAULT_UI_FONT_SIZE;

pub fn ui_text_size(default_px: f32) -> Rems {
    rems(default_px / f32::from(DEFAULT_UI_FONT_SIZE))
}

const MONO_DARK_NAME: &str = "Mono Dark";
const LIGHT_NAME: &str = "Zed One Light";

// Mono Dark & Zed One Light palettes aligned with design/LabelApp.skala.
const APP_THEME_SET_JSON: &str = r##"{
  "name": "LabelApp",
  "author": "LabelApp",
  "themes": [
    {
      "name": "Mono Dark",
      "mode": "dark",
      "font.size": 13.0,
      "mono_font.family": "Menlo",
      "mono_font.size": 12.0,
      "radius": 4,
      "radius.lg": 6,
      "window.radius": 0,
      "shadow": false,
      "colors": {
        "background": "#0f0f0f",
        "foreground": "#e0e0e0",
        "border": "#333333",
        "input.border": "#333333",
        "ring": "#d6a0b5",
        "caret": "#d6a0b5",
        "selection.background": "#2e2e2e",
        "title_bar.background": "#151515",
        "title_bar.border": "#333333",
        "status_bar.background": "#151515",
        "sidebar.background": "#151515",
        "sidebar.foreground": "#e0e0e0",
        "sidebar.border": "#333333",
        "sidebar.accent.background": "#222222",
        "sidebar.accent.foreground": "#e0e0e0",
        "sidebar.primary.background": "#d6a0b5",
        "sidebar.primary.foreground": "#0f0f0f",
        "popover.background": "#1b1b1b",
        "popover.foreground": "#e0e0e0",
        "muted.background": "#1b1b1b",
        "muted.foreground": "#9a9a9a",
        "accent.background": "#222222",
        "accent.foreground": "#e0e0e0",
        "primary.background": "#d6a0b5",
        "primary.hover.background": "#e1b4c5",
        "primary.active.background": "#c58da3",
        "primary.foreground": "#0f0f0f",
        "secondary.background": "#222222",
        "secondary.hover.background": "#2a2a2a",
        "secondary.active.background": "#323232",
        "secondary.foreground": "#e0e0e0",
        "danger.background": "#ff8a80",
        "danger.foreground": "#0f0f0f",
        "success.background": "#7fcf8a",
        "success.foreground": "#0f0f0f",
        "warning.background": "#e8b44f",
        "warning.foreground": "#0f0f0f",
        "info.background": "#8ab4f8",
        "info.foreground": "#0f0f0f",
        "link": "#d6a0b5",
        "link.hover": "#ebba94",
        "list.background": "#151515",
        "list.even.background": "#1b1b1b",
        "list.head.background": "#1b1b1b",
        "list.hover.background": "#222222",
        "list.active.background": "#2e2e2e",
        "list.active.border": "#d6a0b5",
        "group_box.background": "#151515",
        "group_box.foreground": "#e0e0e0",
        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": "#e0e0e033",
        "scrollbar.thumb.hover.background": "#e0e0e055",
        "switch.background": "#2c2c2e",
        "tab.background": "#151515",
        "tab.active.background": "#0f0f0f",
        "drag_border": "#d6a0b5",
        "drop_target.background": "#d6a0b526"
      }
    },
    {
      "name": "Zed One Light",
      "mode": "light",
      "font.size": 13.0,
      "mono_font.family": "Menlo",
      "mono_font.size": 12.0,
      "radius": 4,
      "radius.lg": 6,
      "window.radius": 0,
      "shadow": false,
      "colors": {
        "background": "#fafafa",
        "foreground": "#383a42",
        "border": "#dcdcdc",
        "input.border": "#dcdcdc",
        "ring": "#5c78e2",
        "caret": "#5c78e2",
        "selection.background": "#5c78e233",
        "title_bar.background": "#f0f0f1",
        "title_bar.border": "#dcdcdc",
        "status_bar.background": "#f0f0f1",
        "sidebar.background": "#ebebec",
        "sidebar.foreground": "#383a42",
        "sidebar.border": "#dcdcdc",
        "sidebar.accent.background": "#e5e6e8",
        "sidebar.accent.foreground": "#383a42",
        "sidebar.primary.background": "#5c78e2",
        "sidebar.primary.foreground": "#ffffff",
        "popover.background": "#f7f7f8",
        "popover.foreground": "#383a42",
        "muted.background": "#f0f0f1",
        "muted.foreground": "#7d808c",
        "accent.background": "#e5e6e8",
        "accent.foreground": "#383a42",
        "primary.background": "#5c78e2",
        "primary.hover.background": "#4a67d6",
        "primary.active.background": "#3c58c4",
        "primary.foreground": "#ffffff",
        "secondary.background": "#e5e6e8",
        "secondary.hover.background": "#dcdde0",
        "secondary.active.background": "#d1d3d8",
        "secondary.foreground": "#383a42",
        "danger.background": "#d3604f",
        "danger.foreground": "#ffffff",
        "success.background": "#569c5b",
        "success.foreground": "#ffffff",
        "warning.background": "#c18401",
        "warning.foreground": "#ffffff",
        "info.background": "#5c78e2",
        "info.foreground": "#ffffff",
        "list.background": "#ebebec",
        "list.even.background": "#efefef",
        "list.head.background": "#f0f0f1",
        "list.hover.background": "#e2e3e6",
        "list.active.background": "#5c78e222",
        "list.active.border": "#5c78e2",
        "group_box.background": "#f0f0f1",
        "group_box.foreground": "#383a42",
        "switch.background": "#d0d2d7",
        "tab.background": "#ebebec",
        "tab.active.background": "#fafafa",
        "drag_border": "#5c78e2",
        "drop_target.background": "#5c78e230"
      }
    }
  ]
}"##;

/// Exact surface & control tokens derived from `design/LabelApp.skala` for both themes.
#[derive(Clone, Debug)]
pub struct AppTokens {
    pub is_dark: bool,
    pub stage_bg: Hsla,
    pub panel_bg: Hsla,
    pub header_bg: Hsla,
    pub well_bg: Hsla,
    pub control_bg: Hsla,
    pub pill_bg: Hsla,
    pub popover_bg: Hsla,
    pub border: Hsla,
    pub hairline: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub accent_fg: Hsla,
    pub rail_color: Hsla,
    pub track_bg: Hsla,
    pub thumb_color: Hsla,
    pub grid_color: Hsla,
    pub active_row_bg: Hsla,
    pub hover_row_bg: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub info: Hsla,
    pub danger: Hsla,
    pub mono_font: SharedString,
}

impl AppTokens {
    pub fn from_theme(theme: &Theme) -> Self {
        let is_dark = theme.is_dark();
        if is_dark {
            Self {
                is_dark: true,
                stage_bg: rgb(0x0f0f0f).into(),
                panel_bg: rgb(0x151515).into(),
                header_bg: rgb(0x1b1b1b).into(),
                well_bg: rgb(0x0f0f0f).into(),
                control_bg: rgb(0x222222).into(),
                pill_bg: rgb(0x1e1e1e).into(),
                popover_bg: rgb(0x1b1b1b).into(),
                border: rgb(0x333333).into(),
                hairline: rgb(0x262626).into(),
                text: rgb(0xe0e0e0).into(),
                muted: rgb(0x9a9a9a).into(),
                accent: rgb(0xd6a0b5).into(),
                accent_fg: rgb(0x0f0f0f).into(),
                rail_color: rgba(0xd6a0b554).into(),
                track_bg: rgb(0x2c2c2e).into(),
                thumb_color: rgb(0xf2f2f2).into(),
                grid_color: rgb(0x262628).into(),
                active_row_bg: rgb(0x2e2e2e).into(),
                hover_row_bg: rgb(0x222222).into(),
                success: rgb(0x7fcf8a).into(),
                warning: rgb(0xe8b44f).into(),
                info: rgb(0x8ab4f8).into(),
                danger: rgb(0xff8a80).into(),
                mono_font: theme.mono_font_family.clone(),
            }
        } else {
            Self {
                is_dark: false,
                stage_bg: rgb(0xfafafa).into(),
                panel_bg: rgb(0xebebec).into(),
                header_bg: rgb(0xf0f0f1).into(),
                well_bg: rgb(0xffffff).into(),
                control_bg: rgb(0xe5e6e8).into(),
                pill_bg: rgb(0xe5e6e8).into(),
                popover_bg: rgb(0xf7f7f8).into(),
                border: rgb(0xdcdcdc).into(),
                hairline: rgb(0xdcdcdc).into(),
                text: rgb(0x383a42).into(),
                muted: rgb(0x7d808c).into(),
                accent: rgb(0x5c78e2).into(),
                accent_fg: rgb(0xffffff).into(),
                rail_color: rgba(0x5c78e254).into(),
                track_bg: rgb(0xd0d2d7).into(),
                thumb_color: rgb(0xffffff).into(),
                grid_color: rgb(0xe5e6e8).into(),
                active_row_bg: rgba(0x5c78e222).into(),
                hover_row_bg: rgb(0xe2e3e6).into(),
                success: rgb(0x569c5b).into(),
                warning: rgb(0xc18401).into(),
                info: rgb(0x5c78e2).into(),
                danger: rgb(0xd3604f).into(),
                mono_font: theme.mono_font_family.clone(),
            }
        }
    }
}

/// Install the palettes GPUI uses when it synchronizes with system appearance.
pub fn install_app_themes(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(err) = registry.load_themes_from_str(APP_THEME_SET_JSON) {
        log::warn!("Failed to register LabelApp themes: {err}");
        return;
    }
    let dark = registry.themes().get(MONO_DARK_NAME).cloned();
    let light = registry.themes().get(LIGHT_NAME).cloned();
    Theme::update(cx, |theme| {
        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
        if let Some(light) = light {
            theme.light_theme = light;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{APP_THEME_SET_JSON, AppTokens, LIGHT_NAME, MONO_DARK_NAME, Theme, ThemeRegistry};
    use gpui_kit::{Hsla, rgb};

    #[test]
    fn bundled_themes_keep_their_appearance_and_palette() {
        let mut registry = ThemeRegistry::default();
        registry.load_themes_from_str(APP_THEME_SET_JSON).unwrap();
        let mut theme = Theme::default();

        theme.apply_config(&registry.themes()[MONO_DARK_NAME]);
        assert!(theme.is_dark());
        assert_eq!(theme.theme_name().as_str(), MONO_DARK_NAME);
        assert_eq!(theme.background, Hsla::from(rgb(0x0f0f0f)));
        assert_eq!(theme.foreground, Hsla::from(rgb(0xe0e0e0)));
        assert_eq!(theme.primary, Hsla::from(rgb(0xd6a0b5)));
        let dark_tokens = AppTokens::from_theme(&theme);
        assert_eq!(dark_tokens.panel_bg, Hsla::from(rgb(0x151515)));
        assert_eq!(dark_tokens.header_bg, Hsla::from(rgb(0x1b1b1b)));

        theme.apply_config(&registry.themes()[LIGHT_NAME]);
        assert!(!theme.is_dark());
        assert_eq!(theme.theme_name().as_str(), LIGHT_NAME);
        assert_eq!(theme.background, Hsla::from(rgb(0xfafafa)));
        let light_tokens = AppTokens::from_theme(&theme);
        assert_eq!(light_tokens.panel_bg, Hsla::from(rgb(0xebebec)));
        assert_eq!(light_tokens.well_bg, Hsla::from(rgb(0xffffff)));
    }
}
