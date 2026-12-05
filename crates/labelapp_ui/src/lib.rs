mod app;
mod batch;
mod editor;
mod inspector;
mod placeholders;
mod sidebar;

use app::{
    LabelAppView, PrintLabel, RefreshPrinter, SaveTemplate, ToggleBatch, ToggleInspector,
    ToggleSidebar,
};
use gpui_kit::assets::AllAssets;
use gpui_kit::component::{TitleBar, theme::Theme};
use gpui_kit::*;
use labelapp_components_ui::install_app_themes;

/// Launch the Zed-styled GPUI LabelApp desktop window.
pub fn run() {
    gpui_kit::application().with_assets(AllAssets).run(|cx| {
        gpui_kit::init(cx);
        install_app_themes(cx);

        cx.bind_keys([
            KeyBinding::new("cmd-enter", PrintLabel, None),
            KeyBinding::new("cmd-p", PrintLabel, None),
            KeyBinding::new("cmd-s", SaveTemplate, None),
            KeyBinding::new("cmd-r", RefreshPrinter, None),
            KeyBinding::new("cmd-b", ToggleBatch, None),
            KeyBinding::new("cmd-\\", ToggleSidebar, None),
            KeyBinding::new("cmd-shift-\\", ToggleInspector, None),
        ]);

        let mut options = TitleBar::window_options();
        if let Some(tb) = options.titlebar.as_mut() {
            tb.traffic_light_position = Some(point(px(12.), px(11.)));
        }
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1160.), px(740.)),
            cx,
        )));
        options.window_min_size = Some(size(px(880.), px(560.)));

        gpui_kit::open_window(options, cx, |window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
            window
                .observe_window_appearance(|window, cx| {
                    Theme::sync_system_appearance(Some(window), cx);
                })
                .detach();
            cx.new(|cx| LabelAppView::new(window, cx))
        })
        .expect("failed to open LabelApp window");

        cx.activate(true);
    });
}
