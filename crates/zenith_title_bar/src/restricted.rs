//! The title-bar Restricted Mode badge, its popover and the 4 s "Trusted" chip (UI-09 9.3a), and
//! the "Trusted via ~/X" chip with its Revoke popover (9.3b iii).
//!
//! State is read from the trust store every render (`TrustedWorktrees::has_restricted_worktrees`);
//! the only stored state is `RecentlyTrusted`, one timer per worktree store that was trusted in
//! this session. Nothing here trusts a folder: "Trust Project…" only opens the trust dialog.

use std::{collections::HashMap, rc::Rc, time::Duration};

use gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, DismissEvent, Div, Entity, EntityId,
    EventEmitter, FocusHandle, Focusable, FontWeight, Global, Hsla, MouseDownEvent, Rems, Render,
    Role, SharedString, Stateful, Task, WeakEntity, Window,
};
use project::{
    Project,
    trusted_worktrees::{TrustSource, TrustedWorktrees, TrustedWorktreesEvent},
};
use settings::Settings as _;
use ui::{PopoverMenu, StatefulInteractiveElement as _, Tooltip, prelude::*};
use workspace::{ToggleWorktreeSecurity, Workspace};
use zenith_ui::{
    DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, FocusRingExt as _, ZButton, move_focus,
    tokens as T,
};

use crate::{ZenithTitleBarSettings, run, trusted_via, trusted_via::RevokeTrustedVia};

/// How long the "Trusted" chip stays after a project is trusted.
const TRUSTED_CHIP: Duration = Duration::from_secs(4);
/// Board 14: the badge popover is 340 px wide.
const W_POPOVER: Rems = rems(340. / 16.);
const BADGE_HEIGHT: f32 = 22.;
/// The "Trusted via" chip is at most this wide, whatever the folder.
const VIA_MAX_WIDTH: Rems = rems(16.);
/// Key context of the badge button; the keymap adds Space.
const BADGE_CONTEXT: &str = "ZenithRestrictedBadge";

#[cfg(test)]
pub(crate) fn via_max_width(window: &Window) -> gpui::Pixels {
    VIA_MAX_WIDTH.to_pixels(window.rem_size())
}

#[cfg(test)]
pub(crate) fn popover_width(window: &Window) -> gpui::Pixels {
    W_POPOVER.to_pixels(window.rem_size())
}

/// Worktree stores trusted this session, each with the timer that ends its chip. A saved path
/// that joins a new store emits no trust event, so reopening a trusted project shows no chip.
#[derive(Default)]
pub(crate) struct RecentlyTrusted(pub(crate) HashMap<EntityId, Task<()>>);

impl Global for RecentlyTrusted {}

/// What the title bar shows in the badge slot. `Via` comes last: it stays hidden while anything is
/// restricted and during the 4 s "Trusted" chip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Badge,
    Chip,
    Via(TrustSource),
}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(RecentlyTrusted::default());
    cx.observe_new(|workspace: &mut Workspace, _, cx| {
        workspace.register_action(|workspace, _: &RevokeTrustedVia, window, cx| {
            // Read live: the folder that covers this project may have changed since the chip drew.
            let project = workspace.project().clone();
            if let Some(source) = trusted_via::source(&project, cx) {
                let store = project.read(cx).worktree_store();
                trusted_via::revoke(workspace.weak_handle(), store, source, window, cx);
            }
        });
        let Some(trusted) = TrustedWorktrees::try_get_global(cx) else {
            return;
        };
        let store = workspace.project().read(cx).worktree_store().downgrade();
        cx.subscribe(&trusted, move |_, _, event, cx| {
            if let TrustedWorktreesEvent::Trusted(trusted_store, _) = event
                && *trusted_store == store
            {
                let id = store.entity_id();
                // Replacing an entry drops the old task, which cancels its timer.
                let timer = cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(TRUSTED_CHIP).await;
                    cx.update(|cx| {
                        cx.refresh_windows();
                        cx.default_global::<RecentlyTrusted>().0.remove(&id);
                    });
                });
                cx.default_global::<RecentlyTrusted>().0.insert(id, timer);
                cx.refresh_windows();
            }
        })
        .detach();
    })
    .detach();
}

