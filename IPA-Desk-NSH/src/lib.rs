//! IPA Desk's window. The work itself is in `ipa_desk_core`.
#[cfg(all(target_os = "macos", debug_assertions))]
mod snapshot;
mod state;
mod text;
mod view;

use nsh_core::{
    Size,
    desktop::{QuitMode, WindowAttributes},
    element::desktop,
    prelude::*,
};

pub const APP_ID: &str = "cn.xaya.ipadesk";

#[component]
pub fn App() -> impl IntoElement {
    let ui = state::Ui::new();
    desktop::set_quit_mode(QuitMode::Explicit);
    desktop::on_quit_request(move || ui.leave());
    #[cfg(all(target_os = "macos", debug_assertions))]
    snapshot::start(ui);
    let mut attributes = WindowAttributes::default();
    attributes.min_size = Some(Some(Size::new(px(860.0), px(640.0))));
    attributes.close_on_press = Some(false);
    desktop::window()
        .id("main")
        .title("IPA Desk")
        .default_size(Size::new(px(1000.0), px(740.0)))
        .attributes(attributes)
        .on_close_press(move |_| ui.leave())
        .content(move || view::window(ui))
}
