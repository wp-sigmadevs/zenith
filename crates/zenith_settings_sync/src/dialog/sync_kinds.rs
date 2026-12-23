//! The signed-in view's "what to sync" part (plan UI-56 56.6e-5c): one checkbox for each kind of
//! file (Settings, Keymap, Snippets, Themes; the extensions list comes with 56.7, templates never
//! sync) and the `Open gist on GitHub` link.
//!
//! A checkbox shows `zenith.sync.<kind>` and a click writes that one key through
//! `update_settings_file`, the writer `Turn on` uses. The dialog does not hold the state: it is
//! read from the setting at every draw, and the dialog redraws when the settings change (here or
//! in `settings.json`). Unchecking a kind only stops this Mac from reading and uploading it: a
//! kind that is off is carried through a run untouched (`Carry::NotSynced`), so its files on
//! GitHub stay. The checkboxes stay on while a sync runs: the setting is read at the start of the
//! next run.
//!
//! The link opens `github::gist_page` of the gist this Mac is linked to; the session says no gist
//! while sync is off, so the link is gone then.
use gpui::{AnyElement, App, Context, Role};
use settings::{Settings as _, ZenithSyncSettingsContent, update_settings_file};
use ui::{ToggleState, prelude::*};
use zenith_ui::{FocusRingExt as _, ZCheckbox, tokens};

use super::SettingsSyncModal;
use crate::{Status, SyncSettings, github::gist_page};

const GROUP_LABEL: &str = "What to sync";
const SYNCING_NOTE: &str = "Changes apply from the next sync";
const OPEN_GIST_LABEL: &str = "Open gist on GitHub";
/// What the link shows; the label above is what a screen reader says.
const OPEN_GIST_TEXT: &str = "Open gist";
const OPEN_GIST_HINT: &str = "Opens the gist in your browser";
pub(super) const OPEN_GIST_ID: &str = "zenith-settings-sync-open-gist";

/// The kinds the dialog lets the user switch, in the order they are drawn and tabbed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Settings,
    Keymap,
    Snippets,
    Themes,
}

impl Kind {
    pub(super) const ALL: [Kind; 4] = [Kind::Settings, Kind::Keymap, Kind::Snippets, Kind::Themes];

    pub(super) fn label(self) -> &'static str {
        match self {
            Kind::Settings => "Settings",
            Kind::Keymap => "Keymap",
            Kind::Snippets => "Snippets",
            Kind::Themes => "Themes",
        }
    }

    /// The element id (and test selector) of the checkbox.
    pub(super) fn id(self) -> &'static str {
        match self {
            Kind::Settings => "zenith-settings-sync-kind-settings",
            Kind::Keymap => "zenith-settings-sync-kind-keymap",
            Kind::Snippets => "zenith-settings-sync-kind-snippets",
            Kind::Themes => "zenith-settings-sync-kind-themes",
        }
    }

    fn is_on(self, settings: &SyncSettings) -> bool {
        match self {
            Kind::Settings => settings.settings,
            Kind::Keymap => settings.keymap,
            Kind::Snippets => settings.snippets,
            Kind::Themes => settings.themes,
        }
    }

    /// The one key of `zenith.sync` this kind owns.
    fn set(self, sync: &mut ZenithSyncSettingsContent, on: bool) {
        let key = match self {
            Kind::Settings => &mut sync.settings,
            Kind::Keymap => &mut sync.keymap,
            Kind::Snippets => &mut sync.snippets,
            Kind::Themes => &mut sync.themes,
        };
        *key = Some(on);
    }
}

/// Writes `zenith.sync.<kind>`; the checkbox follows the setting once it changes.
fn write_kind(kind: Kind, on: bool, cx: &mut App) {
    update_settings_file(<dyn fs::Fs>::global(cx), cx, move |content, _| {
        kind.set(
            content
                .zenith
                .get_or_insert_default()
                .sync
                .get_or_insert_default(),
            on,
        );
    });
}