/// Which of the badge, the chip or the "Trusted via" chip the title bar shows for `project`, if
/// any. The setting is read only once one of them applies, so the common (trusted, quiet) path
/// reads nothing else.
pub(crate) fn slot(project: &Entity<Project>, cx: &App) -> Option<Slot> {
    let store = project.read(cx).worktree_store();
    let slot = if TrustedWorktrees::has_restricted_worktrees(&store, cx) {
        Slot::Badge
    } else if cx
        .try_global::<RecentlyTrusted>()
        .is_some_and(|recent| recent.0.contains_key(&store.entity_id()))
        && !run::is_restricted(project, cx)
    {
        Slot::Chip
    } else if let Some(source) = trusted_via::source(project, cx) {
        Slot::Via(source)
    } else {
        return None;
    };
    // Off: the title bar is upstream's, and so is its badge.
    ZenithTitleBarSettings::get_global(cx)
        .enabled
        .then_some(slot)
}

/// The Zenith badge, the "Trusted" chip or the "Trusted via" chip, or `None` (upstream's badge
/// then renders).
pub fn restricted_badge(
    project: &Entity<Project>,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> Option<AnyElement> {
    Some(match slot(project, cx)? {
        Slot::Badge => {
            let workspace = workspace.clone();
            PopoverMenu::new("zenith-restricted-popover")
                .trigger(RestrictedTrigger::new(workspace.clone(), Kind::Restricted))
                .menu(move |window, cx| {
                    Some(cx.new(|cx| RestrictedPopover::new(workspace.clone(), window, cx)))
                })
                // The badge sits at the left of the title bar: grow rightwards.
                .anchor(Anchor::TopLeft)
                .into_any_element()
        }
        Slot::Chip => chip(cx).into_any_element(),
        Slot::Via(source) => {
            let folder = trusted_via::via_label(source.path());
            let project = project.clone();
            PopoverMenu::new("zenith-trusted-via-popover")
                .trigger(RestrictedTrigger::new(workspace.clone(), Kind::Via(folder)))
                .menu(move |window, cx| {
                    Some(cx.new(|cx| {
                        TrustedViaPopover::new(project.clone(), source.clone(), window, cx)
                    }))
                })
                .anchor(Anchor::TopLeft)
                .into_any_element()
        }
    })
}

/// The words of the "Trusted via" chip and popover for the folder `~/X`. The tooltip never says
/// "every": a single-file worktree under the folder can stay trusted.
pub(crate) struct ViaCopy {
    pub(crate) chip: String,
    pub(crate) tooltip: String,
    pub(crate) title: String,
    pub(crate) body: String,
}

impl ViaCopy {
    pub(crate) fn new(folder: &str) -> Self {
        Self {
            chip: format!("Trusted via {folder}"),
            tooltip: format!("Trusted because {folder} is trusted"),
            title: format!("Trusted via {folder}"),
            body: format!("Projects in {folder} are trusted, so this one is too."),
        }
    }
}

/// `(border, text, check icon)` of the "Trusted via" chip. It is neutral (no wash): text and icon
/// are checked against the title bar they are drawn on.
pub(crate) fn via_colours(cx: &App) -> (Hsla, Hsla, Hsla) {
    let theme = cx.theme();
    let bar = theme.colors().title_bar_background;
    (
        theme.colors().border_variant,
        T::readable_on(theme.colors().text_muted, bar),
        T::readable_on_min(theme.status().success, bar, T::MIN_ICON_CONTRAST),
    )
}

/// `(background, border, text and icon)` of the badge: the warning wash composited on the title
/// bar, so the text is checked against the colour that is really painted (4.5:1).
pub(crate) fn badge_colours(cx: &App) -> (Hsla, Hsla, Hsla) {
    let theme = cx.theme();
    let bg = T::composite(
        theme.status().warning_background,
        theme.colors().title_bar_background,
    );
    (
        bg,
        theme.status().warning_border,
        T::readable_on(T::warn_soft(cx), bg),
    )
}

/// The popover's muted intro line: `text_muted` darkened or lightened until it reads (4.5:1) on
/// the popover background.
pub(crate) fn intro_colour(cx: &App) -> Hsla {
    let colors = cx.theme().colors();
    T::readable_on(colors.text_muted, colors.background)
}

/// The same for the "Trusted" chip, in the success tone.
pub(crate) fn chip_colours(cx: &App) -> (Hsla, Hsla, Hsla) {
    let theme = cx.theme();
    let bg = T::composite(
        theme.status().success_background,
        theme.colors().title_bar_background,
    );
    (
        bg,
        theme.status().success_border,
        T::readable_on(theme.status().success, bg),
    )
}

fn chip(cx: &App) -> impl IntoElement {
    let (bg, border, fg) = chip_colours(cx);
    h_flex()
        .id("zenith-trusted-chip")
        .debug_selector(|| "zenith-trusted-chip".into())
        .role(Role::Status)
        .aria_label("Project trusted")
        .min_h(px(BADGE_HEIGHT))
        .px(px(8.))
        .gap(px(4.))
        .items_center()
        .rounded(T::R_BADGE)
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(
            Icon::new(IconName::Check)
                .size(IconSize::XSmall)
                .color(Color::Custom(fg)),
        )
        .child(
            Label::new("Trusted")
                .size(LabelSize::Custom(T::FS_SMALL))
                .weight(FontWeight::SEMIBOLD)
                .color(Color::Custom(fg)),
        )
}

/// Which chip a `RestrictedTrigger` is: look, label and tooltip differ, behaviour is shared.
enum Kind {
    Restricted,
    /// The folder (`~/X`) whose trust covers this project.
    Via(String),
}

/// The badge button, shaped as a `PopoverMenu` trigger like `zenith_ui::Select`.
#[derive(IntoElement)]
struct RestrictedTrigger {
    workspace: WeakEntity<Workspace>,
    kind: Kind,
    open: bool,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl RestrictedTrigger {
    fn new(workspace: WeakEntity<Workspace>, kind: Kind) -> Self {
        Self {
            workspace,
            kind,
            open: false,
            on_click: None,
        }
    }
}

impl Clickable for RestrictedTrigger {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    fn cursor_style(self, _: gpui::CursorStyle) -> Self {
        self
    }
}

impl Toggleable for RestrictedTrigger {
    fn toggle_state(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
}

impl RenderOnce for RestrictedTrigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = self.open;
        let workspace = self.workspace;
        let kind = self.kind;
        let (visual, aria_label, tooltip) = match &kind {
            Kind::Restricted => (
                restricted_visual(cx).into_any_element(),
                SharedString::new_static("Restricted Mode"),
                SharedString::new_static("This project is not trusted"),
            ),
            Kind::Via(folder) => {
                let copy = ViaCopy::new(folder);
                (
                    via_visual(&copy.chip, cx).into_any_element(),
                    SharedString::from(copy.chip),
                    SharedString::from(copy.tooltip),
                )
            }
        };
        div()
            .id("zenith-restricted-trigger")
            // `assets/keymaps/zenith.json` binds Space to `menu::Confirm` in this context.
            .key_context(BADGE_CONTEXT)
            .role(Role::Button)
            .aria_label(aria_label)
            .aria_description(tooltip.clone())
            .aria_expanded(open)
            .tab_index(0)
            .focus_ring(T::R_BADGE, cx)
            .cursor_pointer()
            .when(!open, |d| {
                let d = match kind {
                    Kind::Restricted => d.tooltip(|_, cx| {
                        Tooltip::with_meta(
                            "Restricted Mode",
                            Some(&ToggleWorktreeSecurity),
                            "This project is not trusted",
                            cx,
                        )
                    }),
                    Kind::Via(_) => d.tooltip(Tooltip::text(tooltip)),
                };
                // With the popover closed, Esc leaves the badge for the editor instead of
                // leaving keyboard focus stuck in the title bar. With it open, Esc belongs to
                // the popover and must not also move focus to the editor.
                d.on_action(move |_: &menu::Cancel, window, cx| {
                    workspace
                        .update(cx, |workspace, cx| workspace.focus_center_pane(window, cx))
                        .ok();
                })
            })
            .when_some(self.on_click, |d, f| {
                let f2 = f.clone();
                d.on_click(move |e, w, cx| f(e, w, cx))
                    .on_action(move |_: &menu::Confirm, w, cx| f2(&ClickEvent::default(), w, cx))
            })
            .child(visual)
    }
}

fn restricted_visual(cx: &App) -> impl IntoElement {
    let (bg, border, fg) = badge_colours(cx);
    h_flex()
        .debug_selector(|| "zenith-restricted-badge".into())
        .min_h(px(BADGE_HEIGHT))
        .px(px(8.))
        .gap(px(4.))
        .items_center()
        .rounded(T::R_BADGE)
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(
            Icon::new(IconName::Warning)
                .size(IconSize::XSmall)
                .color(Color::Custom(fg)),
        )
        .child(
            Label::new("Restricted Mode")
                .size(LabelSize::Custom(T::FS_SMALL))
                .weight(FontWeight::SEMIBOLD)
                .color(Color::Custom(fg)),
        )
}

/// "Trusted via ~/X": a neutral outline chip. A long folder is cut with an ellipsis (the full
/// path is in the tooltip and the screen-reader label) so the chip never pushes the title bar
/// out of the window.
fn via_visual(text: &str, cx: &App) -> impl IntoElement {
    let (border, fg, icon) = via_colours(cx);
    h_flex()
        .debug_selector(|| "zenith-trusted-via".into())
        .min_h(px(BADGE_HEIGHT))
        .max_w(VIA_MAX_WIDTH)
        .px(px(8.))
        .gap(px(4.))
        .items_center()
        .rounded(T::R_BADGE)
        .border_1()
        .border_color(border)
        .child(
            Icon::new(IconName::Check)
                .size(IconSize::XSmall)
                .color(Color::Custom(icon)),
        )
        .child(
            div()
                .debug_selector(|| "zenith-trusted-via-text".into())
                .min_w_0()
                .overflow_hidden()
                .child(
                    Label::new(text.to_string())
                        .size(LabelSize::Custom(T::FS_SMALL))
                        .color(Color::Custom(fg))
                        .truncate(),
                ),
        )
}

const INTRO: &str = "This project is not trusted. Disabled here:";

/// What Restricted Mode turns off, as the popover lists it (wording as the trust dialog's).
const DISABLED: [&str; 3] = [
    "Tasks and debug configurations in .zenith/",
    "Project language servers",
    "Project settings, Zed Agent skills and project MCP servers",
];
/// What it does not turn off (the dialog says so too): worded as a fact, with a warning icon
/// and "Not disabled", so it is not read as one more thing that is off.
const NOT_DISABLED: &str =
    "Not disabled: formatting can still run a project's own Prettier or other project-local tools";

/// The popover frame both popovers share: a dialog 340 px wide that closes on Esc and on a click
/// outside it, keeps Tab inside, and is never taller than the window.
pub(crate) fn popover_shell<V: EventEmitter<DismissEvent> + 'static>(
    id: &'static str,
    selector: &'static str,
    label: impl Into<SharedString>,
    focus_handle: &FocusHandle,
    window: &Window,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let colors = cx.theme().colors();
    let (background, border) = (colors.background, colors.border);
    // Under a title bar about 40 px high, with a margin below.
    let max_height = (window.viewport_size().height - px(64.)).max(px(0.));
    let (forward, back) = (focus_handle.clone(), focus_handle.clone());
    v_flex()
        .id(id)
        .debug_selector(move || selector.into())
        .key_context(DIALOG_CONTEXT)
        .role(Role::Dialog)
        .aria_label(label)
        .tab_group()
        .track_focus(focus_handle)
        .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
        .on_action(move |_: &FocusNextControl, w, cx| move_focus(&forward, true, w, cx))
        .on_action(move |_: &FocusPreviousControl, w, cx| move_focus(&back, false, w, cx))
        // A popover has no layer to close it on an outside click.
        .on_mouse_down_out(cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(DismissEvent)))
        .w(W_POPOVER)
        .max_h(max_height)
        .bg(background)
        .rounded(T::R_POPOVER)
        .border_1()
        .border_color(border)
        .shadow(T::shadow_popup())
        .px(px(14.))
        .py(px(12.))
}

