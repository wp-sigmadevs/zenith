//! Tool window rails: a slim icon strip down each side of the window, as in
//! PhpStorm. The left rail holds the left dock's panels at the top and the bottom
//! dock's at the foot; the right rail holds the right dock's panels. They reuse
//! the status bar's panel buttons, which then stop drawing there.

mod tab_bar_end;

pub use tab_bar_end::{
    draws_tab_bar_end, quick_actions_tab_bar_end, tab_bar_end, tab_bar_end_hiding_split,
};

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, IntoElement, Render, Window};
use settings::{RegisterSetting, Settings, SettingsContent, SettingsStore};
use theme::ActiveTheme as _;
use ui::{ContextMenu, IconButton, PopoverMenu, Tooltip, prelude::*};
use workspace::{
    IslandsActive, Workspace,
    dock::{
        Dock, DockPosition, DraggedPanelButton, PanelButtons, RailLabels, RailsActive,
        zenith_panel_title,
    },
};

/// `zenith.rails.enabled` and `zenith.ui.islands`: read once at init, so a change takes
/// effect after a restart.
#[derive(Clone, Copy, RegisterSetting)]
pub struct RailsSettings {
    pub enabled: bool,
    pub islands: bool,
    /// `zenith.rails.labels`; unlike the other two it applies live.
    pub labels: bool,
}

impl Settings for RailsSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let zenith = content.zenith.as_ref();
        Self {
            enabled: zenith
                .and_then(|zenith| zenith.rails.as_ref()?.enabled)
                .unwrap_or(true),
            islands: zenith
                .and_then(|zenith| zenith.ui.as_ref()?.islands)
                .unwrap_or(true),
            labels: zenith
                .and_then(|zenith| zenith.rails.as_ref()?.labels)
                .unwrap_or(false),
        }
    }
}

pub fn init(cx: &mut App) {
    let settings = *RailsSettings::get_global(cx);
    cx.set_global(RailLabels(settings.labels));
    // The panel buttons already repaint on a settings change; this only keeps the flag current.
    cx.observe_global::<SettingsStore>(|cx| {
        let labels = RailsSettings::get_global(cx).labels;
        if cx.global::<RailLabels>().0 != labels {
            cx.set_global(RailLabels(labels));
        }
    })
    .detach();
    if settings.islands {
        cx.set_global(IslandsActive);
        cx.set_global(ui::TallTabs);
    }
    if !settings.enabled {
        return;
    }
    cx.set_global(RailsActive);
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else {
            return;
        };
        let buttons = |position, workspace: &Workspace, cx: &mut Context<Workspace>| {
            let dock = workspace.dock_at_position(position).clone();
            cx.new(|cx| PanelButtons::new(dock, cx).vertical())
        };
        let left_docks = vec![
            workspace.dock_at_position(DockPosition::Left).clone(),
            workspace.dock_at_position(DockPosition::Bottom).clone(),
        ];
        let left_top = buttons(DockPosition::Left, workspace, cx);
        let left_foot = Some(buttons(DockPosition::Bottom, workspace, cx));
        let left = cx.new(|cx| {
            for dock in &left_docks {
                cx.observe(dock, |_, _, cx| cx.notify()).detach();
            }
            Rail {
                side: DockPosition::Left,
                top: left_top,
                foot: left_foot,
                docks: left_docks,
            }
        });
        let right_docks = vec![workspace.dock_at_position(DockPosition::Right).clone()];
        let right_top = buttons(DockPosition::Right, workspace, cx);
        let right = cx.new(|cx| {
            for dock in &right_docks {
                cx.observe(dock, |_, _, cx| cx.notify()).detach();
            }
            Rail {
                side: DockPosition::Right,
                top: right_top,
                foot: None,
                docks: right_docks,
            }
        });
        workspace.set_rails(left.into(), right.into(), cx);
        for pane in workspace.panes() {
            tab_bar_end::install(pane, cx);
        }
        cx.subscribe_in(&cx.entity(), window, |_, _, event, _, cx| {
            if let workspace::Event::PaneAdded(pane) = event {
                tab_bar_end::install(pane, cx);
            }
        })
        .detach();
    })
    .detach();
}

struct Rail {
    side: DockPosition,
    top: Entity<PanelButtons>,
    foot: Option<Entity<PanelButtons>>,
    docks: Vec<Entity<Dock>>,
}

impl Render for Rail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        let left = self.side == DockPosition::Left;
        let overflow = overflow_button(&self.docks, window, cx);
        let el = v_flex()
            .debug_selector(move || {
                if left {
                    "zenith-left-rail".into()
                } else {
                    "zenith-right-rail".into()
                }
            })
            .h_full()
            .w(workspace::dock::rail_width(cx))
            .flex_none()
            // Board: rails sit on the window background, no border; 2 px top, 6 px bottom.
            .pt(px(2.))
            .pb(px(6.))
            .items_center()
            .justify_between()
            .bg(colors.title_bar_background)
            .child(drop_zone(
                self.side,
                "top",
                true,
                self.top.clone().into_any_element(),
                cx,
            ));
        if left {
            el.child(
                v_flex()
                    .items_center()
                    .gap_1()
                    .child(drop_zone(
                        DockPosition::Bottom,
                        "foot",
                        false,
                        v_flex()
                            .items_center()
                            .gap_1()
                            .children(self.foot.clone())
                            .into_any_element(),
                        cx,
                    ))
                    .children(overflow),
            )
        } else {
            el.children(overflow)
        }
    }
}

