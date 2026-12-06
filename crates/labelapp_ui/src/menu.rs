use crate::app::{
    AddBarcodeBlock, AddImageBlock, AddQrBlock, AddSpacerBlock, AddTextBlock, CycleTapeWidth,
    CycleTextAlign, DeleteBlock, DuplicateLabel, ExportPng, FeedAndCut, FocusBlocks, FocusEditor,
    FontSizeAuto, FontSizeLarger, FontSizeSmaller, LabelAppView, MoveBlockEarlier, MoveBlockLater,
    NextBatchLabel, OpenCommandPalette, PickFont, PrevBatchLabel, PrintLabel, RefreshPrinter,
    SaveTemplate, SelectNextBlock, SelectPrevBlock, ShowLibrary, ToggleBatch, ToggleBlockEnabled,
    ToggleCenterVertically, ToggleHaptics, ToggleInspector, TogglePixelGrid, ToggleSidebar,
    ToggleTextInvert, Zoom100, Zoom200, Zoom300, ZoomFit, ZoomIn, ZoomOut,
};
use crate::open_main_window;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{
    Copy, Cut, Paste, Redo, SelectAll, ShowCharacterPalette, Undo,
};
use gpui_kit::*;
use labelapp_components_ui::PreviewZoom;

gpui_kit::actions!(
    labelapp_menu,
    [
        About,
        CheckForUpdates,
        OpenSettings,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        NewLabel,
        OpenTemplate,
        CloseWindow,
        MinimizeWindow,
        ZoomWindow,
        ToggleFullscreen,
        BringAllToFront,
        ShowShortcuts,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
    pub show_left_sidebar: bool,
    pub show_right_inspector: bool,
    pub show_batch: bool,
    pub zoom: PreviewZoom,
    pub pixel_grid: bool,
    pub haptic_feedback: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            show_left_sidebar: true,
            show_right_inspector: true,
            show_batch: false,
            zoom: PreviewZoom::Fit,
            pixel_grid: false,
            haptic_feedback: true,
        }
    }
}

#[derive(Default)]
struct ActiveLabelApp(Option<(AnyWindowHandle, WeakEntity<LabelAppView>)>);

impl Global for ActiveLabelApp {}

pub fn set_active_window(
    window: AnyWindowHandle,
    view: &Entity<LabelAppView>,
    cx: &mut App,
) {
    crate::settings::set_preferences_store(view.read(cx).store.clone(), cx);
    cx.set_global(ActiveLabelApp(Some((window, view.downgrade()))));
}

pub fn sync_menus(state: MenuState, cx: &App) {
    cx.set_menus(build_menus(state));
}

