mod app;
mod batch;
mod editor;
mod inspector;
mod label_set;
mod menu;
mod palette;
mod placeholders;
mod settings;
mod sidebar;

use app::LabelAppView;
use gpui_kit::assets::AllAssets;
use gpui_kit::component::{TitleBar, theme::Theme};
use gpui_kit::*;
use labelapp_components_ui::install_app_themes;

pub(crate) fn open_main_window(cx: &mut App) -> Option<(AnyWindowHandle, Entity<LabelAppView>)> {
    let mut options = TitleBar::window_options();
    if let Some(tb) = options.titlebar.as_mut() {
        tb.title = Some("LabelApp".into());
        tb.traffic_light_position = Some(point(px(12.), px(11.)));
    }
    options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
        None,
        size(px(1320.), px(820.)),
        cx,
    )));
    options.window_min_size = Some(size(px(960.), px(600.)));

    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        Theme::sync_system_appearance(Some(window), cx);
        let view = cx.new(|cx| LabelAppView::new(window, cx));
        let weak_view = view.downgrade();
        window
            .observe_window_appearance(move |window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                if let Some(view) = weak_view.upgrade() {
                    let typography = view.read(cx).config.ui_typography.clone();
                    settings::apply_typography(&typography, cx);
                }
            })
            .detach();
        view
    })
    .ok()?;

    menu::set_active_window(opened.0, &opened.1, cx);
    Some(opened)
}

/// Launch the Zed-styled GPUI LabelApp desktop window.
pub fn run() {
    let app = gpui_kit::application().with_assets(AllAssets);
    app.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_main_window(cx);
        }
        cx.activate(true);
    });
    app.run(|cx| {
        gpui_kit::init(cx);
        install_app_themes(cx);
        menu::init(cx);

        open_main_window(cx).expect("failed to open LabelApp window");

        cx.activate(true);
    });
}