/// The popover opened last: a test platform runs no frame request, so `PopoverMenu`'s two
/// next-frame hops never focus it and the tests do it.
#[cfg(test)]
pub(crate) struct OpenPopover(pub(crate) WeakEntity<RestrictedPopover>);

#[cfg(test)]
impl Global for OpenPopover {}

pub(crate) struct RestrictedPopover {
    workspace: WeakEntity<Workspace>,
    /// The whole view: what `PopoverMenu` focuses and restores focus from.
    focus_handle: FocusHandle,
    /// "Trust Project…", where focus lands on open.
    trust_focus: FocusHandle,
}

impl RestrictedPopover {
    fn new(workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let trust_focus = cx.focus_handle();
        // `PopoverMenu` focuses the root; focus still starts on the first button.
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            this.trust_focus.focus(window, cx)
        })
        .detach();
        #[cfg(test)]
        cx.set_global(OpenPopover(cx.weak_entity()));
        Self {
            workspace,
            focus_handle,
            trust_focus,
        }
    }
}

impl EventEmitter<DismissEvent> for RestrictedPopover {}

impl Focusable for RestrictedPopover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for RestrictedPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let background = cx.theme().colors().background;
        let muted = intro_colour(cx);
        let error = T::readable_on_min(cx.theme().status().error, background, T::MIN_ICON_CONTRAST);
        let warn = T::readable_on_min(T::warn_soft(cx), background, T::MIN_ICON_CONTRAST);
        let rows = DISABLED
            .map(|text| (IconName::Close, error, text))
            .into_iter()
            .chain([(IconName::Warning, warn, NOT_DISABLED)]);
        let this = cx.weak_entity();
        let workspace = self.workspace.clone();
        let (trust_this, manage_this) = (this.clone(), this);
        popover_shell(
            "zenith-restricted-popover-view",
            "zenith-restricted-popover",
            "Restricted Mode",
            &self.focus_handle,
            window,
            cx,
        )
        .gap(px(8.))
        .child(
            Label::new("Restricted Mode")
                .size(LabelSize::Custom(T::FS_BASE))
                .weight(FontWeight::SEMIBOLD),
        )
        // Only this area scrolls in a short window: the buttons below always stay in view.
        .child(
            v_flex()
                .id("zenith-restricted-scroll")
                .debug_selector(|| "zenith-restricted-scroll".into())
                .gap(px(8.))
                .overflow_y_scroll()
                .child(
                    // `Label` draws plain text with no role: this names it for a screen
                    // reader.
                    div()
                        .id("zenith-restricted-intro")
                        .role(Role::Label)
                        .aria_label(INTRO)
                        .child(
                            Label::new(INTRO)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Custom(muted)),
                        ),
                )
                .child(
                    v_flex()
                        .id("zenith-restricted-off")
                        .role(Role::List)
                        .aria_label("Restricted Mode: what is and is not disabled")
                        .gap(px(8.))
                        .children(rows.enumerate().map(|(ix, (icon, color, text))| {
                            h_flex()
                                .id(("zenith-restricted-off", ix))
                                .debug_selector(move || format!("zenith-restricted-off-{ix}"))
                                .role(Role::ListItem)
                                .aria_label(text)
                                .gap(px(8.))
                                .items_start()
                                .child(
                                    Icon::new(icon)
                                        .size(IconSize::XSmall)
                                        .color(Color::Custom(color)),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Label::new(text)
                                            .size(LabelSize::Custom(T::FS_SMALL))
                                            .color(Color::Default),
                                    ),
                                )
                        })),
                ),
        )
        .child(
            h_flex()
                .flex_none()
                .pt(px(4.))
                .gap(px(8.))
                .child(
                    div()
                        .debug_selector(|| "zenith-restricted-trust".into())
                        .child(
                            ZButton::primary("zenith-restricted-trust", "Trust Project…")
                                .tab_index(0)
                                .track_focus(&self.trust_focus)
                                .on_click(move |_, window, cx| {
                                    // Opens the dialog; the dialog's own buttons decide.
                                    workspace
                                        .update(cx, |workspace, cx| {
                                            workspace.show_worktree_trust_security_modal(
                                                true, window, cx,
                                            )
                                        })
                                        .ok();
                                    trust_this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                                }),
                        ),
                )
                .child(
                    div()
                        .debug_selector(|| "zenith-restricted-manage".into())
                        .child(
                            ZButton::secondary("zenith-restricted-manage", "Manage trust")
                                .tab_index(1)
                                .on_click(move |_, window, cx| {
                                    window.dispatch_action(
                                        Box::new(zed_actions::OpenSettingsAt {
                                            path: "session.trust_all_projects".into(),
                                            target: None,
                                        }),
                                        cx,
                                    );
                                    manage_this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                                }),
                        ),
                ),
        )
    }
}

