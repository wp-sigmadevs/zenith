//! The release notes the What's New page shows, read from `project-docs/docs/release-notes`.
//!
//! [`parse`] accepts exactly what `script/zenith-whats-new-check` accepts (a test compares them):
//! only `### New`, `### Improved` and `### Fixed` of the release body come out, so the draft
//! text, the sources and unknown sections are never shown.

use semver::Version;
use time::{Date, Month};

// Dev builds read the checkout's files; release builds embed them.
util::fs_embed! {
    struct NotesDir,
    crate_relative = "../../project-docs/docs/release-notes/",
    root_relative = "project-docs/docs/release-notes",
    include = ["zenith-v*.md"],
}

/// How many versions the page lists in a release build.
const SHOWN: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    New,
    Improved,
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notes {
    pub released: Date,
    /// Each with its Markdown text, in the order of the file.
    pub sections: Vec<(Section, String)>,
}

/// The newest notes first. A release (`current`) lists versions up to its own, a development
/// build (`None`) lists all.
pub fn list(current: Option<&Version>) -> Vec<(Version, Notes)> {
    let files = NotesDir::iter().filter_map(|name| {
        let version = name.strip_prefix("zenith-v")?.strip_suffix(".md")?;
        let version = Version::parse(version).ok()?;
        let text = NotesDir::get(&name)?.data;
        Some((version, String::from_utf8_lossy(&text).into_owned()))
    });
    list_from(files, current)
}

fn list_from(
    files: impl IntoIterator<Item = (Version, String)>,
    current: Option<&Version>,
) -> Vec<(Version, Notes)> {
    let mut notes: Vec<_> = files
        .into_iter()
        .filter(|(version, _)| current.is_none_or(|current| version <= current))
        .filter_map(|(version, text)| match parse(&text) {
            Some(notes) => Some((version, notes)),
            None => {
                log::warn!("cannot read the release notes of {version}");
                None
            }
        })
        .collect();
    notes.sort_by(|(a, _), (b, _)| b.cmp(a));
    if current.is_some() {
        notes.truncate(SHOWN);
    }
    notes
}

fn parse(text: &str) -> Option<Notes> {
    let mut released = None;
    let mut in_code = false;
    let mut lines = text.split('\n');
    loop {
        let line = lines.next()?;
        if is_fence(line) {
            in_code = !in_code;
        } else if !in_code && is_body_heading(line) {
            break;
        } else if !in_code && line.starts_with("Released:") {
            // A second line is a mistake, not a choice.
            if released.replace(parse_released(line)?).is_some() {
                return None;
            }
        }
    }
    let released = released?;

    let mut sections: Vec<(Section, String)> = Vec::new();
    // The section being read, and whether it has any text yet.
    let mut open: Option<bool> = None;
    let mut size = 0;
    for line in lines {
        let fence = is_fence(line);
        let heading = (!fence && !in_code).then(|| heading_level(line)).flatten();
        if heading == Some(2) {
            break;
        }
        size += line.len() + 1;
        let lower = line.to_ascii_lowercase();
        if (size > 100_000 && !line.is_empty())
            || line.contains("UNVERIFIED")
            || line.contains("![")
            || lower.contains("<img")
        {
            return None;
        }
        if heading.is_some() {
            if open == Some(false) {
                return None;
            }
            open = None;
            let section = match line.trim_end_matches([' ', '\t', '\r']) {
                "### New" => Section::New,
                "### Improved" => Section::Improved,
                "### Fixed" => Section::Fixed,
                _ => continue,
            };
            if sections.iter().any(|(other, _)| *other == section) {
                return None;
            }
            sections.push((section, String::new()));
            open = Some(false);
            continue;
        }
        if fence {
            in_code = !in_code;
        }
        if let (Some(has_text), Some((_, text))) = (&mut open, sections.last_mut()) {
            *has_text |= !fence && !line.trim_matches([' ', '\t', '\r']).is_empty();
            text.push_str(line);
            text.push('\n');
        }
    }
    if in_code || open == Some(false) || sections.is_empty() {
        return None;
    }
    for (_, text) in &mut sections {
        *text = text.trim_matches(['\n', '\r']).to_string();
    }
    Some(Notes { released, sections })
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start_matches(' ');
    line.starts_with("```") || line.starts_with("~~~")
}

fn is_body_heading(line: &str) -> bool {
    line.strip_prefix("## Release body")
        .is_some_and(|rest| rest.trim_ascii().is_empty())
}

/// 1 to 3 for a heading of that level. Deeper headings are text of their section.
fn heading_level(line: &str) -> Option<usize> {
    let line = line.trim_start_matches(' ');
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    ((1..=3).contains(&level) && (rest.is_empty() || rest.starts_with([' ', '\t', '\r'])))
        .then_some(level)
}

