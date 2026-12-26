//! Zenith: a tab where Claude Code was running when the app quit offers to continue that session
//! (mockup 36c). Nothing resumes by itself.
//!
//! Claude Code keeps `<config>/sessions/<pid>.json` for each running process. That file is not
//! documented: without it, or when it looks different, the button opens Claude Code's own list.
//! The session is saved next to the tab's old text, see `zenith_restore_text`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{AnyElement, App, Context, Entity, Focusable as _, Role, Stateful, Window};
use serde::{Deserialize, Serialize};
use ui::prelude::*;
use zed_actions::zenith_terminal::{DismissSession, ResumeSession};
use zenith_ui::{ZButton, ZButtonVariant, tokens};

use crate::{TerminalView, zenith_agent_tab, zenith_restore_text};

const MAX_RECORD_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Session {
    /// `None`: Claude Code was running, but not which session.
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    /// Something was asked in it, by Claude Code's own record.
    #[serde(skip)]
    pub prompted: bool,
}

impl Session {
    /// Read back from disk: the id goes into a command and the name onto the screen.
    pub(crate) fn from_json(json: &str) -> Option<Self> {
        let session: Self = serde_json::from_str(json).ok()?;
        Some(Self {
            id: session.id.filter(|id| is_uuid(id)),
            name: zenith_agent_tab::sanitize(&session.name),
            prompted: true,
        })
    }

    pub(crate) fn tab_label(&self) -> String {
        if self.name.is_empty() {
            "claude".into()
        } else {
            format!("claude · {}", self.name)
        }
    }

    /// Nothing was asked in this session yet. Claude Code then has no conversation file
    /// (`<config>/projects/<folder>/<id>.jsonl`) and cannot resume it. Both signs must agree: if
    /// Claude Code changes one of them, the offer stays.
    pub(crate) fn is_unused(&self, config: &Path) -> bool {
        if self.prompted {
            return false;
        }
        let (Some(id), Ok(folders)) = (&self.id, fs::read_dir(config.join("projects"))) else {
            return false;
        };
        let file = format!("{id}.jsonl");
        !folders
            .flatten()
            .any(|folder| folder.path().join(&file).exists())
    }

    fn command(&self) -> String {
        match &self.id {
            Some(id) => format!("claude --resume {id}"),
            None => "claude --resume".into(),
        }
    }
}

fn is_uuid(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(index, character)| match index {
            8 | 13 | 18 | 23 => character == '-',
            _ => character.is_ascii_hexdigit(),
        })
}

/// What Claude Code writes about one running process, as far as it is used here.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    pid: u32,
    session_id: String,
    #[serde(default)]
    name: String,
    prompted_at: Option<serde::de::IgnoredAny>,
}

#[cfg(test)]
pub(crate) struct TestConfigDir(pub PathBuf);

#[cfg(test)]
impl gpui::Global for TestConfigDir {}

pub(crate) fn config_dir(_cx: &App) -> Option<PathBuf> {
    #[cfg(test)]
    return Some(_cx.try_global::<TestConfigDir>()?.0.clone());
    #[cfg(not(test))]
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(dirs::home_dir()?.join(".claude")))
}

fn read_record(path: &Path, pid: u32) -> Option<Record> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_RECORD_BYTES {
        return None;
    }
    let record: Record = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    (record.pid == pid && is_uuid(&record.session_id)).then_some(record)
}

/// The Claude Code session in front in this tab. Read now, on the main thread: at quit the
/// process and its record are gone a moment later.
pub(crate) fn running(view: &TerminalView, cx: &App) -> Option<Session> {
    let terminal = view.terminal.read(cx);
    // A record can be left over from a crash, and its number used again.
    if !zenith_agent_tab::runs_claude(&terminal.foreground_program()?) {
        return None;
    }
    let shown = zenith_agent_tab::session_name(view, cx);
    let pid = terminal.pid()?.as_u32();
    let record = config_dir(cx)
        .and_then(|config| read_record(&config.join("sessions").join(format!("{pid}.json")), pid));
    match record {
        Some(record) => Some(Session {
            id: Some(record.session_id),
            prompted: record.prompted_at.is_some(),
            name: shown
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| zenith_agent_tab::sanitize(&record.name)),
        }),
        None => shown.map(|name| Session {
            id: None,
            name,
            prompted: true,
        }),
    }
}

pub(crate) fn resume(view: &mut TerminalView, window: &mut Window, cx: &mut Context<TerminalView>) {
    let Some(session) = zenith_restore_text::take_session(view, cx) else {
        return;
    };
    // First clear what may be typed at the prompt already: to the end of the line, delete it.
    let clear = if cfg!(windows) { "\x1b" } else { "\x05\x15" };
    let input = format!("{clear}{}\r", session.command());
    view.terminal
        .update(cx, |terminal, _| terminal.input(input.into_bytes()));
    window.focus(&view.focus_handle(cx), cx);
}

fn dismiss(view: &mut TerminalView, window: &mut Window, cx: &mut Context<TerminalView>) {
    zenith_restore_text::take_session(view, cx);
    window.focus(&view.focus_handle(cx), cx);
}

pub(crate) trait WithResumeBar {
    fn with_resume_bar(self, view: &TerminalView, cx: &mut Context<TerminalView>) -> AnyElement;
}

