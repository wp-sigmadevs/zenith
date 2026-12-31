//! Tool-window chrome shared by the dock and fork panels (UI-03).

use std::rc::Rc;

use gpui::{AnyElement, ClickEvent, ElementId, FontWeight, Role, SharedString};
use ui::{IconButton, IconName, IconSize, prelude::*};

use crate::{FocusRingExt as _, ZTooltip, tokens as T};

pub(crate) type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Board `.ph`: 36 px, title 14 px semibold, then optional buttons, the ⋮ menu and ×.
#[derive(IntoElement)]
pub struct ToolWindowHeader {
    id: ElementId,
    title: SharedString,
    buttons: Vec<AnyElement>,
    menu: Option<AnyElement>,
    on_hide: Option<OnClick>,
}

impl ToolWindowHeader {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            buttons: Vec::new(),
            menu: None,
            on_hide: None,
        }
    }

    /// Extra 24 px buttons before the ⋮ menu.
    pub fn button(mut self, button: impl IntoElement) -> Self {
        self.buttons.push(button.into_any_element());
        self
    }

    /// The ⋮ trigger, usually a `ui::PopoverMenu`.
    pub fn menu(mut self, menu: impl IntoElement) -> Self {
        self.menu = Some(menu.into_any_element());
        self
    }

    pub fn on_hide(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_hide = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ToolWindowHeader {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        h_flex()
            .id(self.id)
            .flex_none()
            .h(T::H_PANEL_HEAD)
            .pl(px(12.))
            .pr(px(8.))
            .justify_between()
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(self.title)
                        .size(LabelSize::Custom(T::FS_HEAD))
                        .weight(FontWeight::SEMIBOLD)
                        .truncate(),
                ),
            )
            .child(
                h_flex()
                    .gap(px(2.))
                    .children(self.buttons)
                    .children(self.menu)
                    .when_some(self.on_hide, |this, on_hide| {
                        this.child(
                            div().debug_selector(|| "tool-window-hide".into()).child(
                                IconButton::new("tool-window-hide", IconName::Close)
                                    .icon_size(IconSize::Small)
                                    .icon_color(Color::Muted)
                                    .tab_index(0isize)
                                    .aria_label("Hide")
                                    .tooltip(ZTooltip::text("Hide"))
                                    .on_click(move |e, w, cx| on_hide(e, w, cx)),
                            ),
                        )
                    }),
            )
    }
}

pub struct ToolWindowTab {
    pub label: SharedString,
    pub icon: IconName,
    pub count: Option<SharedString>,
    pub selected: bool,
    pub on_click: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}

/// Board `.dtabs`: 34 px row of 26 px tabs, then the ⋮ menu and ×.
#[derive(IntoElement)]
pub struct ToolWindowTabs {
    id: ElementId,
    tabs: Vec<ToolWindowTab>,
    menu: Option<AnyElement>,
    on_hide: Option<OnClick>,
}

impl ToolWindowTabs {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            tabs: Vec::new(),
            menu: None,
            on_hide: None,
        }
    }

    pub fn tab(mut self, tab: ToolWindowTab) -> Self {
        self.tabs.push(tab);
        self
    }

    pub fn menu(mut self, menu: impl IntoElement) -> Self {
        self.menu = Some(menu.into_any_element());
        self
    }

    pub fn on_hide(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_hide = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ToolWindowTabs {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors();
        let selected_bg = c.element_selected;
        let hover_bg = c.element_hover;
        let selected_count = Color::Custom(T::muted_on(cx.theme(), selected_bg));

        let tab_list = h_flex()
            .id((self.id.clone(), "list"))
            .gap(px(2.))
            .role(Role::TabList)
            .aria_label("Bottom tool windows")
            .children(self.tabs.into_iter().enumerate().map(|(ix, tab)| {
                let text_color = if tab.selected {
                    Color::Default
                } else {
                    Color::Muted
                };
                let count_color = if tab.selected {
                    selected_count
                } else {
                    Color::Muted
                };
                let on_click = tab.on_click.clone();
                let on_confirm = tab.on_click;
                h_flex()
                    .id(("tool-window-tab", ix))
                    .debug_selector(move || format!("zenith-bottom-tab-{ix}"))
                    .h(px(26.))
                    .px(px(10.))
                    .gap(px(6.))
                    .rounded(T::R_CTL)
                    .role(Role::Tab)
                    .aria_label(tab.label.clone())
                    .aria_selected(tab.selected)
                    .tab_index(0isize)
                    .focus_ring_inset(cx)
                    .cursor_pointer()
                    .when(tab.selected, |t| t.bg(selected_bg))
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |e, w, cx| on_click(e, w, cx))
                    .on_action(move |_: &menu::Confirm, w, cx| {
                        on_confirm(&ClickEvent::default(), w, cx)
                    })
                    .child(Icon::new(tab.icon).size(IconSize::Small).color(text_color))
                    .child(
                        Label::new(tab.label)
                            .size(LabelSize::Custom(T::FS_BASE))
                            .color(text_color),
                    )
                    .when_some(tab.count, |t, count| {
                        t.child(
                            Label::new(count)
                                .size(LabelSize::Custom(T::FS_BASE))
                                .color(count_color),
                        )
                    })
            }));

        h_flex()
            .id(self.id.clone())
            .flex_none()
            .h(px(34.))
            .pl(px(8.))
            .pr(px(6.))
            .justify_between()
            .child(tab_list)
            .child(h_flex().gap(px(2.)).children(self.menu).when_some(
                self.on_hide,
                |this, on_hide| {
                    this.child(
                        div().debug_selector(|| "tool-window-hide".into()).child(
                            IconButton::new("tool-window-hide", IconName::Close)
                                .icon_size(IconSize::Small)
                                .icon_color(Color::Muted)
                                .tab_index(0isize)
                                .aria_label("Hide")
                                .tooltip(ZTooltip::text("Hide"))
                                .on_click(move |e, w, cx| on_hide(e, w, cx)),
                        ),
                    )
                },
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct HeaderProbe {
        on_hide: Rc<Cell<usize>>,
    }

    impl Render for HeaderProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.on_hide.clone();
            v_flex().size_full().child(
                div().debug_selector(|| "probe".into()).child(
                    ToolWindowHeader::new("h", "Project")
                        .on_hide(move |_, _, _| count.set(count.get() + 1)),
                ),
            )
        }
    }

    struct LongTitleProbe;

    impl Render for LongTitleProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(200.)).child(
                ToolWindowHeader::new(
                    "h",
                    "A tool window title far too long to fit in two hundred pixels",
                )
                .on_hide(|_, _, _| {}),
            )
        }
    }

    #[gpui::test]
    fn test_long_title_truncates_and_keeps_the_hide_button_inside(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| LongTitleProbe);
        cx.run_until_parked();
        let hide = cx.debug_bounds("tool-window-hide").expect("hide button");
        assert!(
            hide.right() <= px(200.),
            "hide button ends at {:?}",
            hide.right()
        );
    }

    #[gpui::test]
    fn test_header_is_36_px(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| HeaderProbe {
            on_hide: Rc::new(Cell::new(0)),
        });
        cx.run_until_parked();
        assert_eq!(
            cx.debug_bounds("probe")
                .expect("probe rendered")
                .size
                .height,
            px(36.)
        );
    }

    #[gpui::test]
    fn test_hide_button_runs_on_hide(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let count = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| HeaderProbe {
            on_hide: count.clone(),
        });
        cx.run_until_parked();
        let bounds = cx
            .debug_bounds("tool-window-hide")
            .expect("hide button rendered");
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        assert_eq!(count.get(), 1);
    }
}
