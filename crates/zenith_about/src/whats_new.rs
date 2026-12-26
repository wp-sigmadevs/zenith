//! The What's New page (board 61b): the notes of this version and of the ones before it.

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Pixels,
    Role, ScrollHandle, SharedString, TextStyleRefinement, Window, point,
};
use markdown::{
    CodeBlockRenderer, CopyButtonVisibility, Markdown, MarkdownElement, MarkdownFont,
    MarkdownStyle, WrapButtonVisibility,
};
use semver::Version;
use ui::prelude::*;
use workspace::{
    MultiWorkspace, Workspace,
    item::{Item, ItemEvent},
};
use zenith_ui::{
    Badge, EmptyState, FocusNextControl, FocusPreviousControl, Tone, ZButton, move_focus, tokens,
};

use crate::{
    feed::{RELEASES_PAGE, notes_url},
    notes::{self, Notes, Section},
};

gpui::actions!(
    zenith_about,
    [
        /// Shows what is new in this version of Zenith.
        WhatsNew,
        /// Scrolls the What's New page up by one screen.
        ScrollPageUp,
        /// Scrolls the What's New page down by one screen.
        ScrollPageDown
    ]
);

/// Opens the page in the front project window, or goes to it when it is open there.
pub fn show(cx: &mut App) {
    crate::updated::dismiss(cx);
    // Not `with_active_or_new_workspace` first: from the About window it would open a new one.
    // All windows after the stack, which may leave out minimised ones.
    let front = cx
        .window_stack()
        .unwrap_or_default()
        .into_iter()
        .chain(cx.windows())
        .find_map(|window| window.downcast::<MultiWorkspace>());
    let Some(front) = front else {
        workspace::with_active_or_new_workspace(cx, show_in);
        return;
    };
    cx.defer(move |cx| {
        let shown = front.update(cx, |multi_workspace, window, cx| {
            window.activate_window();
            let workspace = multi_workspace.workspace().clone();
            workspace.update(cx, |workspace, cx| show_in(workspace, window, cx));
        });
        if let Err(error) = shown {
            log::error!("cannot show What's New: {error:#}");
        }
    });
}

fn show_in(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let open = workspace.items_of_type::<WhatsNewPage>(cx).next();
    if let Some(open) = open {
        workspace.activate_item(&open, true, true, window, cx);
        return;
    }
    let current = crate::release_version(crate::ZENITH_VERSION);
    let notes = notes::list(current.as_ref());
    let page = cx.new(|cx| WhatsNewPage::new(current, notes, cx));
    workspace.add_item_to_active_pane(Box::new(page), None, true, window, cx);
}

struct Release {
    version: Version,
    /// `None` when there are no notes for this version.
    released: Option<SharedString>,
    sections: Vec<(Section, Entity<Markdown>, SharedString)>,
    link: FocusHandle,
}

pub struct WhatsNewPage {
    releases: Vec<Release>,
    all_releases: FocusHandle,
    scroll: ScrollHandle,
    focus_handle: FocusHandle,
}

