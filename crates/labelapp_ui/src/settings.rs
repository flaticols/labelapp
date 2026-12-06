use crate::app::LabelAppView;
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
    DEFAULT_UI_FONT_SIZE, MAX_UI_FONT_SIZE, MIN_UI_FONT_SIZE, UiTypography,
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

pub(crate) fn open_settings(window: &mut Window, cx: &mut Context<LabelAppView>) {
    if window.has_active_dialog(cx) {
        return;
    }
    let pages = [appearance_page(cx), agent_cli_page()];
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("Settings")
            .width(px(860.))
            .margin_top(px(52.))
            .child(
                div().h(px(455.)).w_full().child(
                    Settings::new("labelapp-settings")
                        .sidebar_width(px(184.))
                        .sidebar_size_range(px(150.)..px(245.))
                        .pages(pages.clone()),
                ),
            )
    });
}

fn appearance_page(cx: &Context<LabelAppView>) -> SettingPage {
    let view = cx.weak_entity();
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

    let font_view = view.clone();
    let set_font_view = view.clone();
    let size_view = view.clone();
    let font = SettingField::scrollable_dropdown(
        font_options,
        move |cx| {
            font_view
                .upgrade()
                .and_then(|view| view.read(cx).config.ui_typography.font_family.clone())
                .unwrap_or_default()
                .into()
        },
        move |value, cx| {
            change_typography(&set_font_view, cx, |typography| {
                typography.font_family = (!value.is_empty()).then(|| value.to_string());
            });
        },
    )
    .default_value(SharedString::default());
    let haptics_read = view.clone();
    let haptics_write = view.clone();
    let haptics_field = SettingField::switch(
        move |cx| {
            haptics_read
                .upgrade()
                .map(|v| v.read(cx).config.haptic_feedback)
                .unwrap_or(true)
        },
        move |enabled, cx| {
            let _ = haptics_write.update(cx, |this, cx| {
                this.set_haptic_feedback(enabled, cx);
                if enabled {
                    perform_haptic(HapticPattern::Alignment);
                }
            });
        },
    )
    .default_value(true);

    let size = SettingField::dropdown(
        size_options,
        move |cx| {
            size_view
                .upgrade()
                .map(|view| view.read(cx).config.ui_typography.font_size)
                .unwrap_or(DEFAULT_UI_FONT_SIZE)
                .to_string()
                .into()
        },
        move |value, cx| {
            if let Ok(size) = value.parse() {
                change_typography(&view, cx, |typography| typography.font_size = size);
            }
        },
    )
    .default_value(DEFAULT_UI_FONT_SIZE.to_string());

    let _ = set_haptics_enabled;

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
}

fn change_typography(
    view: &WeakEntity<LabelAppView>,
    cx: &mut App,
    change: impl FnOnce(&mut UiTypography),
) {
    let _ = view.update(cx, |view, cx| {
        change(&mut view.config.ui_typography);
        if let Err(err) = view.store.save_config(&view.config) {
            log::warn!("Could not save appearance settings: {err}");
        }
        apply_typography(&view.config.ui_typography, cx);
    });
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