fn overflow_button(docks: &[Entity<Dock>], window: &Window, cx: &App) -> Option<AnyElement> {
    let hidden: Rc<Vec<(SharedString, Box<dyn gpui::Action>)>> = Rc::new(
        docks
            .iter()
            .flat_map(|dock| dock.read(cx).zenith_panels().cloned().collect::<Vec<_>>())
            .filter(|panel| panel.enabled(cx) && panel.icon(window, cx).is_none())
            .map(|panel| {
                let name = zenith_panel_title(panel.persistent_name())
                    .map(SharedString::from)
                    .unwrap_or_else(|| panel.persistent_name().into());
                (name, panel.toggle_action(window, cx))
            })
            .collect(),
    );
    if hidden.is_empty() {
        return None;
    }
    Some(
        div()
            .debug_selector(|| "zenith-rail-overflow".into())
            .child(
                PopoverMenu::new("zenith-rail-overflow")
                    .trigger_with_tooltip(
                        IconButton::new("zenith-rail-overflow-button", IconName::Ellipsis)
                            .icon_size(IconSize::Small)
                            .size(ButtonSize::Medium)
                            .width(px(30.))
                            .tab_index(0isize)
                            .aria_label("More tool windows"),
                        Tooltip::text("More Tool Windows"),
                    )
                    .menu(move |window, cx| {
                        let hidden = hidden.clone();
                        Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                            for (name, action) in hidden.iter() {
                                menu = menu.action(name.clone(), action.boxed_clone());
                            }
                            menu
                        }))
                    }),
            )
            .into_any_element(),
    )
}