impl WithResumeBar for Stateful<gpui::Div> {
    /// The bar is not inside the terminal's element: Enter on a button must not go to the shell.
    fn with_resume_bar(self, view: &TerminalView, cx: &mut Context<TerminalView>) -> AnyElement {
        let session = view
            .terminal
            .read(cx)
            .is_pty()
            .then(|| zenith_restore_text::session(cx.entity_id(), cx).cloned())
            .flatten();
        let Some(session) = session else {
            return self.into_any_element();
        };
        v_flex()
            .size_full()
            .on_action(cx.listener(|view, _: &ResumeSession, window, cx| resume(view, window, cx)))
            .on_action(
                cx.listener(|view, _: &DismissSession, window, cx| dismiss(view, window, cx)),
            )
            .child(div().flex_1().min_h_0().w_full().child(self))
            .child(bar(&session, cx.entity(), cx))
            .into_any_element()
    }
}

fn bar(session: &Session, view: Entity<TerminalView>, cx: &App) -> impl IntoElement {
    let colors = cx.theme().colors();
    let (label, about) = match session.id {
        Some(_) => ("Resume Session", "Claude Code was open in this tab"),
        None => ("Choose Session…", "Claude Code was open in this tab"),
    };
    let rest = if session.id.is_some() && !session.name.is_empty() {
        format!(" was open in this tab · {}", session.name)
    } else {
        " was open in this tab".into()
    };
    let dismissed = view.clone();
    h_flex()
        .id("terminal-resume-bar")
        .debug_selector(|| "terminal-resume-bar".into())
        .role(Role::Group)
        .aria_label(about)
        .flex_none()
        .w_full()
        .h(px(44.))
        .pl(px(14.))
        .pr(px(10.))
        .gap(px(10.))
        .border_t_1()
        .border_color(colors.border_variant)
        .bg(colors.panel_background)
        .child(
            Icon::new(IconName::ZenithBot)
                .size(IconSize::Custom(rems_from_px(15_f32)))
                .color(Color::Custom(tokens::agent_for(cx.theme()))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(rems_from_px(13_f32))
                .text_color(colors.text_muted)
                .child(
                    gpui::StyledText::new(format!("Claude Code{rest}")).with_highlights([(
                        0.."Claude Code".len(),
                        gpui::HighlightStyle {
                            color: Some(colors.text),
                            font_weight: Some(gpui::FontWeight::SEMIBOLD),
                            ..Default::default()
                        },
                    )]),
                ),
        )
        .child(
            ZButton::primary("terminal-resume", label)
                .medium()
                .on_click(move |_, window, cx| {
                    view.update(cx, |view, cx| resume(view, window, cx))
                }),
        )
        .child(
            ZButton::icon_only(
                "terminal-resume-dismiss",
                IconName::Close,
                "Dismiss",
                ZButtonVariant::Ghost,
            )
            .on_click(move |_, window, cx| {
                dismissed.update(cx, |view, cx| dismiss(view, window, cx))
            }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "3f2a91c4-0b1d-4e2f-8a3b-5c6d7e8f9a0b";

    #[test]
    fn only_a_real_id_gets_into_the_command() {
        let read = |id: &str| {
            Session::from_json(&format!(r#"{{"id":"{id}","name":"a\\u001b[2Jb"}}"#)).unwrap()
        };
        assert_eq!(read(ID).command(), format!("claude --resume {ID}"));
        assert!(!read(ID).name.contains('\x1b'));
        for id in [
            "",
            "x; rm file",
            "3f2a91c4-0b1d-4e2f-8a3b-5c6d7e8f9a0;",
            "é",
        ] {
            assert_eq!(read(id).command(), "claude --resume");
        }
        assert_eq!(Session::from_json("no json"), None);
    }

    #[test]
    fn a_session_is_unused_only_when_both_signs_agree() {
        let config = tempfile::tempdir().unwrap();
        let session = |id: Option<&str>, prompted| Session {
            id: id.map(Into::into),
            name: String::new(),
            prompted,
        };
        let unused = |id, prompted| session(id, prompted).is_unused(config.path());
        assert!(!unused(Some(ID), false), "no projects folder");
        let folder = config.path().join("projects/demo");
        fs::create_dir_all(&folder).unwrap();
        assert!(unused(Some(ID), false));
        assert!(!unused(Some(ID), true));
        assert!(!unused(None, false));
        fs::write(folder.join(format!("{ID}.jsonl")), "").unwrap();
        assert!(!unused(Some(ID), false));

        let path = config.path().join("7.json");
        for (field, prompted) in [("", false), (r#","promptedAt":1798270470478"#, true)] {
            fs::write(&path, format!(r#"{{"pid":7,"sessionId":"{ID}"{field}}}"#)).unwrap();
            let record = read_record(&path, 7).unwrap();
            assert_eq!(record.prompted_at.is_some(), prompted);
        }
    }

    #[test]
    fn a_record_must_belong_to_the_process() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("7.json");
        let write = |pid: u32, id: &str| {
            let json = format!(r#"{{"pid":{pid},"sessionId":"{id}","name":"n","new":[1]}}"#);
            fs::write(&path, json).unwrap();
        };
        write(7, ID);
        assert_eq!(read_record(&path, 7).unwrap().session_id, ID);
        assert!(read_record(&path, 8).is_none());
        write(7, "$(id)");
        assert!(read_record(&path, 7).is_none());
        assert!(read_record(&dir.path().join("8.json"), 8).is_none());
    }
}