/// The via popover opened last (see [`OpenPopover`]).
#[cfg(test)]
pub(crate) struct OpenViaPopover(pub(crate) WeakEntity<TrustedViaPopover>);

#[cfg(test)]
impl Global for OpenViaPopover {}

/// Opened by the "Trusted via ~/X" chip: says why the project is trusted and offers Revoke.
pub(crate) struct TrustedViaPopover {
    project: Entity<Project>,
    /// The covering folder this popover was opened for, which its title names.
    source: TrustSource,
    copy: ViaCopy,
    /// The whole view: what `PopoverMenu` focuses and restores focus from.
    focus_handle: FocusHandle,
    /// "Revoke…", where focus lands on open.
    revoke_focus: FocusHandle,
}

impl TrustedViaPopover {
    fn new(
        project: Entity<Project>,
        source: TrustSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let revoke_focus = cx.focus_handle();
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            this.revoke_focus.focus(window, cx)
        })
        .detach();
        #[cfg(test)]
        cx.set_global(OpenViaPopover(cx.weak_entity()));
        Self {
            project,
            copy: ViaCopy::new(&trusted_via::via_label(source.path())),
            source,
            focus_handle,
            revoke_focus,
        }
    }
}

impl EventEmitter<DismissEvent> for TrustedViaPopover {}