impl SettingsSyncModal {
    /// The four kind checkboxes as one labelled group. `tab` is the tab index of the first one;
    /// the rest follow it.
    pub(super) fn kind_checkboxes(&self, tab: isize, cx: &App) -> AnyElement {
        let settings = *SyncSettings::get_global(cx);
        let syncing = *self.sync.read(cx).status() == Status::Syncing;
        let boxes = Kind::ALL.into_iter().zip(tab..).map(|(kind, tab)| {
            let state = if kind.is_on(&settings) {
                ToggleState::Selected
            } else {
                ToggleState::Unselected
            };
            div()
                .debug_selector(|| kind.id().into())
                .child(
                    ZCheckbox::new(kind.id(), state)
                        .label(kind.label())
                        .tab_index(tab)
                        .on_click(move |state, _, cx| {
                            write_kind(kind, *state == ToggleState::Selected, cx)
                        }),
                )
                .into_any_element()
        });
        // The group's name is its `aria_label`; the caption is plain text, not a node of its own,
        // so a screen reader does not say it twice. Focus inside the group is `kinds_focus`
        // (not a Tab stop), so the dialog can tell when the checkboxes go away under it. The
        // group sits in a card, as the welcome's rows do.
        let colors = cx.theme().colors();
        let field = tokens::bg_field(cx);
        let caption = tokens::readable_on(colors.text_muted, field);
        v_flex()
            .id("zenith-settings-sync-kinds")
            .track_focus(&self.kinds_focus)
            .role(Role::Group)
            .aria_label(GROUP_LABEL)
            .when(syncing, |group| group.aria_description(SYNCING_NOTE))
            .gap(px(8.))
            .px(px(12.))
            .py(px(10.))
            .bg(field)
            .border_1()
            .border_color(colors.border_variant)
            .rounded(tokens::R_CARD)
            .child(
                Label::new(GROUP_LABEL)
                    .size(LabelSize::Custom(tokens::FS_SMALL))
                    .color(Color::Custom(caption)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x(px(18.))
                    .gap_y(px(8.))
                    .children(boxes),
            )
            .into_any_element()
    }

    /// Whether the kind checkboxes show: connected to GitHub, or linked and signed in (a run
    /// holds the client, so `login` is `None` then). A state file alone, with no sign-in, shows
    /// nothing.
    pub(super) fn kinds_shown(&self, cx: &App) -> bool {
        let sync = self.sync.read(cx);
        sync.login().is_some() || sync.linked()
    }

    /// The page of the gist this Mac is linked to; `None` without a gist, while sync is off and
    /// while this Mac is not signed in to the linked account.
    pub(super) fn gist_link_target(&self, cx: &App) -> Option<String> {
        let sync = self.sync.read(cx);
        sync.linked()
            .then(|| sync.gist_id())
            .flatten()
            .and_then(gist_page)
    }

    fn open_gist(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.gist_link_target(cx) {
            cx.open_url(&url);
        }
    }

    /// `Open gist`: a link for a screen reader, a Tab stop, Enter and Space open it.
    pub(super) fn gist_link(&self, tab: isize, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors();
        // The accent text must read on the dialog's own surface, as it does in a `ZButton` link.
        let accent = tokens::readable_on(colors.text_accent, colors.background);
        h_flex()
            .child(
                div()
                    .debug_selector(|| OPEN_GIST_ID.into())
                    .id(OPEN_GIST_ID)
                    .role(Role::Link)
                    .aria_label(OPEN_GIST_LABEL)
                    .aria_description(OPEN_GIST_HINT)
                    // gpui applies the div's tab settings only to a handle it made itself.
                    .track_focus(&self.open_github_focus.clone().tab_index(tab).tab_stop(true))
                    .tab_index(tab)
                    .focus_ring(tokens::R_CTL, cx)
                    .cursor_pointer()
                    .px(px(4.))
                    .py(px(2.))
                    // Enter also dispatches the base keymap's menu::Confirm; handled here, as
                    // `ZButton` does. Space comes through `on_click` (a focused div clicks on it).
                    .on_action(cx.listener(|this, _: &menu::Confirm, _, cx| this.open_gist(cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.open_gist(cx)))
                    .child(
                        h_flex()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(tokens::FS_SMALL)
                                    .text_color(accent)
                                    // Always underlined, as `Details` is: a link must not differ
                                    // from the text around it by colour alone.
                                    .underline()
                                    .child(OPEN_GIST_TEXT),
                            )
                            // Decorative: the label says where the link goes.
                            .child(
                                Icon::new(IconName::ArrowUpRight)
                                    .size(IconSize::XSmall)
                                    .color(Color::Custom(accent)),
                            ),
                    ),
            )
            .into_any_element()
    }
}
