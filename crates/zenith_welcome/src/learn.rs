//! Learn page. Docs links point at upstream Zed documentation, named as such.

use gpui::{Action, App, IntoElement, Window};
use ui::{ListItem, ListItemSpacing, prelude::*};
use zed_actions::{OpenKeymap, OpenSettings, command_palette};
use zenith_ui::FocusRingExt as _;

enum Target {
    Url(&'static str),
    Action(fn() -> Box<dyn Action>),
}

const ENTRIES: &[(&str, &str, Target)] = &[
    (
        "Command Palette",
        "Run any command by name",
        Target::Action(|| command_palette::Toggle.boxed_clone()),
    ),
    (
        "Keymap",
        "View and edit key bindings",
        Target::Action(|| OpenKeymap.boxed_clone()),
    ),
    (
        "Settings",
        "Open the settings editor",
        Target::Action(|| OpenSettings.boxed_clone()),
    ),
    (
        "Editor Documentation",
        "Upstream editor docs (zed.dev)",
        Target::Url("https://zed.dev/docs"),
    ),
    (
        "Key Bindings Guide",
        "Upstream docs (zed.dev)",
        Target::Url("https://zed.dev/docs/key-bindings"),
    ),
    (
        "Vim Mode Guide",
        "Upstream docs (zed.dev)",
        Target::Url("https://zed.dev/docs/vim"),
    ),
    (
        "Agent Panel Guide",
        "Upstream docs (zed.dev)",
        Target::Url("https://zed.dev/docs/ai/agent-panel"),
    ),
];

pub fn render_learn(cx: &mut App) -> impl IntoElement {
    v_flex()
        .gap_2()
        .max_w(rems(40.))
        .children(
            ENTRIES
                .iter()
                .enumerate()
                .map(|(ix, (title, description, target))| {
                    let open = move |window: &mut Window, cx: &mut App| match target {
                        Target::Url(url) => cx.open_url(url),
                        Target::Action(action) => window.dispatch_action(action(), cx),
                    };
                    // A focusable wrapper: `ListItem` is not a tab stop. Enter also dispatches the
                    // base keymap's menu::Confirm, so it is handled here, as `ZButton` does.
                    div()
                        .id(("learn-entry", ix))
                        .tab_index(6 + ix as isize)
                        .role(gpui::Role::Link)
                        .aria_label(*title)
                        .aria_description(*description)
                        .focus_ring(zenith_ui::tokens::R_CTL, cx)
                        .cursor_pointer()
                        .on_action(move |_: &menu::Confirm, window, cx| open(window, cx))
                        .on_click(move |_, window, cx| open(window, cx))
                        .child(
                            ListItem::new(ix)
                                .inset(true)
                                .spacing(ListItemSpacing::Sparse)
                                .child(
                                    v_flex().child(Label::new(*title)).child(
                                        Label::new(*description)
                                            .size(LabelSize::Small)
                                            .color(Color::Muted),
                                    ),
                                ),
                        )
                }),
        )
}
