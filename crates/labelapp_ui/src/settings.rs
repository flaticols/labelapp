use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _, theme::Theme};
use gpui_kit::*;
use labelapp_components_ui::{HapticPattern, perform_haptic, set_haptics_enabled};
use labelapp_core::storage::{
    AppConfig, DEFAULT_UI_FONT_SIZE, LocalStore, MAX_UI_FONT_SIZE, MIN_UI_FONT_SIZE, UiTypography,
};

pub(crate) fn apply_typography(typography: &UiTypography, cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_family = typography
            .font_family
            .as_deref()
            .unwrap_or(".SystemUIFont")
            .to_owned()
            .into();
        theme.font_size = px(f32::from(typography.font_size));
    });
}

#[derive(Default)]
struct SettingsWindow {
    handle: Option<AnyWindowHandle>,
    store: Option<LocalStore>,
}

impl Global for SettingsWindow {}

pub(crate) fn set_preferences_store(store: LocalStore, cx: &mut App) {
    cx.default_global::<SettingsWindow>().store = Some(store);
}

struct SettingsView {
    pages: Vec<SettingPage>,
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            Settings::new("labelapp-settings")
                .sidebar_width(px(184.))
                .sidebar_size_range(px(150.)..px(245.))
                .pages(self.pages.clone()),
        )
    }
}

fn activate_settings_window(cx: &mut App) -> bool {
    let Some(handle) = cx.default_global::<SettingsWindow>().handle else {
        return false;
    };
    if handle
        .update(cx, |_, window, _| window.activate_window())
        .is_ok()
    {
        cx.activate(true);
        return true;
    }
    cx.default_global::<SettingsWindow>().handle = None;
    false
}

pub(crate) fn open_settings(cx: &mut App) {
    // Dispatch may still have the source window leased out. Open or focus the
    // OS window only after dispatch completes, including from the palette.
    cx.defer(move |cx| {
        if activate_settings_window(cx) {
            return;
        }
        let store = match cx.default_global::<SettingsWindow>().store.clone() {
            Some(store) => store,
            None => match LocalStore::open_default() {
                Ok(store) => store,
                Err(err) => {
                    log::error!("Could not open Settings preferences: {err}");
                    return;
                }
            },
        };
        set_preferences_store(store.clone(), cx);
        show_settings(store, cx);
    });
}

fn show_settings(store: LocalStore, cx: &mut App) {
    let pages = vec![appearance_page(&store, cx), agent_cli_page()];
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(860.), px(540.)),
            cx,
        ))),
        window_min_size: Some(size(px(640.), px(400.))),
        ..Default::default()
    };
    match gpui_kit::open_window(options, cx, |window, cx| {
        sync_appearance(&store, window, cx);
        window
            .observe_window_appearance(move |window, cx| {
                sync_appearance(&store, window, cx);
            })
            .detach();
        cx.new(|_| SettingsView { pages })
    }) {
        Ok((handle, _)) => {
            cx.default_global::<SettingsWindow>().handle = Some(handle);
            cx.activate(true);
        }
        Err(err) => log::error!("Could not open Settings window: {err}"),
    }
}

fn sync_appearance(store: &LocalStore, window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
    apply_typography(&read_config(store, cx).ui_typography, cx);
}

fn read_config(store: &LocalStore, cx: &App) -> AppConfig {
    crate::menu::main_view(cx)
        .map(|view| view.read(cx).config.clone())
        .unwrap_or_else(|| store.load_config())
}

// Resolve the live editor on every change rather than retaining the editor
// that opened Settings. With no editor, update the persisted preferences.
fn change_config(store: &LocalStore, cx: &mut App, change: impl FnOnce(&mut AppConfig)) {
    let mut config = read_config(store, cx);
    change(&mut config);
    if let Err(err) = store.save_config(&config) {
        log::warn!("Could not save settings: {err}");
    }
    apply_typography(&config.ui_typography, cx);
    set_haptics_enabled(config.haptic_feedback);
    if let Some(view) = crate::menu::main_view(cx) {
        view.update(cx, |view, cx| {
            view.config = config;
            view.sync_menus(cx);
            cx.notify();
        });
    }
    cx.refresh_windows();
}

