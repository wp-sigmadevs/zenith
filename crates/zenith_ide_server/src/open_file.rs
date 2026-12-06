//! The `openFile` tool: opens one project file in the editor and optionally selects a span of its
//! text. The path goes through the path guard and the file checks first, and the canonical path is
//! what gets opened. The text search runs on a background thread.

use crate::{
    paths_guard,
    tools::{Answer, failure, language_id},
};
use editor::{Editor, SelectionEffects, scroll::Autoscroll};
use gpui::{AnyWindowHandle, AppContext as _, AsyncApp, Entity, WeakEntity};
use project::Project;
use serde_json::{Value, json};
use std::{ops::Range, path::Path};
use workspace::Workspace;

/// The arguments, each checked for its type. A missing optional field takes its default.
struct Args {
    file_path: String,
    preview: bool,
    start_text: Option<String>,
    end_text: Option<String>,
    to_end_of_line: bool,
    frontmost: bool,
}

fn field<'a>(fields: &'a serde_json::Map<String, Value>, name: &str) -> Option<Option<&'a Value>> {
    match fields.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(value) => Some(Some(value)),
    }
}

fn flag(fields: &serde_json::Map<String, Value>, name: &str, default: bool) -> Option<bool> {
    match field(fields, name)? {
        None => Some(default),
        Some(Value::Bool(value)) => Some(*value),
        Some(_) => None,
    }
}

fn text(fields: &serde_json::Map<String, Value>, name: &str) -> Option<Option<String>> {
    match field(fields, name)? {
        None => Some(None),
        Some(Value::String(value)) => Some(Some(value.clone())),
        Some(_) => None,
    }
}

impl Args {
    fn parse(args: &Value) -> Option<Self> {
        let fields = args.as_object()?;
        Some(Self {
            file_path: text(fields, "filePath")??,
            preview: flag(fields, "preview", false)?,
            start_text: text(fields, "startText")?,
            end_text: text(fields, "endText")?,
            to_end_of_line: flag(fields, "selectToEndOfLine", false)?,
            frontmost: flag(fields, "makeFrontmost", true)?,
        })
    }
}

/// The span to select: the first exact match of `start` (empty means none), ending where `end`
/// first matches after it (or at the start match when `end` is missing or not found), and, with
/// `to_end_of_line`, at the next newline or the end of the text.
pub(crate) fn find_span(
    text: &str,
    start: &str,
    end: Option<&str>,
    to_end_of_line: bool,
) -> Option<Range<usize>> {
    if start.is_empty() {
        return None;
    }
    let from = text.find(start)?;
    let mut to = from + start.len();
    if let Some(end) = end.filter(|end| !end.is_empty())
        && let Some(found) = text[to..].find(end)
    {
        to += found + end.len();
    }
    if to_end_of_line {
        to = text[to..].find('\n').map_or(text.len(), |i| to + i);
    }
    Some(from..to)
}

/// Runs the tool. The second part of the answer is the project-relative path of the requested
/// path, set once the path guard has accepted it; the match texts are never logged.
pub(crate) async fn run(
    project: Entity<Project>,
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
    args: &Value,
    cx: &mut AsyncApp,
) -> Answer {
    #[cfg(test)]
    crate::tools::stalled(cx).await;
    let Some(args) = Args::parse(args) else {
        return (failure("invalid arguments"), None);
    };
    let target = match paths_guard::resolve_target(project.clone(), &args.file_path, cx).await {
        Ok(target) => target,
        Err(err) => return (failure(err.message()), None),
    };
    let arg = cx
        .update(|cx| {
            project
                .read(cx)
                .find_project_path(Path::new(&args.file_path), cx)
        })
        .map(|link| link.path.as_unix_str().to_owned());
    let answer = open(&project, &workspace, window, target, &args, cx).await;
    (answer, arg)
}

/// Test hook: runs on the foreground after the background search and before the selection is
/// applied, so a test can edit the buffer in that window.
#[cfg(test)]
pub(crate) struct AfterSearch(pub(crate) std::rc::Rc<dyn Fn(&mut gpui::App)>);

#[cfg(test)]
impl gpui::Global for AfterSearch {}

#[cfg(test)]
fn after_search(cx: &mut AsyncApp) {
    cx.update(|cx| {
        if let Some(hook) = cx.try_global::<AfterSearch>().map(|hook| hook.0.clone()) {
            hook(cx);
        }
    });
}

async fn open(
    project: &Entity<Project>,
    workspace: &WeakEntity<Workspace>,
    window: AnyWindowHandle,
    target: project::ProjectPath,
    args: &Args,
    cx: &mut AsyncApp,
) -> Value {
    const FAILED: &str = "could not open file";
    if let Err(message) = paths_guard::check_file(project, &target, cx).await {
        return failure(message);
    }
    let frontmost = args.frontmost;
    let preview = args.preview;
    let opening = window.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_path_preview(target, None, frontmost, preview, frontmost, window, cx)
        })
    });
    let Ok(Ok(opening)) = opening else {
        return failure(FAILED);
    };
    let Ok(item) = opening.await else {
        return failure(FAILED);
    };
    let Some(editor) = item.downcast::<Editor>() else {
        return failure(FAILED);
    };
    let Some(buffer) = cx.update(|cx| editor.read(cx).buffer().read(cx).as_singleton()) else {
        return failure(FAILED);
    };
    let snapshot = cx.update(|cx| buffer.read(cx).snapshot());
    if let Some(start) = args.start_text.clone() {
        let (end, to_end_of_line, searched) =
            (args.end_text.clone(), args.to_end_of_line, snapshot.clone());
        let span = cx
            .background_spawn(async move {
                find_span(&searched.text(), &start, end.as_deref(), to_end_of_line)
            })
            .await;
        if let Some(span) = span {
            let (from, to) = (
                snapshot.offset_to_point(span.start),
                snapshot.offset_to_point(span.end),
            );
            #[cfg(test)]
            after_search(cx);
            window
                .update(cx, |_, window, cx| {
                    editor.update(cx, |editor, cx| {
                        // The span's offsets belong to `snapshot`; an edit since then would make
                        // them select the wrong text or point past the end of a row.
                        if buffer.read(cx).version() != *snapshot.version() {
                            return;
                        }
                        editor.change_selections(
                            SelectionEffects::scroll(Autoscroll::center()).unfold(),
                            window,
                            cx,
                            |selections| selections.select_ranges([from..to]),
                        );
                    })
                })
                .ok();
        }
    }
    if frontmost {
        return Value::String(format!("Opened file: {}", args.file_path));
    }
    json!({
        "success": true,
        "filePath": args.file_path,
        "languageId": cx.update(|cx| language_id(buffer.read(cx))),
        "lineCount": snapshot.max_point().row + 1,
    })
}