/// A stretch of rail that takes a dragged tool-window button and docks its panel at
/// `position`, as PhpStorm moves tool windows between its bars.
fn drop_zone(
    position: DockPosition,
    id: &'static str,
    grow: bool,
    child: AnyElement,
    cx: &App,
) -> impl IntoElement {
    let hint = cx.theme().colors().drop_target_background;
    v_flex()
        .id(SharedString::from(format!("zenith-drop-{position:?}-{id}")))
        .items_center()
        .w_full()
        .when(grow, |this| this.flex_1())
        .drag_over::<DraggedPanelButton>(move |style, _, _, _| style.bg(hint))
        .on_drop(move |dragged: &DraggedPanelButton, window, cx| {
            if dragged.panel.position_is_valid(position, cx) {
                dragged.panel.set_position(position, window, cx);
            }
        })
        .child(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Pixels, TestAppContext};
    use project::Project;
    use std::{cell::Cell, rc::Rc};
    use workspace::{AppState, MultiWorkspace};

    async fn open_window(cx: &mut TestAppContext, with_rails: bool) -> gpui::VisualTestContext {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            AppState::set_global(app_state.clone(), cx);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            workspace::init(app_state.clone(), cx);
            editor::init(cx);
            if with_rails {
                init(cx);
            }
            app_state
        });
        let project = Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        // An empty pane draws no tab bar.
        multi.update_in(cx, |multi, window, cx| {
            multi.workspace().update(cx, |workspace, cx| {
                let item = cx.new(workspace::item::test::TestItem::new);
                workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
            })
        });
        cx.run_until_parked();
        cx.clone()
    }

    #[gpui::test]
    async fn test_rails_flank_the_workspace(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        let left = cx
            .debug_bounds("zenith-left-rail")
            .expect("left rail is drawn");
        let right = cx
            .debug_bounds("zenith-right-rail")
            .expect("right rail is drawn");
        // Labels are off by default: the icon-only 40 px width (owner 2026-12-08).
        assert_eq!(left.size.width, workspace::dock::RAIL_WIDTH_ICONS);
        assert_eq!(left.size.width, px(40.));
        assert_eq!(right.size.width, workspace::dock::RAIL_WIDTH_ICONS);
        assert!(left.right() <= right.left());
        assert!(cx.debug_bounds("zenith-center-island").is_some());
    }

    fn set_zenith_settings(cx: &mut TestAppContext, zenith: settings::ZenithSettingsContent) {
        cx.update(|cx| {
            let mut store = settings::SettingsStore::test(cx);
            store.update_user_settings(cx, |content| content.zenith = Some(zenith));
            cx.set_global(store);
        });
    }

    #[gpui::test]
    async fn test_rails_setting_off_draws_no_rails(cx: &mut TestAppContext) {
        set_zenith_settings(
            cx,
            settings::ZenithSettingsContent {
                rails: Some(settings::ZenithRailsSettingsContent {
                    enabled: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let cx = &mut open_window(cx, true).await;
        assert!(cx.debug_bounds("zenith-left-rail").is_none());
        assert!(cx.debug_bounds("zenith-right-rail").is_none());
        cx.update(|_, cx| {
            assert!(!cx.has_global::<RailsActive>());
            assert!(
                cx.has_global::<IslandsActive>(),
                "islands are their own setting"
            );
            assert!(cx.has_global::<ui::TallTabs>());
        });
    }

    /// A rail with one panel that has an icon, so it draws a button.
    async fn open_with_panel(
        cx: &mut TestAppContext,
        labels: Option<bool>,
    ) -> gpui::VisualTestContext {
        set_zenith_settings(
            cx,
            settings::ZenithSettingsContent {
                rails: Some(settings::ZenithRailsSettingsContent {
                    labels,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let mut cx = open_window(cx, true).await;
        add_icon_panel(&mut cx);
        cx
    }

    fn add_icon_panel(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let ws = multi.read(cx).workspace().clone();
            ws.update(cx, |workspace, cx| {
                let panel = cx.new(|cx| {
                    let mut panel =
                        workspace::dock::test::TestPanel::new(DockPosition::Left, 100, cx);
                    panel.icon = Some(IconName::FileTree);
                    panel
                });
                workspace.add_panel(panel, window, cx);
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn toggle_left_dock(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let ws = multi.read(cx).workspace().clone();
            ws.update(cx, |workspace, cx| {
                workspace.toggle_dock(DockPosition::Left, window, cx)
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The wash quad the open tool window's rail item paints. A test app has no asset source, so
    /// no icon sprite is painted: the icon's colour is checked on its colour function, in
    /// `test_rail_wash_differs_from_the_rail_in_light_and_dark`.
    fn painted_wash(cx: &mut gpui::VisualTestContext) -> Option<gpui::Hsla> {
        let item = cx.debug_bounds("zenith-rail-selected-TestPanel")?;
        cx.update(|window, _| {
            let scale = window.scale_factor();
            let inside = |bounds: gpui::Bounds<gpui::ScaledPixels>| {
                let origin = bounds.origin.map(|p| gpui::px(p.0 / scale));
                item.contains(&origin)
            };
            window
                .painted_quads()
                .into_iter()
                .find(|quad| {
                    let b = quad.bounds;
                    (b.size.width.0 / scale - f32::from(item.size.width)).abs() < 1.
                        && (b.size.height.0 / scale - f32::from(item.size.height)).abs() < 1.
                        && inside(b)
                })?
                .background
                .as_solid()
        })
    }

    /// The open tool window's rail item paints the theme's selection wash; closed, nothing of
    /// the kind is drawn.
    #[gpui::test]
    async fn test_the_open_tool_windows_rail_item_paints_a_wash(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(true)).await;
        cx.update(|window, cx| {
            let theme = theme::ThemeRegistry::global(cx).get("One Light").unwrap();
            theme::GlobalTheme::update_theme(cx, theme);
            window.refresh();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        if painted_wash(cx).is_none() {
            toggle_left_dock(cx);
        }
        let rail = cx.debug_bounds("zenith-left-rail").expect("left rail");
        let item = cx
            .debug_bounds("zenith-rail-selected-TestPanel")
            .expect("open dock: item has a wash");
        assert!(rail.contains(&item.origin) && item.right() <= rail.right());
        let wash = painted_wash(cx).expect("wash quad is painted");
        cx.update(|_, cx| assert_eq!(wash, workspace::dock::zenith_rail_selected_bg(cx)));
        toggle_left_dock(cx);
        assert!(cx.debug_bounds("zenith-rail-selected-TestPanel").is_none());
        assert!(painted_wash(cx).is_none(), "closed dock: no wash");
    }

    /// Hovering a closed item fills the whole item (icon and label, the open item's pill box) with
    /// the hover fill, not just the icon button (owner screenshot 2026-12-05).
    #[gpui::test]
    async fn test_hovering_a_closed_rail_item_fills_the_whole_pill(cx: &mut TestAppContext) {
        hover_fills_the_pill(cx, true).await;
    }

    /// The shipped default look: icons only.
    #[gpui::test]
    async fn test_hovering_a_closed_icon_only_rail_item_fills_the_whole_pill(
        cx: &mut TestAppContext,
    ) {
        hover_fills_the_pill(cx, false).await;
    }

    async fn hover_fills_the_pill(cx: &mut TestAppContext, labels: bool) {
        let cx = &mut open_with_panel(cx, Some(labels)).await;
        if cx.debug_bounds("zenith-rail-selected-TestPanel").is_some() {
            toggle_left_dock(cx);
        }
        let item = cx
            .debug_bounds("zenith-rail-item-TestPanel")
            .expect("closed item has the pill box");
        let label = cx.debug_bounds("zenith-rail-label-TestPanel");
        assert_eq!(label.is_some(), labels);
        let hover = cx.update(|_, cx| workspace::dock::zenith_rail_hover_fill(cx));
        // Pointer on the icon, then on the label (when drawn): the pill is filled either way.
        for point in [
            Some(gpui::point(item.center().x, item.top() + px(10.))),
            label.map(|l| l.center()),
        ]
        .into_iter()
        .flatten()
        {
            cx.simulate_mouse_move(point, None, gpui::Modifiers::none());
            cx.update(|window, _| window.refresh());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let filled = cx.update(|window, _| {
                let scale = window.scale_factor();
                window.painted_quads().into_iter().any(|quad| {
                    quad.background.as_solid() == Some(hover)
                        && (quad.bounds.size.width.0 / scale - f32::from(item.size.width)).abs()
                            < 1.
                        && (quad.bounds.size.height.0 / scale - f32::from(item.size.height)).abs()
                            < 1.
                })
            });
            assert!(filled, "hover at {point:?} leaves the pill unfilled");
        }
    }

    /// The open item's wash contains its icon and label with padding, in light and dark, at
    /// the real rail width; hovering the item adds no second layer (the button's own hover
    /// fill); and opening the dock moves nothing else (the label keeps its place).
    #[gpui::test]
    async fn test_the_open_items_wash_contains_icon_and_label(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(true)).await;
        let label_id = "zenith-rail-label-TestPanel";
        let item_id = "zenith-rail-selected-TestPanel";
        // Closed first: where the label sits without a wash.
        if cx.debug_bounds(item_id).is_some() {
            toggle_left_dock(cx);
        }
        let closed_label = cx.debug_bounds(label_id).expect("label");
        toggle_left_dock(cx);
        for name in ["One Light", "Zenith Dark"] {
            cx.update(|window, cx| {
                let theme = theme::ThemeRegistry::global(cx).get(name).unwrap();
                theme::GlobalTheme::update_theme(cx, theme);
                window.refresh();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let rail = cx.debug_bounds("zenith-left-rail").expect("left rail");
            assert_eq!(rail.size.width, workspace::RAIL_WIDTH, "{name}");
            let item = cx.debug_bounds(item_id).expect("open: wash");
            let label = cx.debug_bounds(label_id).expect("label");
            let within = |outer: &gpui::Bounds<Pixels>, inner: &gpui::Bounds<Pixels>| {
                inner.left() >= outer.left()
                    && inner.top() >= outer.top()
                    && inner.right() <= outer.right()
                    && inner.bottom() <= outer.bottom()
            };
            assert!(within(&item, &label), "{name}: label outside the wash");
            // The wash is inside the rail, and the label has room above and below.
            assert!(within(&rail, &item), "{name}: wash leaves the rail");
            assert!(
                item.size.width >= workspace::RAIL_WIDTH - px(4.) - px(0.5),
                "{name}"
            );
            assert!(
                label.bottom() + px(3.) <= item.bottom(),
                "{name}: label is tight"
            );
            assert_eq!(label.center(), closed_label.center(), "{name}: label moved");
            // The icon button sits inside the wash, with padding to its top.
            let icon = cx.debug_bounds("ICON-FileTree").expect("icon button");
            let hover = cx.update(|_, cx| workspace::dock::zenith_rail_hover_fill(cx));
            assert!(within(&item, &icon), "{name}: icon outside the wash");
            assert!(icon.top() >= item.top() + px(2.), "{name}: icon is tight");
            // Pointer on the icon: no quad inside the wash paints the button's hover fill.
            cx.simulate_mouse_move(icon.center(), None, gpui::Modifiers::none());
            cx.update(|window, _| window.refresh());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let doubled = cx.update(|window, _| {
                let scale = window.scale_factor();
                window.painted_quads().into_iter().any(|quad| {
                    let origin = quad.bounds.origin.map(|p| gpui::px(p.0 / scale));
                    item.contains(&origin) && quad.background.as_solid() == Some(hover)
                })
            });
            assert!(!doubled, "{name}: hover paints a second layer");
            cx.simulate_mouse_move(
                gpui::point(px(500.), px(500.)),
                None,
                gpui::Modifiers::none(),
            );
        }

        // Keyboard focus on the open item's button still draws the focus border.
        cx.simulate_keystrokes("shift");
        let focus_border = cx.update(|_, cx| cx.theme().colors().border_focused);
        let item = cx.debug_bounds(item_id).expect("open: wash");
        let mut focused = false;
        for _ in 0..12 {
            cx.update(|window, cx| window.focus_next(cx));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            focused = cx.update(|window, _| {
                let scale = window.scale_factor();
                window.painted_quads().into_iter().any(|quad| {
                    let origin = quad.bounds.origin.map(|p| gpui::px(p.0 / scale));
                    item.contains(&origin)
                        && quad.border_color == focus_border
                        && quad.border_widths.top.0 > 0.
                })
            });
            if focused {
                break;
            }
        }
        assert!(focused, "the open item shows no keyboard focus border");
    }

    /// In One Light and Zenith Dark the wash is a real colour, not the rail's own.
    #[gpui::test]
    async fn test_rail_wash_differs_from_the_rail_in_light_and_dark(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            for name in ["One Light", "Zenith Dark"] {
                let theme = theme::ThemeRegistry::global(cx).get(name).unwrap();
                theme::GlobalTheme::update_theme(cx, theme);
                let wash = workspace::dock::zenith_rail_selected_bg(cx);
                let rail = cx.theme().colors().title_bar_background;
                assert!(wash.a > 0., "{name}: wash is transparent");
                assert_ne!(wash, rail, "{name}: wash equals the rail");
                // The open item's icon reads on the wash (3:1, WCAG 1.4.11).
                let icon = workspace::dock::zenith_rail_selected_icon(cx);
                let ratio =
                    zenith_ui::tokens::contrast(icon, zenith_ui::tokens::composite(wash, rail));
                assert!(ratio >= 3., "{name}: icon on wash is {ratio:.2}:1");
                if name == "One Light" {
                    let accent = cx.theme().colors().text_accent;
                    assert_ne!(icon, accent, "darkened in a light theme");
                }
            }
        });
    }

    #[gpui::test]
    async fn test_rail_buttons_show_labels(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(true)).await;
        let rail = cx.debug_bounds("zenith-left-rail").expect("left rail");
        let label = cx
            .debug_bounds("zenith-rail-label-TestPanel")
            .expect("labels are on when the setting is on");
        assert!(rail.contains(&label.origin) && label.right() <= rail.right());
        assert_eq!(rail.size.width, px(60.));
    }

    /// Owner 2026-12-07: icons only until the setting is turned on. Fails if either the shipped
    /// `default.json` or the code fallback goes back to labels on.
    #[gpui::test]
    async fn test_rail_labels_are_off_by_default(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::new(cx, &settings::default_settings());
            cx.set_global(store);
            assert!(!RailsSettings::get_global(cx).labels, "default.json");
            let none = settings::SettingsContent::default();
            assert!(!RailsSettings::from_settings(&none).labels, "code fallback");
        });
        let cx = &mut open_with_panel(cx, None).await;
        assert!(cx.debug_bounds("zenith-left-rail").is_some());
        assert!(cx.debug_bounds("zenith-rail-label-TestPanel").is_none());
    }

    #[gpui::test]
    async fn test_rail_labels_off_narrow_the_rail(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(false)).await;
        assert!(cx.debug_bounds("zenith-rail-label-TestPanel").is_none());
        let rail = cx.debug_bounds("zenith-left-rail").expect("left rail");
        // Owner 2026-12-08: was 60; icons only is the board's 40 px.
        assert_eq!(rail.size.width, px(40.));
    }

    #[gpui::test]
    async fn test_rail_labels_follow_the_setting_live(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, None).await;
        assert!(cx.debug_bounds("zenith-rail-label-TestPanel").is_none());
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .rails
                        .get_or_insert_default()
                        .labels = Some(true);
                });
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-rail-label-TestPanel").is_some());
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .rails
                        .get_or_insert_default()
                        .labels = Some(false);
                });
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-rail-label-TestPanel").is_none());
    }

    fn set_labels(cx: &mut gpui::VisualTestContext, labels: bool) {
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .rails
                        .get_or_insert_default()
                        .labels = Some(labels);
                });
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Both rails, both pills of each, and the centre island all agree with `rail`: the rails
    /// are `rail` wide, every pill is the rail less 4 px, and the workspace's inset (the centre
    /// island's offset from the rail) is the same whatever the width.
    fn assert_rails_are(cx: &mut gpui::VisualTestContext, rail: Pixels, when: &str) {
        let left = cx.debug_bounds("zenith-left-rail").expect("left rail");
        let right = cx.debug_bounds("zenith-right-rail").expect("right rail");
        assert_eq!(left.size.width, rail, "{when}: left rail");
        assert_eq!(right.size.width, rail, "{when}: right rail");
        for name in ["LeftOne", "LeftTwo", "RightOne", "RightTwo"] {
            assert_eq!(pill(cx, name).size.width, rail - px(4.), "{when}: {name}");
        }
        let island = cx.debug_bounds("zenith-center-island").expect("island");
        assert!(island.left() >= left.right(), "{when}: under the left rail");
        assert!(
            island.right() <= right.left(),
            "{when}: under the right rail"
        );
        // An open left dock sits between the rail and the island: only a closed one is measured.
        let left_open = cx.debug_bounds("zenith-rail-selected-LeftOne").is_some()
            || cx.debug_bounds("zenith-rail-selected-LeftTwo").is_some();
        assert!(
            left_open || island.left() - left.right() < px(12.),
            "{when}: island sits {:?} from the left rail",
            island.left() - left.right()
        );
        assert!(
            right.left() - island.right() < px(12.),
            "{when}: island sits {:?} from the right rail",
            right.left() - island.right()
        );
    }

    /// Owner 2026-12-08: no names, no wasted width: every rail is the board's 40 px.
    #[gpui::test]
    async fn test_icon_only_rails_are_40_px_on_every_side(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(false)).await;
        add_rail_pairs(cx);
        assert_rails_are(cx, px(40.), "labels off");
    }

    #[gpui::test]
    async fn test_labelled_rails_are_60_px_on_every_side(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(true)).await;
        add_rail_pairs(cx);
        assert_rails_are(cx, px(60.), "labels on");
    }

    /// An already open window follows the setting both ways, with a tool window open or not.
    #[gpui::test]
    async fn test_rail_width_follows_the_setting_live(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(false)).await;
        add_rail_pairs(cx);
        assert_rails_are(cx, px(40.), "start");
        set_labels(cx, true);
        assert_rails_are(cx, px(60.), "on");
        toggle_left_dock(cx);
        assert_rails_are(cx, px(60.), "on, dock open");
        set_labels(cx, false);
        assert_rails_are(cx, px(40.), "off again, dock open");
        toggle_left_dock(cx);
        assert_rails_are(cx, px(40.), "off again");
    }

    #[gpui::test]
    async fn test_click_on_a_rail_label_toggles_its_panel(cx: &mut TestAppContext) {
        let cx = &mut open_with_panel(cx, Some(true)).await;
        let toggled = Rc::new(Cell::new(0));
        cx.update(|_, cx| {
            let toggled = toggled.clone();
            cx.on_action(move |_: &workspace::dock::test::ToggleTestPanel, _| {
                toggled.set(toggled.get() + 1)
            });
        });
        let label = cx
            .debug_bounds("zenith-rail-label-TestPanel")
            .expect("label");
        cx.simulate_click(label.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(toggled.get(), 1, "the label is part of the button");
        // The icon's own handler stops the click, so the column does not fire it twice.
        let icon_y = label.top() - px(8.);
        cx.simulate_click(
            gpui::point(label.center().x, icon_y),
            gpui::Modifiers::none(),
        );
        cx.run_until_parked();
        assert_eq!(toggled.get(), 2);
    }

    /// The pill's own quad is the only fill under the pointer: no icon-sized tile (the icon
    /// button's hover, pressed or selected background) sits inside the item (owner screenshot
    /// 2026-12-05: pressing an item painted a grey tile behind just the icon).
    fn assert_no_tile_in(cx: &mut gpui::VisualTestContext, id: &'static str, when: &str) {
        let item = cx.debug_bounds(id).expect("item");
        let tiles = cx.update(|window, _| {
            let scale = window.scale_factor();
            window
                .painted_quads()
                .into_iter()
                .filter(|quad| {
                    let origin = quad.bounds.origin.map(|p| gpui::px(p.0 / scale));
                    let width = quad.bounds.size.width.0 / scale;
                    item.contains(&origin)
                        && quad.background.as_solid().is_some_and(|c| c.a > 0.)
                        && (width - f32::from(item.size.width)).abs() >= 1.
                })
                .count()
        });
        assert_eq!(tiles, 0, "{id} {when}: a tile is painted behind the icon");
    }

    /// Pressing (mouse down, held) the icon of a closed or an open item paints the pill only.
    #[gpui::test]
    async fn test_pressing_a_rail_item_paints_no_tile_behind_the_icon(cx: &mut TestAppContext) {
        press_paints_no_tile(cx, true).await;
    }

    #[gpui::test]
    async fn test_pressing_an_icon_only_rail_item_paints_no_tile_behind_the_icon(
        cx: &mut TestAppContext,
    ) {
        press_paints_no_tile(cx, false).await;
    }

    async fn press_paints_no_tile(cx: &mut TestAppContext, labels: bool) {
        let cx = &mut open_with_panel(cx, Some(labels)).await;
        for open in [false, true] {
            let id = if open {
                "zenith-rail-selected-TestPanel"
            } else {
                "zenith-rail-item-TestPanel"
            };
            if cx.debug_bounds(id).is_none() {
                toggle_left_dock(cx);
            }
            let item = cx.debug_bounds(id).expect("item");
            let icon = gpui::point(item.center().x, item.top() + px(10.));
            cx.simulate_mouse_move(icon, None, gpui::Modifiers::none());
            cx.simulate_mouse_down(icon, gpui::MouseButton::Left, gpui::Modifiers::none());
            cx.update(|window, _| window.refresh());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert_no_tile_in(cx, id, "pressed");
            // Released away from the item: no click, so the dock keeps its state.
            let away = gpui::point(px(500.), px(500.));
            cx.simulate_mouse_move(away, None, gpui::Modifiers::none());
            cx.simulate_mouse_up(away, gpui::MouseButton::Left, gpui::Modifiers::none());
            cx.update(|window, _| window.refresh());
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert_no_tile_in(cx, id, "at rest");
        }
    }

    macro_rules! rail_panel {
        ($name:ident, $position:expr, $priority:expr) => {
            struct $name(gpui::FocusHandle);
            impl gpui::EventEmitter<workspace::dock::PanelEvent> for $name {}
            impl Render for $name {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    gpui::div()
                }
            }
            impl gpui::Focusable for $name {
                fn focus_handle(&self, _: &App) -> gpui::FocusHandle {
                    self.0.clone()
                }
            }
            impl workspace::dock::Panel for $name {
                fn persistent_name() -> &'static str {
                    stringify!($name)
                }
                fn panel_key() -> &'static str {
                    stringify!($name)
                }
                fn position(&self, _: &Window, _: &App) -> DockPosition {
                    $position
                }
                fn position_is_valid(&self, position: DockPosition) -> bool {
                    position == $position
                }
                fn set_position(&mut self, _: DockPosition, _: &mut Window, _: &mut Context<Self>) {
                }
                fn default_size(&self, _: &Window, _: &App) -> Pixels {
                    px(100.)
                }
                fn icon(&self, _: &Window, _: &App) -> Option<IconName> {
                    Some(IconName::FileTree)
                }
                fn icon_tooltip(&self, _: &Window, _: &App) -> Option<&'static str> {
                    Some(stringify!($name))
                }
                fn toggle_action(&self) -> Box<dyn gpui::Action> {
                    Box::new(gpui::NoAction)
                }
                fn activation_priority(&self) -> u32 {
                    $priority
                }
            }
        };
    }

    rail_panel!(LeftOne, DockPosition::Left, 10);
    rail_panel!(LeftTwo, DockPosition::Left, 20);
    rail_panel!(RightOne, DockPosition::Right, 10);
    rail_panel!(RightTwo, DockPosition::Right, 20);

    /// Two tool windows on each side.
    fn add_rail_pairs(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let ws = multi.read(cx).workspace().clone();
            ws.update(cx, |workspace, cx| {
                workspace.add_panel(cx.new(|cx| LeftOne(cx.focus_handle())), window, cx);
                workspace.add_panel(cx.new(|cx| LeftTwo(cx.focus_handle())), window, cx);
                workspace.add_panel(cx.new(|cx| RightOne(cx.focus_handle())), window, cx);
                workspace.add_panel(cx.new(|cx| RightTwo(cx.focus_handle())), window, cx);
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The pill of a rail item, open or closed.
    fn pill(cx: &mut gpui::VisualTestContext, name: &str) -> gpui::Bounds<Pixels> {
        let open: &'static str = Box::leak(format!("zenith-rail-selected-{name}").into_boxed_str());
        let closed: &'static str = Box::leak(format!("zenith-rail-item-{name}").into_boxed_str());
        cx.debug_bounds(open)
            .or_else(|| cx.debug_bounds(closed))
            .unwrap_or_else(|| panic!("no pill for {name}"))
    }

    /// Neighbouring pills on a rail end the board's 4 px apart (owner screenshot 2026-12-05:
    /// the open Project pill and the hovered Git pill touched), whether closed or open, left and
    /// right; the pills keep the rail's width less 2 px a side.
    #[gpui::test]
    async fn test_rail_pills_do_not_touch(cx: &mut TestAppContext) {
        pills_do_not_touch(cx, true).await;
    }

    #[gpui::test]
    async fn test_icon_only_rail_pills_do_not_touch(cx: &mut TestAppContext) {
        pills_do_not_touch(cx, false).await;
    }

    async fn pills_do_not_touch(cx: &mut TestAppContext, labels: bool) {
        let cx = &mut open_with_panel(cx, Some(labels)).await;
        add_rail_pairs(cx);
        assert_eq!(
            cx.debug_bounds("zenith-rail-label-LeftOne").is_some(),
            labels
        );
        for open in [false, true] {
            if open {
                cx.update(|window, cx| {
                    let multi = window.root::<MultiWorkspace>().flatten().unwrap();
                    let ws = multi.read(cx).workspace().clone();
                    ws.update(cx, |workspace, cx| {
                        workspace.toggle_dock(DockPosition::Left, window, cx);
                        workspace.toggle_dock(DockPosition::Right, window, cx);
                    });
                });
                cx.update(|window, cx| window.draw(cx).clear(cx));
            }
            for (first, second) in [("LeftOne", "LeftTwo"), ("RightOne", "RightTwo")] {
                let (a, b) = (pill(cx, first), pill(cx, second));
                let rail = cx.update(|_, cx| workspace::dock::rail_width(cx));
                assert_eq!(rail, if labels { px(60.) } else { px(40.) });
                assert_eq!(a.size.width, rail - px(4.), "{first}");
                let gap = f32::from(b.top() - a.bottom());
                assert!(
                    (gap - 4.).abs() < 0.5,
                    "open={open}: {first} to {second} are {gap} px apart, not 4"
                );
            }
        }
    }

    #[test]
    fn test_every_built_in_rail_label_fits_the_rail() {
        use workspace::dock::{ZENITH_RAIL_LABEL_MAX, zenith_rail_text};
        // The icon tooltip of every panel in the tree, with its persistent name where upstream
        // gives the panel a title of its own.
        let panels = [
            ("AgentPanel", "Agent Panel"),
            ("CollabPanel", "Collab Panel"),
            ("DebugPanel", "Debug Panel"),
            ("GitPanel", "Git Panel"),
            ("Outline Panel", "Outline Panel"),
            ("Project Panel", "Project Panel"),
            ("TerminalPanel", "Terminal Panel"),
            ("Agent Review Panel", "Agent Review"),
            ("Remote Host Panel", "Remote Host"),
            ("NextJsPanel", "Next.js App Router"),
            ("Scratches Panel", "Scratches"),
            ("WorkspaceReadingPanel", "Reader"),
            ("WpHooksPanel", "WordPress Hooks"),
            ("TODO Panel", "TODO"),
            ("LaravelPanel", "Laravel Routes & Views"),
            ("Problems Panel", "Problems"),
            ("NotificationPanel", "Notification Panel"),
        ];
        for (name, tooltip) in panels {
            let text = zenith_rail_text(name, tooltip);
            assert!(
                text.chars().count() <= ZENITH_RAIL_LABEL_MAX,
                "{name}: {text:?} is longer than {ZENITH_RAIL_LABEL_MAX}"
            );
        }
        assert_eq!(zenith_rail_text("x", "Notification Panel"), "Alerts");
        assert_eq!(zenith_rail_text("x", "Some Future Panel"), "Some Fut…");
    }

    #[test]
    fn test_rail_label_text() {
        use workspace::dock::zenith_rail_text;
        assert_eq!(
            zenith_rail_text("Outline Panel", "Outline Panel"),
            "Structure"
        );
        assert_eq!(zenith_rail_text("Git Panel", "Git Panel"), "Git");
        assert_eq!(zenith_rail_text("x", "Laravel Routes & Views"), "Laravel");
        assert_eq!(zenith_rail_text("x", "Scratches"), "Scratches");
    }

    #[gpui::test]
    async fn test_islands_setting_off_keeps_rails(cx: &mut TestAppContext) {
        set_zenith_settings(
            cx,
            settings::ZenithSettingsContent {
                ui: Some(settings::ZenithUiSettingsContent {
                    islands: Some(false),
                }),
                ..Default::default()
            },
        );
        let cx = &mut open_window(cx, true).await;
        assert!(cx.debug_bounds("zenith-left-rail").is_some());
        cx.update(|_, cx| {
            assert!(!cx.has_global::<IslandsActive>());
            assert!(!cx.has_global::<ui::TallTabs>());
        });
    }

    #[gpui::test]
    async fn test_no_rails_unless_enabled(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, false).await;
        assert!(cx.debug_bounds("zenith-left-rail").is_none());
        assert!(cx.debug_bounds("zenith-right-rail").is_none());
        assert!(cx.debug_bounds("zenith-center-island").is_none());
    }

    struct Probe(&'static str);

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let name = self.0;
            div()
                .debug_selector(move || name.into())
                .w(px(20.))
                .h(px(10.))
        }
    }

    fn add_probe(
        cx: &mut gpui::VisualTestContext,
        name: &'static str,
        order: i32,
        visible: Rc<Cell<bool>>,
    ) -> Entity<workspace::Pane> {
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let pane = multi.read(cx).workspace().read(cx).active_pane().clone();
            let probe = cx.new(|_| Probe(name));
            pane.update(cx, |pane, cx| {
                pane.toolbar().update(cx, |_, cx| {
                    tab_bar_end(probe, order, move |_, _| visible.get(), cx)
                })
            });
            pane
        })
    }

    #[gpui::test]
    async fn test_tab_bar_end_draws_contributions_in_order(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        add_probe(cx, "probe-right", 1, Rc::new(Cell::new(true)));
        add_probe(cx, "probe-left", 0, Rc::new(Cell::new(true)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let end = cx.debug_bounds("zenith-tab-bar-end").expect("tab bar end");
        let left = cx.debug_bounds("probe-left").expect("left probe");
        let right = cx.debug_bounds("probe-right").expect("right probe");
        assert!(left.right() <= right.left(), "order decides the position");
        assert!(right.right() <= end.right() && end.left() <= left.left());
    }

    #[gpui::test]
    async fn test_tab_bar_end_is_empty_without_rails(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, false).await;
        add_probe(cx, "probe", 0, Rc::new(Cell::new(true)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("probe").is_none());
        assert!(cx.debug_bounds("zenith-tab-bar-end").is_none());
    }

    #[gpui::test]
    async fn test_overflow_lists_hidden_panels(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-rail-overflow").is_none());

        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let ws = multi.read(cx).workspace().clone();
            ws.update(cx, |workspace, cx| {
                let panel =
                    cx.new(|cx| workspace::dock::test::TestPanel::new(DockPosition::Left, 100, cx));
                workspace.add_panel(panel, window, cx);
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-rail-overflow").is_some());
    }

    #[gpui::test]
    async fn test_picking_an_overflow_entry_runs_the_panels_toggle_action(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let ws = multi.read(cx).workspace().clone();
            ws.update(cx, |workspace, cx| {
                let panel =
                    cx.new(|cx| workspace::dock::test::TestPanel::new(DockPosition::Left, 100, cx));
                workspace.add_panel(panel, window, cx);
            });
        });
        let toggled = Rc::new(Cell::new(0));
        cx.update(|_, cx| {
            let toggled = toggled.clone();
            cx.on_action(move |_: &workspace::dock::test::ToggleTestPanel, _| {
                toggled.set(toggled.get() + 1)
            });
        });
        draw(cx);
        let button = cx
            .debug_bounds("zenith-rail-overflow-button")
            .or_else(|| cx.debug_bounds("zenith-rail-overflow"))
            .expect("overflow button");
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        draw(cx);
        let item = cx
            .debug_bounds("MENU_ITEM-TestPanel")
            .expect("overflow entry");
        cx.simulate_click(item.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(toggled.get(), 1);
    }

    fn draw(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    async fn test_no_end_slot_while_no_view_is_visible(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        let visible = Rc::new(Cell::new(false));
        let pane = add_probe(cx, "probe", 0, visible.clone());
        // What flips the state of the moment (settings, tab change) makes the pane draw again.
        let redraw = |cx: &mut gpui::VisualTestContext| {
            pane.update(cx, |_, cx| cx.notify());
            draw(cx);
        };
        redraw(cx);
        assert!(cx.debug_bounds("probe").is_none());
        assert!(
            cx.debug_bounds("zenith-tab-bar-end").is_none(),
            "no empty strip of ours while every view is hidden"
        );
        // Asked at every draw, so it follows the state of the moment.
        visible.set(true);
        redraw(cx);
        assert!(cx.debug_bounds("probe").is_some());
        assert!(cx.debug_bounds("zenith-tab-bar-end").is_some());
        visible.set(false);
        redraw(cx);
        assert!(cx.debug_bounds("zenith-tab-bar-end").is_none());
    }

    #[gpui::test]
    async fn test_end_is_drawn_only_while_the_tab_bar_and_its_buttons_are_shown(
        cx: &mut TestAppContext,
    ) {
        let cx = &mut open_window(cx, true).await;
        let draws = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| draws_tab_bar_end(cx));
        assert!(draws(cx));
        for (show, buttons) in [(true, false), (false, true), (false, false)] {
            cx.update(|_, cx| {
                cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                    store.update_user_settings(cx, |content| {
                        let tab_bar = content.tab_bar.get_or_insert_default();
                        tab_bar.show = Some(show);
                        tab_bar.show_tab_bar_buttons = Some(buttons);
                    });
                });
            });
            assert!(!draws(cx), "show {show}, buttons {buttons}");
        }
    }

    #[gpui::test]
    async fn test_no_end_without_rails(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, false).await;
        assert!(!cx.update(|_, cx| draws_tab_bar_end(cx)));
    }

    #[gpui::test]
    async fn test_quick_actions_end_follows_setting_and_active_tab(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let pane = multi.read(cx).workspace().read(cx).active_pane().clone();
            let probe = cx.new(|_| Probe("quick-actions"));
            pane.update(cx, |pane, cx| {
                pane.toolbar()
                    .update(cx, |_, cx| quick_actions_tab_bar_end(probe, cx))
            });
        });
        let shown = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let shown = cx.debug_bounds("quick-actions").is_some();
            assert_eq!(shown, cx.debug_bounds("zenith-tab-bar-end").is_some());
            shown
        };
        let redraw = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                let multi = window.root::<MultiWorkspace>().flatten().unwrap();
                let pane = multi.read(cx).workspace().read(cx).active_pane().clone();
                pane.update(cx, |_, cx| cx.notify());
            });
        };
        assert!(
            !shown(cx),
            "a non-editor tab has no quick actions, and no empty strip"
        );
        cx.dispatch_action(workspace::NewFile);
        cx.run_until_parked();
        assert!(shown(cx), "an editor tab has them at the tab bar's end");
        for quick_actions in [false, true] {
            cx.update(|_, cx| {
                cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                    store.update_user_settings(cx, |content| {
                        content.editor.toolbar.get_or_insert_default().quick_actions =
                            Some(quick_actions);
                    });
                });
            });
            redraw(cx);
            assert_eq!(shown(cx), quick_actions);
        }
    }

    /// A probe that replaces the stock Split Pane button while `visible`.
    fn add_split_probe(
        cx: &mut gpui::VisualTestContext,
        name: &'static str,
        visible: Rc<Cell<bool>>,
    ) -> Entity<workspace::Pane> {
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let pane = multi.read(cx).workspace().read(cx).active_pane().clone();
            let probe = cx.new(|_| Probe(name));
            pane.update(cx, |pane, cx| {
                pane.toolbar().update(cx, |_, cx| {
                    tab_bar_end_hiding_split(probe, 1, move |_, _| visible.get(), cx)
                })
            });
            pane
        })
    }

    /// Width the stock buttons take at the end slot: the slot less the (20 px) probes in it.
    fn stock_width(cx: &mut gpui::VisualTestContext, probes: &[&'static str]) -> Pixels {
        draw(cx);
        let end = cx.debug_bounds("zenith-tab-bar-end").expect("tab bar end");
        let probes = probes
            .iter()
            .map(|probe| cx.debug_bounds(probe).expect("probe").size.width)
            .fold(px(0.), |all, width| all + width);
        end.size.width - probes
    }

    #[gpui::test]
    async fn test_a_replacing_view_takes_the_stock_split_button_away(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        add_probe(cx, "plain", 0, Rc::new(Cell::new(true)));
        let replacing = Rc::new(Cell::new(false));
        let pane = add_split_probe(cx, "replacing", replacing.clone());
        let redraw = |cx: &mut gpui::VisualTestContext| {
            pane.update(cx, |_, cx| cx.notify());
        };
        let with_split = stock_width(cx, &["plain"]);
        replacing.set(true);
        redraw(cx);
        let without = stock_width(cx, &["plain", "replacing"]);
        // Plus and zoom stay: two buttons are wider than the one that went.
        assert!(without > px(0.), "plus and zoom are still drawn");
        assert!(
            with_split - without > px(16.) && without > with_split - without,
            "one button less: {with_split:?} -> {without:?}"
        );
        // Asked at every draw: the button is back when the view goes.
        replacing.set(false);
        redraw(cx);
        assert_eq!(stock_width(cx, &["plain"]), with_split);
        replacing.set(true);
        redraw(cx);
        assert_eq!(stock_width(cx, &["plain", "replacing"]), without);
    }

    #[gpui::test]
    async fn test_the_split_button_stays_where_the_tab_bar_end_is_not_drawn(
        cx: &mut TestAppContext,
    ) {
        let cx = &mut open_window(cx, true).await;
        let pane = add_split_probe(cx, "replacing", Rc::new(Cell::new(true)));
        let hides = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let views = cx
                    .global::<tab_bar_end::Views>()
                    .0
                    .get(&pane.read(cx).toolbar().entity_id())
                    .cloned()
                    .unwrap();
                tab_bar_end::hides_split(&views, pane.read(cx), cx)
            })
        };
        assert!(hides(cx));
        for (show, buttons) in [(true, false), (false, true), (false, false)] {
            cx.update(|_, cx| {
                cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                    store.update_user_settings(cx, |content| {
                        let tab_bar = content.tab_bar.get_or_insert_default();
                        tab_bar.show = Some(show);
                        tab_bar.show_tab_bar_buttons = Some(buttons);
                    });
                });
            });
            assert!(!hides(cx), "show {show}, buttons {buttons}");
        }
    }

    #[gpui::test]
    async fn test_the_split_button_stays_without_rails(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, false).await;
        let pane = add_split_probe(cx, "replacing", Rc::new(Cell::new(true)));
        cx.update(|_, cx| {
            let views = cx
                .global::<tab_bar_end::Views>()
                .0
                .get(&pane.read(cx).toolbar().entity_id())
                .cloned()
                .unwrap();
            assert!(!tab_bar_end::hides_split(&views, pane.read(cx), cx));
        });
    }

    #[gpui::test]
    async fn test_tab_bar_end_is_dropped_with_its_toolbar(cx: &mut TestAppContext) {
        let cx = &mut open_window(cx, true).await;
        let probe = cx.new(|_| Probe("probe"));
        let toolbar = cx.new(|_| workspace::Toolbar::new());
        toolbar.update(cx, |_, cx| tab_bar_end(probe, 0, |_, _| true, cx));
        let id = toolbar.entity_id();
        let held = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| cx.global::<tab_bar_end::Views>().0.contains_key(&id))
        };
        assert!(held(cx));
        drop(toolbar);
        // Dropped entities are released when an update finishes.
        cx.update(|_, _| ());
        assert!(!held(cx), "a closed pane leaves nothing behind");
    }

    /// Every tool window's header has the options menu, and a screen reader hears its name.
    #[gpui::test]
    async fn test_the_panel_menu_button_is_named_options(cx: &mut TestAppContext) {
        use gpui::private::serde_json;

        // Public, so a panel that draws its own header can use the same menu.
        let _ = workspace::dock::zenith_panel_menu;
        let cx = &mut open_window(cx, true).await;
        cx.update(|window, cx| {
            let multi = window.root::<MultiWorkspace>().flatten().unwrap();
            let ws = multi.read(cx).workspace().clone();
            ws.update(cx, |workspace, cx| {
                let panel = cx.new(|cx| {
                    let mut panel =
                        workspace::dock::test::TestPanel::new(DockPosition::Bottom, 100, cx);
                    panel.icon = Some(IconName::FileTree);
                    panel
                });
                workspace.add_panel(panel, window, cx);
                workspace.toggle_dock(DockPosition::Bottom, window, cx);
            });
        });
        cx.run_until_parked();
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let json = cx.update(|window, _| window.debug_a11y_tree_json());
        let json = json.expect("the tree");
        let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
        let named = tree["nodes"]
            .as_object()
            .expect("nodes")
            .values()
            .map(|node| &node["aria"])
            .filter(|aria| aria["role"] == "Button" && aria["label"] == "Options")
            .count();
        assert_eq!(named, 1, "{json}");
    }
}