fn appearance_page(store: &LocalStore, cx: &App) -> SettingPage {
    let mut fonts = cx.text_system().all_font_names();
    fonts.retain(|name| !name.starts_with('.') && !name.is_empty());
    fonts.sort_unstable();
    fonts.dedup();
    let font_options = std::iter::once(("".into(), "System Default".into()))
        .chain(
            fonts
                .into_iter()
                .map(|font| (font.clone().into(), font.into())),
        )
        .collect();
    let size_options = (MIN_UI_FONT_SIZE..=MAX_UI_FONT_SIZE)
        .map(|size| (size.to_string().into(), format!("{size} px").into()))
        .collect();

    let font_store = store.clone();
    let set_font_store = store.clone();
    let size_store = store.clone();
    let set_size_store = store.clone();
    let font = SettingField::scrollable_dropdown(
        font_options,
        move |cx| {
            read_config(&font_store, cx)
                .ui_typography
                .font_family
                .unwrap_or_default()
                .into()
        },
        move |value, cx| {
            change_config(&set_font_store, cx, |config| {
                config.ui_typography.font_family = (!value.is_empty()).then(|| value.to_string());
            });
        },
    )
    .default_value(SharedString::default());
    let haptics_read = store.clone();
    let haptics_write = store.clone();
    let haptics_field = SettingField::switch(
        move |cx| read_config(&haptics_read, cx).haptic_feedback,
        move |enabled, cx| {
            change_config(&haptics_write, cx, |config| {
                config.haptic_feedback = enabled;
            });
            if enabled {
                perform_haptic(HapticPattern::Alignment);
            }
        },
    )
    .default_value(true);

    let size = SettingField::dropdown(
        size_options,
        move |cx| {
            read_config(&size_store, cx)
                .ui_typography
                .font_size
                .to_string()
                .into()
        },
        move |value, cx| {
            if let Ok(size) = value.parse() {
                change_config(&set_size_store, cx, |config| {
                    config.ui_typography.font_size = size;
                });
            }
        },
    )
    .default_value(DEFAULT_UI_FONT_SIZE.to_string());

    let auto_update_read = store.clone();
    let auto_update_write = store.clone();
    let auto_update_field = SettingField::switch(
        move |cx| read_config(&auto_update_read, cx).auto_check_updates,
        move |enabled, cx| {
            change_config(&auto_update_write, cx, |config| {
                config.auto_check_updates = enabled;
            });
        },
    )
    .default_value(true);
    let check_now_field = SettingField::render(move |options, _, _| {
        Button::new("check-updates-now")
            .outline()
            .icon(IconName::RefreshCw)
            .label("Check Now")
            .with_size(options.size())
            .disabled(options.is_disabled())
            .on_click(move |_, _, cx| {
                cx.defer(|cx| {
                    if let Some(view) = crate::menu::main_view(cx) {
                        view.update(cx, |view, cx| {
                            view.updater.check_for_updates(true);
                            cx.notify();
                        });
                    }
                });
            })
    });

    SettingPage::new("Appearance")
        .description("Change the app interface without changing label artwork or printed text.")
        .group(
            SettingGroup::new().items([
                SettingItem::new("UI Font Family", font)
                    .description("Choose an installed font or use the system default."),
                SettingItem::new("UI Font Size", size)
                    .description("Adjust the base size for interface text."),
            ]),
        )
        .group(
            SettingGroup::new()
                .title("Magic Trackpad")
                .items([SettingItem::new("Haptic Feedback", haptics_field).description(
                    "Play subtle Force Touch trackpad detents on zoom snaps, slider ticks, gestures, and prints.",
                )]),
        )
        .group(
            SettingGroup::new()
                .title("Software Updates")
                .items([
                    SettingItem::new("Check for Updates Automatically", auto_update_field)
                        .description("Check GitHub Releases on launch for newer signed LabelApp builds."),
                    SettingItem::new(
                        format!("LabelApp v{}", labelapp_updater::current_app_version()),
                        check_now_field,
                    )
                    .description("Check GitHub Releases right now."),
                ]),
        )
}

fn agent_cli_page() -> SettingPage {
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok());
    let executable = executable.as_deref().unwrap_or("labelapp");
    let items = agent_commands(executable)
        .into_iter()
        .map(|(name, description, command)| {
            let copy = SettingField::render(move |options, _, _| {
                let command = command.clone();
                Button::new("copy-command")
                    .outline()
                    .icon(IconName::Copy)
                    .label("Copy")
                    .accessibility_label(format!("Copy {name} command"))
                    .with_size(options.size())
                    .disabled(options.is_disabled())
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(command.clone()));
                        window.push_notification(
                            Notification::new()
                                .title(format!("{name} command copied"))
                                .with_type(NotificationType::Success),
                            cx,
                        );
                    })
            });
            SettingItem::new(name, copy).description(description)
        });
    SettingPage::new("Agent CLI")
        .description("Install the agent's CLI, then copy and paste a starter command into your terminal. The starter prompt does not print.")
        .resettable(false)
        .group(SettingGroup::new().items(items))
}

fn agent_commands(executable: &str) -> [(&'static str, &'static str, String); 5] {
    let help = format!("{} --help", shell_quote(executable));
    let prompt = shell_quote(&format!(
        "Explain how to preview or print labels. Do not print or modify files. To learn the CLI, run this shell command: {help}"
    ));
    [
        (
            "Claude Code",
            "Open Claude Code with a LabelApp prompt.",
            format!("claude {prompt}"),
        ),
        (
            "Codex",
            "Open Codex with a LabelApp prompt.",
            format!("codex {prompt}"),
        ),
        (
            "pi",
            "Open pi with a LabelApp prompt.",
            format!("pi {prompt}"),
        ),
        (
            "Antigravity",
            "Open an interactive Antigravity CLI session.",
            format!("agy -i {prompt}"),
        ),
        (
            "Zed",
            "Open the current folder in Zed, then paste the prompt into the Agent Panel.",
            format!("printf '%s' {prompt} | pbcopy && zed ."),
        ),
    ]
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::agent_commands;
    use std::process::Command;

    #[test]
    fn commands_quote_prompt_and_executable_paths() {
        let executable = "/Applications/My LabelApp's.app/Contents/MacOS/labelapp";
        let commands = agent_commands(executable);
        for ((_, _, command), prefix) in
            commands
                .iter()
                .zip(["claude ", "codex ", "pi ", "agy -i ", "printf '%s' "])
        {
            let arg = command.strip_prefix(prefix).unwrap();
            let arg = arg.strip_suffix(" | pbcopy && zed .").unwrap_or(arg);
            let prompt = Command::new("sh")
                .args(["-c", &format!("printf '%s' {arg}")])
                .output()
                .unwrap();
            assert!(prompt.status.success());
            let prompt = String::from_utf8(prompt.stdout).unwrap();
            let (_, command) = prompt.split_once("run this shell command: ").unwrap();
            let args = Command::new("sh")
                .args(["-c", &format!("printf '<%s>' {command}")])
                .output()
                .unwrap();
            assert!(args.status.success());
            assert_eq!(
                String::from_utf8(args.stdout).unwrap(),
                format!("<{executable}><--help>")
            );
        }
    }
}
