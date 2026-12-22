mod assets;
mod checker;
mod config;
mod log;
mod net;
mod runtime;
mod theme;
mod ui;

use gpui::{
    point, px, size, App, AppContext, Application, Bounds, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};

use assets::Assets;
use ui::Root;

fn main() {
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1120.), px(720.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("DTC.rs".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(12.), px(12.))),
                }),
                window_background: WindowBackgroundAppearance::Blurred,
                kind: WindowKind::Normal,
                window_min_size: Some(size(px(640.), px(480.))),
                ..Default::default()
            },
            |_, cx| cx.new(Root::new),
        )
        .expect("open window");
        cx.activate(true);
    });
}