impl Focusable for TrustedViaPopover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TrustedViaPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = intro_colour(cx);
        let this = cx.weak_entity();
        let (revoke_this, manage_this) = (this.clone(), this);
        let (project, source) = (self.project.clone(), self.source.clone());
        popover_shell(
            "zenith-trusted-via-popover-view",
            "zenith-trusted-via-popover",
            self.copy.title.clone(),
            &self.focus_handle,
            window,
            cx,
        )
        .gap(px(8.))
        .child(
            div().min_w_0().overflow_hidden().child(
                Label::new(self.copy.title.clone())
                    .size(LabelSize::Custom(T::FS_BASE))
                    .weight(FontWeight::SEMIBOLD)
                    .truncate(),
            ),
        )
        // Only this area scrolls in a short window: the buttons below always stay in view.
        .child(
            v_flex()
                .id("zenith-trusted-via-scroll")
                .debug_selector(|| "zenith-trusted-via-scroll".into())
                .overflow_y_scroll()
                .child(
                    // `Label` draws plain text with no role: this names it for a screen reader.
                    div()
                        .id("zenith-trusted-via-body")
                        .role(Role::Label)
                        .aria_label(self.copy.body.clone())
                        .child(
                            Label::new(self.copy.body.clone())
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Custom(muted)),
                        ),
                ),
        )
        .child(
            h_flex()
                .flex_none()
                .pt(px(4.))
                .gap(px(8.))
                .child(
                    div().debug_selector(|| "zenith-trust-revoke".into()).child(
                        ZButton::danger("zenith-trust-revoke", "Revoke…")
                            .tab_index(0)
                            .track_focus(&self.revoke_focus)
                            .on_click(move |_, window, cx| {
                                // Close first: the confirmation is a prompt, not this popover.
                                revoke_this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                                // The title named `source`. If the covering folder changed since,
                                // ask nothing: the chip now names the new one.
                                if trusted_via::source(&project, cx).as_ref() == Some(&source) {
                                    window.dispatch_action(Box::new(RevokeTrustedVia), cx);
                                }
                            }),
                    ),
                )
                .child(
                    div().debug_selector(|| "zenith-trust-manage".into()).child(
                        ZButton::secondary("zenith-trust-manage", "Manage trust")
                            .tab_index(1)
                            .on_click(move |_, window, cx| {
                                window.dispatch_action(
                                    Box::new(zed_actions::OpenSettingsAt {
                                        path: "session.trust_all_projects".into(),
                                        target: None,
                                    }),
                                    cx,
                                );
                                manage_this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                            }),
                    ),
                ),
        )
    }
}