pub fn init(cx: &mut App) {
    cx.set_global(ActiveLabelApp::default());

    // Bind `cmd-p` before `cmd-enter` so macOS displays `⌘P` on File > Print…,
    // while keeping both shortcuts active for printing.
    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-n", NewLabel, None),
        KeyBinding::new("cmd-d", DuplicateLabel, None),
        KeyBinding::new("cmd-o", OpenTemplate, None),
        KeyBinding::new("cmd-shift-l", ShowLibrary, None),
        KeyBinding::new("cmd-s", SaveTemplate, None),
        KeyBinding::new("cmd-e", ExportPng, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-p", PrintLabel, None),
        KeyBinding::new("cmd-enter", PrintLabel, None),
        KeyBinding::new("cmd-\\", ToggleSidebar, None),
        KeyBinding::new("cmd-shift-\\", ToggleInspector, None),
        KeyBinding::new("cmd-b", ToggleBatch, None),
        KeyBinding::new("cmd-0", ZoomFit, None),
        KeyBinding::new("cmd-1", Zoom100, None),
        KeyBinding::new("cmd-2", Zoom200, None),
        KeyBinding::new("cmd-3", Zoom300, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-'", TogglePixelGrid, None),
        KeyBinding::new("ctrl-cmd-f", ToggleFullscreen, None),
        KeyBinding::new("cmd-r", RefreshPrinter, None),
        KeyBinding::new("cmd-k", FeedAndCut, None),
        KeyBinding::new("cmd-m", MinimizeWindow, None),
        KeyBinding::new("cmd-shift-p", OpenCommandPalette, None),
        KeyBinding::new("cmd-t", PickFont, None),
        KeyBinding::new("cmd-shift-e", FocusEditor, None),
        KeyBinding::new("cmd-shift-b", FocusBlocks, None),
        KeyBinding::new("cmd-alt-1", AddTextBlock, None),
        KeyBinding::new("cmd-alt-2", AddQrBlock, None),
        KeyBinding::new("cmd-alt-3", AddBarcodeBlock, None),
        KeyBinding::new("cmd-alt-4", AddImageBlock, None),
        KeyBinding::new("cmd-alt-5", AddSpacerBlock, None),
        KeyBinding::new("cmd-alt-[", SelectPrevBlock, None),
        KeyBinding::new("cmd-alt-]", SelectNextBlock, None),
        KeyBinding::new("ctrl-cmd-up", MoveBlockEarlier, None),
        KeyBinding::new("ctrl-cmd-down", MoveBlockLater, None),
        KeyBinding::new("cmd-shift-h", ToggleBlockEnabled, None),
        KeyBinding::new("cmd-shift-backspace", DeleteBlock, None),
        KeyBinding::new("cmd-shift-a", CycleTextAlign, None),
        KeyBinding::new("cmd-shift-i", ToggleTextInvert, None),
        KeyBinding::new("cmd-shift-c", ToggleCenterVertically, None),
        KeyBinding::new("cmd-alt-0", FontSizeAuto, None),
        KeyBinding::new("cmd-alt-=", FontSizeLarger, None),
        KeyBinding::new("cmd-alt--", FontSizeSmaller, None),
        KeyBinding::new("cmd-shift-[", PrevBatchLabel, None),
        KeyBinding::new("cmd-shift-]", NextBatchLabel, None),
        KeyBinding::new("cmd-shift-t", CycleTapeWidth, None),
        KeyBinding::new("cmd-/", ShowShortcuts, None),
    ]);

    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &BringAllToFront, cx| cx.activate(true));

    cx.on_action(|_: &About, cx| {
        with_or_open_main_view(cx, |view, window, cx| {
            view.open_about_dialog(window, cx);
        });
    });
    cx.on_action(|_: &CheckForUpdates, cx| {
        with_or_open_main_view(cx, |view, window, cx| {
            view.check_for_updates(true, window, cx);
        });
    });
    cx.on_action(|_: &OpenSettings, cx| {
        crate::settings::open_settings(cx);
    });
    cx.on_action(|_: &ShowShortcuts, cx| {
        with_or_open_main_view(cx, |view, window, cx| {
            view.open_shortcuts_dialog(window, cx);
        });
    });
    cx.on_action(|_: &NewLabel, cx| {
        cx.defer(|cx| {
            if let Some((win_handle, weak_view)) = active_window_handle(cx) {
                let _ = win_handle.update(cx, |_, window, cx| {
                    if !window.has_active_dialog(cx) {
                        let _ = weak_view.update(cx, |view, cx| view.new_design(window, cx));
                    }
                });
                cx.activate(true);
            } else {
                open_main_window(cx);
                cx.activate(true);
            }
        });
    });
    cx.on_action(|_: &OpenTemplate, cx| {
        with_or_open_main_view(cx, |view, window, cx| {
            view.open_template_file(window, cx);
        });
    });

    cx.on_action(|_: &CloseWindow, cx| {
        with_active_window(cx, |window| window.remove_window());
    });
    cx.on_action(|_: &MinimizeWindow, cx| {
        with_active_window(cx, |window| window.minimize_window());
    });
    cx.on_action(|_: &ZoomWindow, cx| {
        with_active_window(cx, |window| window.zoom_window());
    });
    cx.on_action(|_: &ToggleFullscreen, cx| {
        with_active_window(cx, |window| window.toggle_fullscreen());
    });

    sync_menus(MenuState::default(), cx);
}

pub(crate) fn main_view(cx: &App) -> Option<Entity<LabelAppView>> {
    active_window_handle(cx)?.1.upgrade()
}

fn active_window_handle(cx: &App) -> Option<(AnyWindowHandle, WeakEntity<LabelAppView>)> {
    let (win, view) = cx.global::<ActiveLabelApp>().0.as_ref()?.clone();
    if cx.windows().contains(&win) && view.upgrade().is_some() {
        Some((win, view))
    } else {
        None
    }
}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    cx.defer(move |cx| {
        if let Some(window) = cx
            .active_window()
            .or_else(|| cx.windows().into_iter().next())
        {
            let _ = window.update(cx, |_, window, _| f(window));
        }
    });
}