/// `Released: 2026-12-24`, a real date.
fn parse_released(line: &str) -> Option<Date> {
    let date = line.strip_prefix("Released: ")?.trim_ascii_end();
    let digits = |range: std::ops::Range<usize>| {
        let part = date.get(range)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse::<u16>().ok())?
    };
    if date.len() != 10 || date.as_bytes()[4] != b'-' || date.as_bytes()[7] != b'-' {
        return None;
    }
    let month = Month::try_from(u8::try_from(digits(5..7)?).ok()?).ok()?;
    let day = u8::try_from(digits(8..10)?).ok()?;
    Date::from_calendar_date(i32::from(digits(0..4)?), month, day).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(version: &str) -> Version {
        Version::parse(version).unwrap()
    }

    fn file(body: &str) -> String {
        format!("# Draft of x\n\nReleased: 2026-12-24\n\n## Release body\n\n{body}")
    }

    #[test]
    fn only_the_three_sections_come_out() {
        let text = "Draft of 2026\n```\nReleased: never\n## Release body\n```\nReleased: 2026-12-24\n\
            ## Release body\nIntro\n### New\n\n**A**\n```sh\n## x\n### Fixed\n```\n#### Deep\n\
            ### Known limits\nLimit\n### Fixed\r\nBug\r\n## Sources\n### Improved\nClaim\n";
        let notes = parse(text).unwrap();
        assert_eq!(notes.released.to_string(), "2026-12-24");
        assert_eq!(
            notes.sections,
            [
                (
                    Section::New,
                    "**A**\n```sh\n## x\n### Fixed\n```\n#### Deep".to_string()
                ),
                (Section::Fixed, "Bug".to_string()),
            ]
        );
    }

    #[test]
    fn a_list_keeps_its_indent() {
        let notes = parse(&file("### New\n\n  - A\n  - B\n")).unwrap();
        assert_eq!(notes.sections, [(Section::New, "  - A\n  - B".to_string())]);
    }

    /// The release check stops a tag whose notes the page could not show, so both must agree.
    #[cfg(unix)]
    #[test]
    #[allow(clippy::disallowed_methods, reason = "a test may wait for a script")]
    fn the_release_check_accepts_the_same_files() {
        let good = file("### New\n\nText\n");
        let date = |date: &str| good.replace("Released: 2026-12-24", date);
        let cases = [
            (good.clone(), true),
            (good.replace('\n', "\r\n"), true),
            (
                file("### New \nA\n### Improved\nB\n### Fixed\nC\n## Sources\n![x](y)\n"),
                true,
            ),
            (file("### Known limits\nA\n### New\nB\n"), true),
            (file("### New\n```\n### New\n## Sources\n```\nA\n"), true),
            (date("Released: 2028-02-29"), true),
            (date("Released: 2026-02-29"), false),
            (date("Released: 2026-13-01"), false),
            (date("Released: 2026-12-00"), false),
            (date("Released: 2026-1-01"), false),
            (date("Released:  2026-12-24"), false),
            (date("Released: 2026-12-24 or so"), false),
            (date("Released: 2026-12-24\nReleased: 2026-12-25"), false),
            (date("```\nReleased: 2026-12-24\n```"), false),
            (date(" Released: 2026-12-24"), false),
            (date(""), false),
            (good.replace("## Release body", "## Body"), false),
            (file("### New\n\n### Fixed\nA\n"), false),
            (file("### New\n```\n```\n"), false),
            (file("### New\nA\n### New\nB\n"), false),
            (file(" ### New\nA\n"), false),
            (file("### News\nA\n"), false),
            (file("Text\n"), false),
            (file("### New\nA\n```\nB\n"), false),
            (file("### New\n![a](b)\n"), false),
            (file("### New\n```\n<IMG src=x>\n```\n"), false),
            (file("### New\nUNVERIFIED\n"), false),
            (file("### New\nA\n  ## Sources\n### New\nB\n"), true),
        ];
        let sized = |size: usize| {
            file(&format!(
                "### New\n{}\n\n## Sources\n",
                "a".repeat(size - 8)
            ))
        };
        let crlf = |body: &str| file(body).replace('\n', "\r\n");
        let more = [
            (file("### New\n~~~\n### New\n~~~\nA\n"), true),
            (crlf("##\n### New\nA\n"), false),
            (crlf("### New\nA\n##\n![a](b)\n"), true),
            // The body starts with the empty line after its heading.
            (sized(99_998), true),
            (sized(99_999), false),
        ];
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let dir = tempfile::tempdir().unwrap();
        for (text, accepted) in cases.into_iter().chain(more) {
            std::fs::write(dir.path().join("zenith-v1.2.3.md"), &text).unwrap();
            let script =
                std::process::Command::new(format!("{root}/script/zenith-whats-new-check"))
                    .arg("1.2.3")
                    .arg(dir.path())
                    .current_dir(root)
                    .output()
                    .unwrap();
            assert_eq!(
                script.status.success(),
                accepted,
                "script: {text:?} {script:?}"
            );
            assert_eq!(parse(&text).is_some(), accepted, "parse: {text:.200?}");
        }
    }

    #[test]
    fn every_file_in_the_repository_can_be_shown() {
        let files = NotesDir::iter().count();
        let all = list(None);
        assert_eq!(all.len(), files);
        for wanted in ["0.2.0-beta.3", "0.2.0-beta.4"] {
            assert!(all.iter().any(|(found, _)| *found == version(wanted)));
        }
    }

    #[test]
    fn a_release_lists_the_newest_five_up_to_itself() {
        let files = || {
            [
                "1.0.0-beta.9",
                "1.0.0-beta.10",
                "1.0.0",
                "0.9.0",
                "0.8.0",
                "0.7.0",
                "1.1.0",
            ]
            .map(|name| (version(name), file("### New\nA\n")))
        };
        let names = |current: Option<&Version>| -> Vec<String> {
            let notes = list_from(files(), current);
            notes.iter().map(|(name, _)| name.to_string()).collect()
        };
        assert_eq!(
            names(Some(&version("1.0.0"))),
            ["1.0.0", "1.0.0-beta.10", "1.0.0-beta.9", "0.9.0", "0.8.0"]
        );
        assert_eq!(names(None).len(), 7);
        assert_eq!(names(None)[0], "1.1.0");
    }
}
