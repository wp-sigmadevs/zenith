//! The breadcrumb row above an editor: `folder › … › file › Class › method`, in the UI font.
//! Replaces the text renderer of upstream's `Breadcrumbs`; everything else stays theirs.

use editor::Editor;
use gpui::{AnyElement, App, ClipboardItem, Focusable as _, Font, Window};
use language::HighlightedText;
use settings::Settings as _;
use ui::{ButtonLike, KeyBinding, Tooltip, prelude::*};
use workspace::{ItemHandle, TabBarSettings};
use zenith_ui::tokens;

use crate::fit;

pub(crate) fn init(cx: &mut App) {
    cx.set_global(breadcrumbs::RenderBreadcrumbText(render));
}

/// One label per folder, the file and each symbol. Only a project path is split: the title of an
/// untitled file can hold a slash.
fn labels(segments: &[HighlightedText], is_path: bool) -> Vec<SharedString> {
    let mut labels = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let text = segment.text.replace('\n', " ");
        if index == 0 && is_path {
            // A file outside the project shows its full path.
            if text.starts_with('/') {
                labels.push("/".into());
            }
            let separator = |c| c == '/' || (cfg!(windows) && c == '\\');
            labels.extend(
                text.split(separator)
                    .filter(|part| !part.is_empty())
                    .map(|part| SharedString::from(part.to_string())),
            );
        } else {
            labels.push(text.into());
        }
    }
    labels
}

