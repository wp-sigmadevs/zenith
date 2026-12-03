//! Customize page: the board's list of 44 px settings rows. Every write goes through the
//! same settings calls as upstream onboarding, minus telemetry (plan 32 req. 3–5, UI-08 D3).

use std::rc::Rc;

use fs::Fs;
use gpui::{Anchor, App, FontWeight, IntoElement, SharedString};
use onboarding::{ImportCursorSettings, ImportVsCodeSettings, basics_page::FEATURED_AGENT_IDS};
use project::{agent_server_store::AllAgentServersSettings, project_settings::ProjectSettings};
use settings::{BaseKeymap, Settings as _, SettingsStore, update_settings_file};
use ui::{ContextMenu, IconPosition, PopoverMenu, Switch, SwitchColor, ToggleState, prelude::*};
use vim_mode_setting::VimModeSetting;
use zenith_ui::{Badge, Select, Tone, ZButton, tokens};

/// Upstream lists Claude and Codex first; the Agents row reads the first one.
const PRIMARY_AGENTS: usize = 2;

const TRUST_ALL_SUB: &str = "Skips the trust prompt for every folder; projects can then run language servers, tasks and MCP servers";

/// One dropdown entry: label, whether it is the current value, what choosing it does.
type Choice = (SharedString, bool, Rc<dyn Fn(&mut App)>);

pub fn render_customize(cx: &mut App) -> impl IntoElement {
    // Page controls start after the nav (1 to 5), as on Plugins and Learn. The two dropdowns
    // are `zenith_ui::Select`, which fixes its own tab index.
    let theme_name = cx.theme().name.clone();
    let themes: Vec<Choice> = theme::ThemeRegistry::global(cx)
        .list_names()
        .into_iter()
        .map(|name| {
            let pick: Rc<dyn Fn(&mut App)> = {
                let name = name.clone();
                Rc::new(move |cx| set_theme(&name, cx))
            };
            (name.clone(), name == theme_name, pick)
        })
        .collect();

    let keymap = *BaseKeymap::get_global(cx);
    let keymaps: Vec<Choice> = KEYMAPS
        .iter()
        .map(|&(label, _, value)| {
            let pick: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| set_base_keymap(value, cx));
            (label.into(), value == keymap, pick)
        })
        .collect();
    let keymap_label = KEYMAPS
        .iter()
        .find(|(_, _, value)| *value == keymap)
        .map_or("Other", |(label, _, _)| label);

    let import = h_flex()
        .gap(px(6.))
        .child(import_button(
            "zenith-welcome-import-vscode",
            "VS Code",
            8,
            |window, cx| {
                window.dispatch_action(Box::new(ImportVsCodeSettings { skip_prompt: false }), cx)
            },
        ))
        .child(import_button(
            "zenith-welcome-import-cursor",
            "Cursor",
            9,
            |window, cx| {
                window.dispatch_action(Box::new(ImportCursorSettings { skip_prompt: false }), cx)
            },
        ));

    let vim = VimModeSetting::get_global(cx).0;
    let trust = ProjectSettings::get_global(cx).session.trust_all_worktrees;

    v_flex()
        .debug_selector(|| "zenith-welcome-rows".into())
        .max_w(px(560.))
        .child(row(
            "Theme",
            Some(theme_name.clone()),
            dropdown("zenith-welcome-theme", "Theme", theme_name, 6, themes),
            cx,
        ))
        .child(row(
            "Base keymap",
            None,
            dropdown(
                "zenith-welcome-keymap",
                "Base keymap",
                keymap_label.into(),
                7,
                keymaps,
            ),
            cx,
        ))
        .child(row(
            "Import settings",
            Some("VS Code or Cursor".into()),
            import,
            cx,
        ))
        .child(row(
            "Vim mode",
            None,
            toggle("zenith-welcome-vim", "Vim mode", None, vim, 10, set_vim),
            cx,
        ))
        .child(row(
            "Trust all projects",
            Some(TRUST_ALL_SUB.into()),
            toggle(
                "zenith-welcome-trust",
                "Trust all projects",
                Some(TRUST_ALL_SUB),
                trust,
                11,
                set_trust_all,
            ),
            cx,
        ))
        .child(row(
            "Agents",
            Some("Claude Agent, Codex".into()),
            agents_control(cx),
            cx,
        ))
}

