use gpui_kit::App;
use gpui_kit::component::theme::{Theme, ThemeRegistry};

const MONO_DARK_NAME: &str = "Mono Dark";
const LIGHT_NAME: &str = "Zed One Light";

// Mono Dark colors adapted from ~/.nix/modules/zed/config/themes/mono.json.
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
        "muted.background": "#151515",
        "muted.foreground": "#a0a0a0",
        "accent.background": "#222222",
        "accent.foreground": "#e0e0e0",
        "primary.background": "#d6a0b5",
        "primary.hover.background": "#e1b4c5",
        "primary.active.background": "#c58da3",
        "primary.foreground": "#0f0f0f",
        "secondary.background": "#151515",
        "secondary.hover.background": "#222222",
        "secondary.active.background": "#2e2e2e",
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
        "list.head.background": "#151515",
        "list.hover.background": "#222222",
        "list.active.background": "#2e2e2e",
        "list.active.border": "#d6a0b5",
        "group_box.background": "#151515",
        "group_box.foreground": "#e0e0e0",
        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": "#e0e0e033",
        "scrollbar.thumb.hover.background": "#e0e0e055",
        "switch.background": "#333333",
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
        "input.border": "#d0d2d7",
        "ring": "#5c78e2",
        "caret": "#5c78e2",
        "selection.background": "#5c78e233",
        "title_bar.background": "#f0f0f1",
        "title_bar.border": "#dcdcdc",
        "sidebar.background": "#ebebec",
        "sidebar.foreground": "#383a42",
        "sidebar.border": "#dcdcdc",
        "sidebar.accent.background": "#e1e2e4",
        "sidebar.accent.foreground": "#383a42",
        "sidebar.primary.background": "#5c78e2",
        "sidebar.primary.foreground": "#ffffff",
        "popover.background": "#f7f7f8",
        "popover.foreground": "#383a42",
        "muted.background": "#ebebec",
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
        "list.head.background": "#ebebec",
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
    use super::{APP_THEME_SET_JSON, LIGHT_NAME, MONO_DARK_NAME, Theme, ThemeRegistry};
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

        theme.apply_config(&registry.themes()[LIGHT_NAME]);
        assert!(!theme.is_dark());
        assert_eq!(theme.theme_name().as_str(), LIGHT_NAME);
        assert_eq!(theme.background, Hsla::from(rgb(0xfafafa)));
    }
}