fn render(
    segments: Vec<HighlightedText>,
    font: Option<Font>,
    prefix: Option<AnyElement>,
    item: &dyn ItemHandle,
    multibuffer_header: bool,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let editor = item.act_as::<Editor>(cx);
    // Diff tabs name two files or carry a Git colour: they keep the stock text.
    let is_diff = editor.as_ref().is_some_and(|editor| {
        let buffer = editor.read(cx).buffer().read(cx);
        buffer.all_diff_hunks_expanded()
    });
    if multibuffer_header
        || is_diff
        || !cx.has_global::<workspace::IslandsActive>()
        || !TabBarSettings::get_global(cx).show
    {
        return editor::render_breadcrumb_text(
            segments,
            font,
            prefix,
            item,
            multibuffer_header,
            window,
            cx,
        );
    }

    let is_path = item.project_path(cx).is_some();
    let labels = labels(&segments, is_path);
    // shortcut: about 7 px per character at the default UI size; measure the labels if paths cut too early.
    let width = editor
        .as_ref()
        .and_then(|editor| editor.read(cx).last_bounds())
        .map_or(window.viewport_size().width, |bounds| bounds.size.width);
    let char_width = 7. * f32::from(window.rem_size()) / 16.;
    let budget = ((f32::from(width) - 24.) / char_width).max(0.) as usize;
    let lens: Vec<_> = labels.iter().map(|label| label.chars().count()).collect();

    let text = |text: SharedString| {
        div()
            .flex_none()
            .text_size(tokens::FS_SMALL)
            .text_color(Color::Muted.color(cx))
            .child(text)
    };
    let mut row = h_flex().gap(px(6.)).children(prefix);
    for (position, slot) in fit(&lens, budget).into_iter().enumerate() {
        if position > 0 {
            row = row.child(text("›".into()));
        }
        row = row.child(match slot {
            Some(index) => text(labels[index].clone()),
            None => text("…".into()).debug_selector(|| "zenith-crumbs-hidden".into()),
        });
    }

    let container = h_flex()
        .id("zenith-breadcrumbs")
        .debug_selector(|| "zenith-breadcrumbs".into())
        .flex_grow_1()
        .overflow_x_scroll();
    let Some(editor) = editor else {
        return container.child(row).into_any_element();
    };
    let focus_handle = editor.focus_handle(cx);
    let editor = editor.downgrade();
    container
        .child(
            ButtonLike::new("toggle outline view")
                .aria_label(format!("Breadcrumbs: {}", labels.join(", ")))
                .aria_description("Show symbol outline")
                .child(row)
                .tooltip(Tooltip::element(move |_, cx| {
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .gap_1()
                                .justify_between()
                                .child(Label::new("Show Symbol Outline"))
                                .child(KeyBinding::for_action_in(
                                    &zed_actions::outline::ToggleOutline,
                                    &focus_handle,
                                    cx,
                                )),
                        )
                        .when(is_path, |this| {
                            this.child(
                                h_flex()
                                    .pt_1()
                                    .border_t_1()
                                    .border_color(cx.theme().colors().border_variant)
                                    .child(Label::new("Right-Click to Copy Path")),
                            )
                        })
                        .into_any_element()
                }))
                .on_click({
                    let editor = editor.clone();
                    move |_, window, cx| {
                        if let Some((editor, callback)) = editor
                            .upgrade()
                            .zip(zed_actions::outline::TOGGLE_OUTLINE.get())
                        {
                            callback(editor.to_any_view(), window, cx);
                        }
                    }
                })
                .when(is_path, |this| {
                    this.on_right_click(move |_, _, cx| {
                        let path = editor
                            .update(cx, |editor, cx| editor.target_file_abs_path(cx))
                            .ok()
                            .flatten();
                        if let Some(path) = path.as_deref().and_then(|path| path.to_str()) {
                            cx.write_to_clipboard(ClipboardItem::new_string(path.to_string()));
                        }
                    })
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use breadcrumbs::Breadcrumbs;
    use gpui::VisualTestContext;
    use gpui::{Bounds, Entity, EventEmitter, Pixels, TestAppContext};
    use settings::SettingsStore;
    use workspace::{
        IslandsActive, OpenOptions, SplitDirection, ToolbarItemEvent, ToolbarItemLocation,
        ToolbarItemView, Workspace,
    };

    use super::*;
    use crate::tests::{setup, setup_with};

    fn segment(text: &str) -> HighlightedText {
        HighlightedText {
            text: text.to_string().into(),
            highlights: Vec::new(),
        }
    }

    #[test]
    fn crumb_labels_split_only_project_paths() {
        let path = [
            segment("includes/Core/Assets.php"),
            segment("class Assets"),
            segment("function a/b"),
        ];
        assert_eq!(
            labels(&path, true),
            [
                "includes",
                "Core",
                "Assets.php",
                "class Assets",
                "function a/b"
            ]
        );
        assert_eq!(labels(&[segment("a/b")], false), ["a/b"]);
        assert_eq!(
            labels(&[segment("/etc/hosts")], true),
            ["/", "etc", "hosts"]
        );
    }

    /// Opens a file with the breadcrumbs in its pane's toolbar and islands on.
    async fn open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<Editor> {
        cx.update(|window, cx| {
            cx.set_global(IslandsActive);
            workspace.update(cx, |workspace, cx| {
                let toolbar = workspace.active_pane().read(cx).toolbar().clone();
                let crumbs = cx.new(|_| Breadcrumbs::new());
                toolbar.update(cx, |toolbar, cx| toolbar.add_item(crumbs, window, cx));
            });
        });
        let editor = workspace
            .update_in(cx, |workspace, window, cx| {
                let path = PathBuf::from("/project/.github/workflows/unit-tests.yml");
                workspace.open_abs_path(path, OpenOptions::default(), window, cx)
            })
            .await
            .expect("file opens")
            .downcast::<Editor>()
            .expect("an editor");
        cx.run_until_parked();
        editor
    }

    fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.debug_bounds(selector)
    }

    /// 28 px at the default 16 px UI font; the test window's font is smaller.
    fn crumb_height(cx: &mut VisualTestContext) -> Pixels {
        cx.update(|window, _| window.rem_size() * (28. / 16.))
    }

    #[gpui::test]
    async fn row_is_28_px_by_default_and_follows_the_setting(cx: &mut TestAppContext) {
        let (_, workspace, cx) = setup(cx).await;
        open(&workspace, cx).await;
        let row = bounds("zenith-breadcrumb-row", cx).expect("row");
        assert_eq!(row.size.height, crumb_height(cx));

        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.editor.toolbar.get_or_insert_default().breadcrumbs = Some(false);
                });
            });
        });
        assert!(bounds("zenith-breadcrumb-row", cx).is_none());
    }

    #[gpui::test]
    async fn renderer_is_installed_with_the_nav_bar_off(cx: &mut TestAppContext) {
        let (_, workspace, cx) = setup_with(cx, false).await;
        open(&workspace, cx).await;
        assert!(bounds("zenith-breadcrumbs", cx).is_some());
    }

    struct Fake(ToolbarItemLocation);

    impl EventEmitter<ToolbarItemEvent> for Fake {}

    impl Render for Fake {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .debug_selector(|| "fake-item".into())
                .w(px(40.))
                .h(px(20.))
        }
    }

    impl ToolbarItemView for Fake {
        fn set_active_pane_item(
            &mut self,
            _: Option<&dyn ItemHandle>,
            _: &mut Window,
            _: &mut Context<Self>,
        ) -> ToolbarItemLocation {
            self.0
        }
    }

    fn add(
        location: ToolbarItemLocation,
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) {
        workspace.update_in(cx, |workspace, window, cx| {
            let toolbar = workspace.active_pane().read(cx).toolbar().clone();
            let item = cx.new(|_| Fake(location));
            toolbar.update(cx, |toolbar, cx| toolbar.add_item(item, window, cx));
        });
    }

    #[gpui::test]
    async fn secondary_items_sit_under_the_row_and_right_items_keep_the_stock_row(
        cx: &mut TestAppContext,
    ) {
        let (_, workspace, cx) = setup(cx).await;
        open(&workspace, cx).await;
        add(ToolbarItemLocation::Secondary, &workspace, cx);
        let row = bounds("zenith-breadcrumb-row", cx).expect("row");
        let item = bounds("fake-item", cx).expect("the item below");
        assert_eq!(row.size.height, crumb_height(cx));
        assert!(item.top() > row.bottom(), "{item:?} under {row:?}");

        add(ToolbarItemLocation::PrimaryRight, &workspace, cx);
        assert!(bounds("zenith-breadcrumb-row", cx).is_none());
    }

    #[gpui::test]
    async fn long_path_is_cut_in_a_narrow_pane(cx: &mut TestAppContext) {
        let (_, workspace, cx) = setup(cx).await;
        open(&workspace, cx).await;
        assert!(bounds("zenith-breadcrumbs", cx).is_some());
        assert!(bounds("zenith-crumbs-hidden", cx).is_none(), "all fits");
        // The window stays wide: only the editor's own width can cut the path.
        workspace.update_in(cx, |workspace, window, cx| {
            let pane = workspace.active_pane().clone();
            for _ in 0..7 {
                workspace.split_pane(pane.clone(), SplitDirection::Right, window, cx);
            }
        });
        // The editor's width is known one frame later.
        bounds("zenith-crumbs-hidden", cx);
        assert!(bounds("zenith-crumbs-hidden", cx).is_some());
    }

    #[gpui::test]
    async fn a_larger_ui_font_cuts_the_path_sooner(cx: &mut TestAppContext) {
        let (_, workspace, cx) = setup(cx).await;
        open(&workspace, cx).await;
        cx.simulate_resize(gpui::size(px(400.), px(600.)));
        bounds("zenith-crumbs-hidden", cx);
        assert!(bounds("zenith-crumbs-hidden", cx).is_none(), "all fits");
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.theme.ui_font_size = Some(24.0.into());
                });
            });
        });
        bounds("zenith-crumbs-hidden", cx);
        assert!(bounds("zenith-crumbs-hidden", cx).is_some());
    }

    #[gpui::test]
    async fn diff_tabs_keep_the_stock_text(cx: &mut TestAppContext) {
        let (_, workspace, cx) = setup(cx).await;
        let editor = open(&workspace, cx).await;
        assert!(bounds("zenith-breadcrumbs", cx).is_some());
        editor.update(cx, |editor, cx| {
            // What every diff view does to its buffer.
            editor
                .buffer()
                .update(cx, |buffer, cx| buffer.set_all_diff_hunks_expanded(cx));
        });
        assert!(bounds("zenith-breadcrumbs", cx).is_none());
    }

    #[gpui::test]
    async fn stock_row_without_islands(cx: &mut TestAppContext) {
        let (_, workspace, cx) = setup(cx).await;
        open(&workspace, cx).await;
        cx.update(|_, cx| cx.remove_global::<IslandsActive>());
        assert!(bounds("zenith-breadcrumb-row", cx).is_none());
        assert!(bounds("zenith-breadcrumbs", cx).is_none());
    }
}