/// A 44 px settings row: title (and optional sub-label) on the left, `control` on the right.
fn row(
    title: &'static str,
    sub: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .min_h(px(44.))
        .py(px(6.))
        .gap(px(12.))
        .border_b_1()
        .border_color(cx.theme().colors().border)
        .child(
            // The text takes what the control leaves and wraps; the control keeps its size.
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    Label::new(title)
                        .size(LabelSize::Custom(tokens::FS_BASE))
                        .weight(FontWeight::SEMIBOLD),
                )
                .children(sub.map(|sub| {
                    div()
                        .debug_selector(|| format!("zenith-welcome-sub-{title}"))
                        .child(
                            Label::new(sub)
                                .size(LabelSize::Custom(tokens::FS_SMALL))
                                .color(Color::Muted),
                        )
                })),
        )
        .child(div().flex_none().child(control))
}

fn dropdown(
    id: &'static str,
    label: &'static str,
    value: SharedString,
    tab_index: isize,
    choices: Vec<Choice>,
) -> impl IntoElement {
    // `Select` fixes its own tab index at 0, which would put it before the nav. A tab group
    // gives it a place in the page order (`tab_index`) without touching the kit.
    div()
        .id(SharedString::from(format!("{id}-tab-group")))
        .tab_group()
        .tab_index(tab_index)
        .tab_stop(false)
        .child(
            PopoverMenu::new(id)
                .anchor(Anchor::TopRight)
                .trigger(Select::new(
                    SharedString::from(format!("{id}-select")),
                    label,
                    value,
                ))
                .menu(move |window, cx| {
                    let choices = choices.clone();
                    Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                        for (name, selected, pick) in choices {
                            menu =
                                menu.toggleable_entry(name, selected, IconPosition::Start, None, {
                                    move |_, cx| pick(cx)
                                });
                        }
                        menu
                    }))
                }),
        )
}

fn import_button(
    id: &'static str,
    label: &'static str,
    tab_index: isize,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    ZButton::secondary(id, label)
        .icon(IconName::Download)
        .tab_index(tab_index)
        .on_click(move |_, window, cx| on_click(window, cx))
}

fn toggle(
    id: &'static str,
    label: &'static str,
    description: Option<&'static str>,
    on: bool,
    tab_index: isize,
    write: fn(bool, &App),
) -> impl IntoElement {
    div().debug_selector(move || id.into()).child(
        Switch::new(id, ToggleState::from(on))
            .color(SwitchColor::Custom(tokens::rgb(tokens::PRIMARY)))
            .tab_index(tab_index)
            .aria_label(label)
            .when_some(description, |s, d| s.aria_description(d))
            .on_click(move |state, _, cx| match state {
                ToggleState::Selected => write(true, cx),
                ToggleState::Unselected => write(false, cx),
                ToggleState::Indeterminate => {}
            }),
    )
}

/// "Claude found" when the Claude agent is in the user's agent servers, else a way to set one up.
fn agents_control(cx: &App) -> impl IntoElement {
    let claude = FEATURED_AGENT_IDS[..PRIMARY_AGENTS][0];
    let found = cx
        .global::<SettingsStore>()
        .get::<AllAgentServersSettings>(None)
        .contains_key(claude);
    if found {
        Badge::new("Claude found", Tone::Ok).into_any_element()
    } else {
        ZButton::secondary("zenith-welcome-agents", "Set up")
            .tab_index(12)
            .on_click(|_, window, cx| {
                window.dispatch_action(Box::new(zed_actions::agent::OpenSettings), cx)
            })
            .into_any_element()
    }
}

