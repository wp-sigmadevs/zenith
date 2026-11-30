//! Tool-window chrome shared by the dock and fork panels (UI-03).

use std::rc::Rc;

use gpui::{AnyElement, ClickEvent, ElementId, FontWeight, SharedString};
use ui::{IconButton, IconName, IconSize, Tooltip, prelude::*};

use crate::tokens as T;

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

    pub fn on_hide(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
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
                Label::new(self.title)
                    .size(LabelSize::Custom(T::FS_HEAD))
                    .weight(FontWeight::SEMIBOLD),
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
                                    .tooltip(Tooltip::text("Hide"))
                                    .on_click(move |e, w, cx| on_hide(e, w, cx)),
                            ),
                        )
                    }),
            )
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

    #[gpui::test]
    fn test_header_is_36_px(cx: &mut gpui::TestAppContext) {
        crate::test_support::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| HeaderProbe {
            on_hide: Rc::new(Cell::new(0)),
        });
        cx.run_until_parked();
        assert_eq!(
            cx.debug_bounds("probe").expect("probe rendered").size.height,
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