impl WhatsNewPage {
    fn new(current: Option<Version>, notes: Vec<(Version, Notes)>, cx: &mut Context<Self>) -> Self {
        let mut releases: Vec<_> = notes
            .into_iter()
            .map(|(version, notes)| Release {
                version,
                released: Some(
                    format!(
                        "{} {}, {}",
                        notes.released.month(),
                        notes.released.day(),
                        notes.released.year()
                    )
                    .into(),
                ),
                sections: notes
                    .sections
                    .into_iter()
                    .map(|(section, text)| {
                        let spoken = spoken(&text).into();
                        let text = cx.new(|cx| Markdown::new(text.into(), None, None, cx));
                        (section, text, spoken)
                    })
                    .collect(),
                link: cx.focus_handle(),
            })
            .collect();
        if let Some(current) = current
            && releases
                .first()
                .is_none_or(|first| first.version != current)
        {
            releases.insert(
                0,
                Release {
                    version: current,
                    released: None,
                    sections: Vec::new(),
                    link: cx.focus_handle(),
                },
            );
        }
        Self {
            releases,
            all_releases: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            focus_handle: cx.focus_handle(),
        }
    }

    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        move_focus(&self.focus_handle, forward, window, cx);
        // The page's children are the title, the versions and the last link.
        let version = self
            .releases
            .iter()
            .position(|release| release.link.is_focused(window));
        if let Some(ix) = version {
            self.scroll.scroll_to_top_of_item(ix + 1);
        } else if self.all_releases.is_focused(window) {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    fn scroll_by(&mut self, distance: Pixels, cx: &mut Context<Self>) {
        let offset = self.scroll.offset();
        let lowest = -self.scroll.max_offset().y;
        let y = (offset.y - distance).clamp(lowest.min(px(0.)), px(0.));
        self.scroll.set_offset(point(offset.x, y));
        cx.notify();
    }

    fn scroll_page(&mut self, down: bool, cx: &mut Context<Self>) {
        let page = (self.scroll.bounds().size.height - px(40.)).max(px(40.));
        self.scroll_by(if down { page } else { -page }, cx);
    }

    fn render_release(&self, ix: usize, window: &Window, cx: &App) -> AnyElement {
        let release = &self.releases[ix];
        let colors = cx.theme().colors();
        let muted = Color::Custom(tokens::readable_on(colors.text_muted, colors.background));
        let version = release.version.to_string();
        let spoken_version = match &release.released {
            Some(released) => format!("{version}, {released}"),
            None => version.clone(),
        };
        let url = notes_url(&release.version);
        let link = ZButton::link(("whats-new-link", ix), "View on GitHub")
            .aria_label(format!("View {version} on GitHub"))
            .track_focus(&release.link)
            .tab_index(0)
            .on_click(move |_, _, cx| cx.open_url(&url));
        // Beside the version, or below the sentence that there are no notes.
        let (link, link_below) = if release.released.is_some() {
            (Some(link), None)
        } else {
            (None, Some(link))
        };
        column()
            .when(ix == 1, |this| {
                this.child(
                    div()
                        .border_t_1()
                        .border_color(colors.border_variant)
                        .pt(px(16.))
                        .mb(px(14.))
                        .child(
                            heading("whats-new-earlier", 2, "Earlier versions").child(
                                Label::new("Earlier versions")
                                    .size(LabelSize::Custom(tokens::FS_HEAD))
                                    .weight(FontWeight::SEMIBOLD)
                                    .color(muted),
                            ),
                        ),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mb(px(14.))
                    .child(
                        heading(("whats-new-version", ix), 2, spoken_version).child(
                            Label::new(version.clone())
                                .size(LabelSize::Custom(tokens::FS_TITLE))
                                .weight(FontWeight::SEMIBOLD),
                        ),
                    )
                    .children(
                        crate::release_tag_label(&version)
                            .map(|label| Badge::new(label, Tone::Warn)),
                    )
                    .children(release.released.clone().map(|released| {
                        Label::new(released)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(muted)
                    }))
                    .child(div().flex_1())
                    .children(link),
            )
            .children(link_below.map(|link| {
                let text = "There are no notes for this version.";
                v_flex()
                    .items_start()
                    .gap(px(18.))
                    .mb(px(20.))
                    .child(
                        div()
                            .id("whats-new-none")
                            .role(Role::Label)
                            .aria_label(text)
                            .child(
                                Label::new(text)
                                    .size(LabelSize::Custom(tokens::FS_BASE))
                                    .color(muted),
                            ),
                    )
                    .child(link)
            }))
            .children(release.sections.iter().enumerate().map(
                |(section_ix, (section, text, spoken))| {
                    let (name, icon, color) = match section {
                        Section::New => ("New", IconName::Sparkle, Color::Accent),
                        Section::Improved => ("Improved", IconName::BoltFilled, muted),
                        Section::Fixed => ("Fixed", IconName::Check, Color::Success),
                    };
                    v_flex()
                        .w_full()
                        .mb(px(18.))
                        .gap(px(8.))
                        .child(
                            heading(
                                SharedString::from(format!("whats-new-{ix}-{section_ix}")),
                                3,
                                name,
                            )
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(Icon::new(icon).size(IconSize::Small).color(color))
                            .child(
                                Label::new(name)
                                    .size(LabelSize::Custom(tokens::FS_HEAD))
                                    .weight(FontWeight::SEMIBOLD),
                            ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "whats-new-text-{ix}-{section_ix}"
                                )))
                                .w_full()
                                .min_w_0()
                                .debug_selector(|| format!("whats-new-text-{ix}-{section_ix}"))
                                .role(Role::Label)
                                .aria_label(spoken.clone())
                                // The Markdown element takes its text size from here.
                                .text_size(tokens::FS_BASE)
                                .child(
                                    MarkdownElement::new(text.clone(), text_style(window, cx))
                                        // The hover buttons have no name for a screen reader.
                                        .code_block_renderer(CodeBlockRenderer::Default {
                                            copy_button_visibility: CopyButtonVisibility::Hidden,
                                            wrap_button_visibility: WrapButtonVisibility::Hidden,
                                            border: false,
                                        })
                                        .on_url_click(|url, _, cx| open_link(&url, cx)),
                                ),
                        )
                },
            ))
            .into_any_element()
    }
}

/// The text of a section for a screen reader, to which the Markdown element says nothing.
fn spoken(markdown: &str) -> String {
    let mut spoken = String::new();
    for line in markdown.lines() {
        let line = line.trim();
        let table_rule = line.contains('|') && line.chars().all(|c| "|-: ".contains(c));
        if table_rule || line.starts_with("```") || line.starts_with("~~~") {
            continue;
        }
        let mut line = line.replace("**", "").replace('`', "");
        if line.starts_with('|') {
            line = line.trim_matches(['|', ' ']).replace(" | ", ", ");
        }
        // `[text](url)`: only the text.
        while let Some(middle) = line.find("](")
            && let Some(start) = line[..middle].rfind('[')
            && let Some(length) = line[middle..].find(')')
        {
            line.replace_range(middle..=middle + length, "");
            line.remove(start);
        }
        spoken.push_str(&line);
        spoken.push('\n');
    }
    spoken.trim_end().to_string()
}

/// Only web pages: the notes have no reason to open anything else.
fn open_link(url: &str, cx: &mut App) {
    if url.starts_with("https://") {
        cx.open_url(url);
    }
}

fn text_style(window: &Window, cx: &App) -> MarkdownStyle {
    let mut style = MarkdownStyle::themed(MarkdownFont::Editor, window, cx);
    style.base_text_style.refine(&TextStyleRefinement {
        font_size: Some(tokens::FS_BASE.into()),
        line_height: Some(gpui::relative(1.5)),
        ..Default::default()
    });
    style.paragraph_line_height = gpui::relative(1.5);
    style.list_spacing = px(12.);
    style.code_block.text.font_size = Some(tokens::FS_SMALL.into());
    style.inline_code.font_size = Some(tokens::FS_SMALL.into());
    style.code_block_overflow_x_scroll = true;
    let colors = cx.theme().colors();
    style.link.color = Some(tokens::readable_on(colors.text_accent, colors.background));
    style
}

/// One child of the page: full width up to 640 px, centred.
fn column() -> gpui::Div {
    v_flex().flex_none().w_full().max_w(tokens::W_MODAL)
}

fn heading(
    id: impl Into<gpui::ElementId>,
    level: usize,
    label: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(label)
}

impl Render for WhatsNewPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all_releases = || {
            ZButton::link("whats-new-all", "All releases on GitHub")
                .track_focus(&self.all_releases)
                .tab_index(0)
                .on_click(|_, _, cx| cx.open_url(RELEASES_PAGE))
        };
        let root = div()
            .id("zenith-whats-new")
            .role(Role::Document)
            .aria_label("What’s New in Zenith")
            .key_context("ZenithWhatsNew")
            .track_focus(&self.focus_handle)
            .tab_group()
            .on_action(cx.listener(|this, _: &FocusNextControl, window, cx| {
                this.move_focus(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousControl, window, cx| {
                this.move_focus(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::SelectNext, _, cx| this.scroll_by(px(40.), cx)))
            .on_action(
                cx.listener(|this, _: &menu::SelectPrevious, _, cx| this.scroll_by(px(-40.), cx)),
            )
            .on_action(
                cx.listener(|this, _: &menu::SelectFirst, _, cx| this.scroll_by(Pixels::MIN, cx)),
            )
            .on_action(
                cx.listener(|this, _: &menu::SelectLast, _, cx| this.scroll_by(Pixels::MAX, cx)),
            )
            .on_action(cx.listener(|this, _: &ScrollPageUp, _, cx| this.scroll_page(false, cx)))
            .on_action(cx.listener(|this, _: &ScrollPageDown, _, cx| this.scroll_page(true, cx)))
            .size_full()
            .bg(cx.theme().colors().background);
        if self.releases.is_empty() {
            return root.child(
                v_flex().size_full().justify_center().items_center().child(
                    EmptyState::new(IconName::Sparkle, "No release notes in this build")
                        .action(all_releases()),
                ),
            );
        }
        root.child(
            v_flex()
                .id("zenith-whats-new-scroll")
                .size_full()
                .items_center()
                .p(px(24.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(
                    column().mb(px(20.)).child(
                        heading("whats-new-title", 1, "What’s New in Zenith").child(
                            Label::new("What’s New in Zenith")
                                .size(LabelSize::Custom(tokens::FS_DISPLAY))
                                .weight(FontWeight::SEMIBOLD),
                        ),
                    ),
                )
                .children((0..self.releases.len()).map(|ix| self.render_release(ix, window, cx)))
                .child(column().items_start().child(all_releases())),
        )
    }
}

impl EventEmitter<ItemEvent> for WhatsNewPage {}

impl Focusable for WhatsNewPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Item for WhatsNewPage {
    type Event = ItemEvent;

    fn tab_content_text(&self, _: usize, _: &App) -> SharedString {
        "What’s New".into()
    }

    fn tab_icon(&self, _: &Window, _: &App) -> Option<Icon> {
        Some(Icon::new(IconName::Sparkle).color(Color::Accent))
    }

    fn show_toolbar(&self) -> bool {
        false
    }

    fn to_item_events(event: &Self::Event, f: &mut dyn FnMut(ItemEvent)) {
        f(*event)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, TestAppContext, VisualTestContext, size};
    use settings::{KeybindSource, KeymapFile, KeymapFileLoadResult, SettingsStore};
    use time::{Date, Month};

    use super::*;

    const LONG: &str = "**A long heading that has to wrap in a narrow window**\n\nText with \
        [a link](https://x.test) and `code`, long enough to wrap in a narrow window.\n\n```json\n\
        { \"zenith\": { \"ide_server\": { \"enabled\": false, \"mcp_http\": false } } }\n```\n\n\
        - one\n- two\n- three\n- four\n- five\n- six";

    fn setup(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            cx.on_action(|_: &WhatsNew, cx| show(cx));
            for (file, source) in [
                (settings::default_keymap(), KeybindSource::Default),
                (
                    include_str!("../../../assets/keymaps/zenith.json").into(),
                    KeybindSource::Base,
                ),
            ] {
                // Most actions of the full keymaps are not registered in this test.
                let (KeymapFileLoadResult::Success { mut key_bindings }
                | KeymapFileLoadResult::SomeFailedToLoad {
                    mut key_bindings, ..
                }) = KeymapFile::load(&file, cx)
                else {
                    panic!("the keymap is not valid JSON");
                };
                for key in &mut key_bindings {
                    key.set_meta(source.meta());
                }
                cx.bind_keys(key_bindings);
            }
        });
    }

    fn version(version: &str) -> Version {
        Version::parse(version).unwrap()
    }

    fn notes(name: &str) -> (Version, Notes) {
        let notes = Notes {
            released: Date::from_calendar_date(2026, Month::December, 9).unwrap(),
            sections: vec![
                (Section::New, LONG.to_string()),
                (Section::Fixed, LONG.to_string()),
            ],
        };
        (version(name), notes)
    }

    fn open(
        current: Option<&str>,
        listed: &[&str],
        width: f32,
        cx: &mut TestAppContext,
    ) -> (Entity<WhatsNewPage>, VisualTestContext) {
        setup(cx);
        let listed = listed.iter().map(|name| notes(name)).collect();
        let (page, vcx) =
            cx.add_window_view(|_, cx| WhatsNewPage::new(current.map(version), listed, cx));
        vcx.simulate_resize(size(px(width), px(700.)));
        page.update_in(vcx, |page, window, cx| {
            window.focus(&page.focus_handle, cx);
        });
        vcx.run_until_parked();
        let vcx = vcx.clone();
        (page, vcx)
    }

    #[gpui::test]
    fn a_version_without_notes_comes_first(cx: &mut TestAppContext) {
        let (page, cx) = open(Some("1.0.0"), &["0.9.0"], 900., cx);
        page.read_with(&cx, |page, _| {
            let shown: Vec<_> = page
                .releases
                .iter()
                .map(|release| (release.version.to_string(), release.released.as_deref()))
                .collect();
            assert_eq!(
                shown,
                [
                    ("1.0.0".to_string(), None),
                    ("0.9.0".to_string(), Some("December 9, 2026"))
                ]
            );
        });
        let (page, cx) = open(Some("1.0.0"), &["1.0.0"], 900., &mut { cx.cx });
        page.read_with(&cx, |page, _| assert_eq!(page.releases.len(), 1));
    }

    #[gpui::test]
    fn the_page_fits_a_narrow_window(cx: &mut TestAppContext) {
        let (page, cx) = open(None, &["1.0.0-beta.2", "1.0.0-beta.1"], 420., cx);
        page.read_with(&cx, |page, _| {
            for ix in 0..4 {
                let bounds: Bounds<Pixels> = page.scroll.bounds_for_item(ix).unwrap();
                assert!(bounds.left() >= px(24.), "{ix}: {bounds:?}");
                assert!(bounds.right() <= px(396.), "{ix}: {bounds:?}");
            }
            assert_eq!(page.scroll.max_offset().x, px(0.));
        });
        let (page, cx) = open(None, &["1.0.0"], 1200., &mut { cx.cx });
        page.read_with(&cx, |page, _| {
            let bounds = page.scroll.bounds_for_item(1).unwrap();
            assert_eq!(bounds.size.width, px(640.));
            assert_eq!(bounds.left(), px(280.));
        });
    }

    #[gpui::test]
    fn keys_scroll_and_reach_the_links(cx: &mut TestAppContext) {
        let (page, mut cx) = open(None, &["1.0.0-beta.2", "1.0.0-beta.1"], 420., cx);
        let y = |cx: &VisualTestContext| page.read_with(cx, |page, _| page.scroll.offset().y);
        let lowest = page.read_with(&cx, |page, _| -page.scroll.max_offset().y);
        assert!(lowest < px(-200.), "the page is longer than the window");

        cx.simulate_keystrokes("down down up");
        assert_eq!(y(&cx), px(-40.));
        cx.simulate_keystrokes("end");
        assert_eq!(y(&cx), lowest);
        cx.simulate_keystrokes("home");
        assert_eq!(y(&cx), px(0.));
        cx.simulate_keystrokes("pagedown");
        assert_eq!(y(&cx), px(-660.));
        cx.simulate_keystrokes("pageup");
        assert_eq!(y(&cx), px(0.));

        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/wp-sigmadevs/zenith/releases/tag/zenith-v1.0.0-beta.2")
        );
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/wp-sigmadevs/zenith/releases/tag/zenith-v1.0.0-beta.1")
        );
        assert!(y(&cx) < px(-200.), "the focused link scrolls into view");
        cx.simulate_keystrokes("tab enter");
        assert_eq!(cx.opened_url().as_deref(), Some(RELEASES_PAGE));
        assert_eq!(y(&cx), lowest);
        cx.simulate_keystrokes("shift-tab enter");
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/wp-sigmadevs/zenith/releases/tag/zenith-v1.0.0-beta.1")
        );

        // The keys still work after a click in the text.
        cx.simulate_keystrokes("home");
        let text = cx.debug_bounds("whats-new-text-0-0").unwrap();
        cx.simulate_click(text.origin + point(px(4.), px(8.)), Default::default());
        cx.simulate_keystrokes("pagedown");
        assert_eq!(y(&cx), px(-660.));
        cx.simulate_keystrokes("pageup down");
        assert_eq!(y(&cx), px(-40.));
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/wp-sigmadevs/zenith/releases/tag/zenith-v1.0.0-beta.2"),
            "Tab reaches a link"
        );
    }

    #[gpui::test]
    fn only_web_links_open(cx: &mut TestAppContext) {
        setup(cx);
        let link = |section, url| (section, format!("[a link to click]({url})"));
        let notes = Notes {
            released: Date::from_calendar_date(2026, Month::December, 9).unwrap(),
            sections: vec![
                link(Section::New, "http://x.test"),
                link(Section::Improved, "file:///etc/hosts"),
                link(Section::Fixed, "https://x.test"),
            ],
        };
        let listed = vec![(version("1.0.0"), notes)];
        let (_, cx) = cx.add_window_view(|_, cx| WhatsNewPage::new(None, listed, cx));
        cx.run_until_parked();
        for (text, opened) in [
            ("whats-new-text-0-0", None),
            ("whats-new-text-0-1", None),
            ("whats-new-text-0-2", Some("https://x.test")),
        ] {
            let text = cx.debug_bounds(text).unwrap();
            // One line of 13 px text; 16 px text would take 24.
            assert!(text.size.height < px(22.), "{text:?}");
            cx.simulate_click(text.origin + point(px(8.), px(8.)), Default::default());
            assert_eq!(cx.opened_url().as_deref(), opened);
        }
    }

    #[test]
    fn a_screen_reader_gets_plain_text() {
        let text = "**Bold** and `code`\n\n```json\n{ \"a\": [1](2 }\n```\n\n| Key | Does |\n\
            | --- | :-: |\n| A | B |\n\nSee [one](https://a.test) and [two](https://b.test).";
        assert_eq!(
            spoken(text),
            "Bold and code\n\n{ \"a\": [1](2 }\n\nKey, Does\nA, B\n\nSee one and two."
        );
    }

    #[gpui::test]
    async fn the_action_opens_one_page_in_the_front_project(cx: &mut TestAppContext) {
        let _app_state = cx.update(workspace::AppState::test);
        setup(cx);
        let fs = project::FakeFs::new(cx.executor());
        let project = project::Project::test(fs, [], cx).await;
        let (project_window, _) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        // Another window, as About, is in front.
        let about = cx.add_empty_window();
        about.update(|window, _| window.activate_window());
        about.run_until_parked();
        let windows = cx.windows().len();
        for _ in 0..2 {
            cx.update(|cx| cx.dispatch_action(&WhatsNew));
            cx.run_until_parked();
        }
        assert_eq!(cx.windows().len(), windows, "no new window");
        project_window.read_with(cx, |multi_workspace, cx| {
            let workspace = multi_workspace.workspace().read(cx);
            assert_eq!(workspace.items_of_type::<WhatsNewPage>(cx).count(), 1);
            assert!(
                workspace
                    .active_item(cx)
                    .is_some_and(|item| item.downcast::<WhatsNewPage>().is_some())
            );
        });
    }
}