/// Same write as upstream's theme tiles; the chosen theme's own appearance picks the slot.
pub(crate) fn set_theme(name: &SharedString, cx: &App) {
    let name = name.clone();
    let appearance = theme::ThemeRegistry::global(cx)
        .get(&name)
        .map_or(theme::Appearance::Dark, |theme| theme.appearance);
    let system = theme::SystemAppearance::global(cx).0;
    update_settings_file(<dyn Fs>::global(cx), cx, move |setting, _| {
        theme_settings::set_theme(setting, name.to_string(), appearance, system);
    });
}

pub(crate) fn set_base_keymap(keymap: BaseKeymap, cx: &App) {
    update_settings_file(<dyn Fs>::global(cx), cx, move |setting, _| {
        setting.base_keymap = Some(keymap.into());
    });
}

pub(crate) fn set_vim(on: bool, cx: &App) {
    update_settings_file(<dyn Fs>::global(cx), cx, move |setting, _| {
        setting.vim_mode = Some(on);
    });
}

pub(crate) fn set_trust_all(on: bool, cx: &App) {
    update_settings_file(<dyn Fs>::global(cx), cx, move |setting, _| {
        setting.session.get_or_insert_default().trust_all_worktrees = Some(on);
    });
}

/// Upstream's keymap picker; JetBrains is the fork default (`base_keymap` in
/// default.json), upstream's own keymap is labelled "Zenith"; no telemetry.
const KEYMAPS: [(&str, IconName, BaseKeymap); 8] = [
    (
        "JetBrains (default)",
        IconName::EditorJetBrains,
        BaseKeymap::JetBrains,
    ),
    ("Zenith", IconName::Zenith, BaseKeymap::Zed),
    ("VS Code", IconName::EditorVsCode, BaseKeymap::VSCode),
    (
        "Sublime Text",
        IconName::EditorSublime,
        BaseKeymap::SublimeText,
    ),
    ("Atom", IconName::EditorAtom, BaseKeymap::Atom),
    ("Emacs", IconName::EditorEmacs, BaseKeymap::Emacs),
    ("Cursor", IconName::EditorCursor, BaseKeymap::Cursor),
    ("TextMate", IconName::Keyboard, BaseKeymap::TextMate),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_all_sub_label_names_what_projects_can_then_run() {
        assert_eq!(
            TRUST_ALL_SUB,
            "Skips the trust prompt for every folder; projects can then run language servers, tasks and MCP servers"
        );
    }

    #[test]
    fn claude_and_codex_lead_the_agent_list() {
        assert_eq!(
            &FEATURED_AGENT_IDS[..PRIMARY_AGENTS],
            &["claude-acp", "codex-acp"],
            "upstream reordered FEATURED_AGENT_IDS; update PRIMARY_AGENTS",
        );
    }

    #[test]
    fn default_keymap_label_matches_default_settings() {
        let defaults: serde_json::Value =
            settings::parse_json_with_comments(&settings::default_settings())
                .expect("default settings parse");
        let default: BaseKeymap =
            serde_json::from_value(defaults["base_keymap"].clone()).expect("base_keymap parses");
        let labelled: Vec<_> = KEYMAPS
            .iter()
            .filter(|(label, _, _)| label.ends_with("(default)"))
            .map(|(_, _, keymap)| *keymap)
            .collect();
        assert_eq!(labelled, vec![default]);
        assert!(KEYMAPS.iter().all(|(label, _, _)| !label.contains("Zed")));
    }

    // onboarding's lib has `test = false` and its buttons are built inline in render, so
    // pin the labels at source level from here.
    #[test]
    fn onboarding_keymap_buttons_have_no_zed_label() {
        let source = include_str!("../../onboarding/src/basics_page.rs");
        assert!(!source.contains(concat!("ToggleButtonWithIcon::new(\"", "Zed\"")));
        assert!(source.contains(concat!("ToggleButtonWithIcon::new(\"", "Zenith\"")));
    }
}