fn with_or_open_main_view(
    cx: &mut App,
    f: impl FnOnce(&mut LabelAppView, &mut Window, &mut Context<LabelAppView>) + 'static,
) {
    // `cx.on_action` fires while the active window is leased out during dispatch,
    // so defer until the window returns to `cx.windows` before calling `win_handle.update`.
    cx.defer(move |cx| {
        let target = active_window_handle(cx).or_else(|| {
            open_main_window(cx).map(|(win, view)| (win, view.downgrade()))
        });
        if let Some((win_handle, weak_view)) = target {
            let _ = win_handle.update(cx, |_, window, cx| {
                let _ = weak_view.update(cx, |view, cx| f(view, window, cx));
            });
            cx.activate(true);
        }
    });
}

pub fn build_menus(state: MenuState) -> Vec<Menu> {
    vec![
        Menu::new("LabelApp").items([
            MenuItem::action("About LabelApp", About),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide LabelApp", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit LabelApp", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Label", NewLabel),
            MenuItem::action("Duplicate Label", DuplicateLabel),
            MenuItem::action("Open Template…", OpenTemplate),
            MenuItem::action("Browse Library", ShowLibrary),
            MenuItem::separator(),
            MenuItem::action("Save Template…", SaveTemplate),
            MenuItem::action("Export PNG…", ExportPng),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
            MenuItem::separator(),
            MenuItem::action("Print…", PrintLabel),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Emoji & Symbols", ShowCharacterPalette),
        ]),
        Menu::new("View").items([
            MenuItem::action("Command Palette…", OpenCommandPalette),
            MenuItem::separator(),
            MenuItem::action("Show Left Sidebar", ToggleSidebar).checked(state.show_left_sidebar),
            MenuItem::action("Show Right Sidebar", ToggleInspector)
                .checked(state.show_right_inspector),
            MenuItem::action("Show Batch Panel", ToggleBatch).checked(state.show_batch),
            MenuItem::separator(),
            MenuItem::action("Zoom to Fit", ZoomFit).checked(state.zoom == PreviewZoom::Fit),
            MenuItem::action("Actual Size (1×)", Zoom100)
                .checked(state.zoom == PreviewZoom::Scale100),
            MenuItem::action("Zoom 2×", Zoom200).checked(state.zoom == PreviewZoom::Scale200),
            MenuItem::action("Zoom 3×", Zoom300).checked(state.zoom == PreviewZoom::Scale300),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Pixel Grid", TogglePixelGrid).checked(state.pixel_grid),
            MenuItem::separator(),
            MenuItem::action("Trackpad Haptic Feedback", ToggleHaptics)
                .checked(state.haptic_feedback),
            MenuItem::separator(),
            MenuItem::action("Toggle Full Screen", ToggleFullscreen),
        ]),
        Menu::new("Label").items([
            MenuItem::action("Focus Content Editor", FocusEditor),
            MenuItem::action("Focus Blocks List", FocusBlocks),
            MenuItem::separator(),
            MenuItem::action("Add Text Block", AddTextBlock),
            MenuItem::action("Add QR Code Block", AddQrBlock),
            MenuItem::action("Add Barcode Block", AddBarcodeBlock),
            MenuItem::action("Add Image Block", AddImageBlock),
            MenuItem::action("Add Spacer Block", AddSpacerBlock),
            MenuItem::separator(),
            MenuItem::action("Pick Font…", PickFont),
            MenuItem::action("Auto-fit Font Size", FontSizeAuto),
            MenuItem::action("Increase Font Size", FontSizeLarger),
            MenuItem::action("Decrease Font Size", FontSizeSmaller),
            MenuItem::action("Cycle Text Alignment", CycleTextAlign),
            MenuItem::action("Toggle Invert Ink", ToggleTextInvert),
            MenuItem::action("Toggle Center Vertically", ToggleCenterVertically),
            MenuItem::separator(),
            MenuItem::action("Select Previous Block", SelectPrevBlock),
            MenuItem::action("Select Next Block", SelectNextBlock),
            MenuItem::action("Move Block Earlier", MoveBlockEarlier),
            MenuItem::action("Move Block Later", MoveBlockLater),
            MenuItem::action("Toggle Block Visibility", ToggleBlockEnabled),
            MenuItem::action("Remove Block", DeleteBlock),
            MenuItem::separator(),
            MenuItem::action("Previous Batch Label", PrevBatchLabel),
            MenuItem::action("Next Batch Label", NextBatchLabel),
            MenuItem::action("Cycle Tape Width", CycleTapeWidth),
        ]),
        Menu::new("Printer").items([
            MenuItem::action("Refresh USB Printer", RefreshPrinter),
            MenuItem::action("Feed & Cut Tape", FeedAndCut),
        ]),
        // macOS matches the exact "Window" title to attach NSApp.windowsMenu.
        Menu::new("Window").items([
            MenuItem::action("Minimize", MinimizeWindow),
            MenuItem::action("Zoom", ZoomWindow),
            MenuItem::separator(),
            MenuItem::action("Bring All to Front", BringAllToFront),
        ]),
        Menu::new("Help").items([MenuItem::action("Keyboard Shortcuts", ShowShortcuts)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::{MenuState, build_menus};
    use gpui_kit::{MenuItem, OsAction, SystemMenuType};
    use labelapp_components_ui::PreviewZoom;

    fn item_names(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                MenuItem::SystemMenu(os) => Some(os.name.to_string()),
                MenuItem::Submenu(sub) => Some(sub.name.to_string()),
                MenuItem::Separator => None,
            })
            .collect()
    }

    #[test]
    fn builds_standard_macos_menu_bar_structure() {
        let menus = build_menus(MenuState::default());
        let names: Vec<_> = menus.iter().map(|m| m.name.as_ref()).collect();
        assert_eq!(
            names,
            vec![
                "LabelApp", "File", "Edit", "View", "Label", "Printer", "Window", "Help"
            ]
        );

        assert_eq!(
            item_names(&menus[0].items),
            vec![
                "About LabelApp",
                "Check for Updates…",
                "Settings…",
                "Services",
                "Hide LabelApp",
                "Hide Others",
                "Show All",
                "Quit LabelApp"
            ]
        );
        assert!(matches!(
            menus[0].items[5],
            MenuItem::SystemMenu(ref os) if os.menu_type == SystemMenuType::Services
        ));

        assert_eq!(
            item_names(&menus[1].items),
            vec![
                "New Label",
                "Duplicate Label",
                "Open Template…",
                "Browse Library",
                "Save Template…",
                "Export PNG…",
                "Close Window",
                "Print…"
            ]
        );

        assert_eq!(
            item_names(&menus[2].items),
            vec![
                "Undo",
                "Redo",
                "Cut",
                "Copy",
                "Paste",
                "Select All",
                "Emoji & Symbols"
            ]
        );
        assert!(matches!(
            menus[2].items[3],
            MenuItem::Action {
                os_action: Some(OsAction::Cut),
                ..
            }
        ));
        assert!(matches!(
            menus[2].items[4],
            MenuItem::Action {
                os_action: Some(OsAction::Copy),
                ..
            }
        ));

        assert_eq!(
            item_names(&menus[6].items),
            vec!["Minimize", "Zoom", "Bring All to Front"]
        );
    }

    #[test]
    fn view_menu_reflects_checkmarks_from_menu_state() {
        let menus = build_menus(MenuState {
            show_left_sidebar: false,
            show_right_inspector: true,
            show_batch: true,
            zoom: PreviewZoom::Scale200,
            pixel_grid: true,
            haptic_feedback: false,
        });
        let view_items = &menus[3].items;

        let is_checked = |label: &str| {
            view_items
                .iter()
                .find_map(|item| match item {
                    MenuItem::Action { name, .. } if name.as_ref() == label => {
                        Some(item.is_checked())
                    }
                    _ => None,
                })
                .expect("menu item exists")
        };

        assert!(!is_checked("Show Left Sidebar"));
        assert!(is_checked("Show Right Sidebar"));
        assert!(is_checked("Show Batch Panel"));
        assert!(!is_checked("Zoom to Fit"));
        assert!(is_checked("Zoom 2×"));
        assert!(is_checked("Pixel Grid"));
        assert!(!is_checked("Trackpad Haptic Feedback"));

        let label_items = item_names(&menus[4].items);
        assert!(label_items.contains(&"Pick Font…".to_string()));
        assert!(label_items.contains(&"Add Text Block".to_string()));
        assert!(label_items.contains(&"Cycle Text Alignment".to_string()));
        assert!(label_items.contains(&"Cycle Tape Width".to_string()));
    }
}
