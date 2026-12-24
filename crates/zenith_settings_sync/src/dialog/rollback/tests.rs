use std::cell::Cell;

use super::*;

const SHOWN: Rollback = Rollback {
    remote: 40,
    seen: 42,
};
const DATE: &str = "2026-12-15T10:00:00Z";
const GIST: &str = "aa5a315d61ae9438b18d";

fn model() -> RollbackModel {
    RollbackModel::new(SHOWN, Some(DATE), Some(GIST))
}

fn printable(text: &str) -> bool {
    text.chars().all(|ch| matches!(ch, ' '..='~'))
}

#[test]
fn headline_names_the_versions_and_the_date() {
    assert_eq!(model().shown(), SHOWN);
    assert_eq!(
        model().headline(),
        "The copy on GitHub is version 40, saved 2026-12-15T10:00:00Z. This Mac has already \
seen version 42."
    );
    assert_eq!(
        RollbackModel::new(SHOWN, None, None).headline(),
        "The copy on GitHub is version 40. This Mac has already seen version 42."
    );
}

#[test]
fn a_date_that_is_not_printable_ascii_is_dropped() {
    let long = "1".repeat(33);
    let hostile = [
        "2026-12-15\n10:00:00Z",
        "2026-12-15\u{202E}10:00:00Z",
        "2026-12-15\u{200B}10:00:00Z",
        "\u{FF12}\u{FF10}\u{FF12}\u{FF16}",
        "2026-12-15T10:00:00Z\u{7f}",
        "",
        long.as_str(),
    ];
    for date in hostile {
        let model = RollbackModel::new(SHOWN, Some(date), Some(GIST));
        assert_eq!(
            model.headline(),
            RollbackModel::new(SHOWN, None, Some(GIST)).headline(),
            "{date:?}"
        );
    }
    // The longest allowed date stays.
    let longest = "1".repeat(32);
    let model = RollbackModel::new(SHOWN, Some(&longest), None);
    assert!(model.headline().contains(&format!("saved {longest}.")));
}

#[test]
fn every_text_is_printable_ascii() {
    let model = model();
    let mut texts = vec![
        model.headline(),
        TITLE.into(),
        WARNING.into(),
        STALE_NOTE.into(),
    ];
    texts.extend(
        model
            .buttons()
            .iter()
            .map(|button| button.label().to_string()),
    );
    for text in texts {
        assert!(printable(&text), "{text:?}");
    }
}

#[test]
fn the_link_needs_a_real_gist_id() {
    assert_eq!(
        model().link(),
        Some("https://gist.github.com/aa5a315d61ae9438b18d")
    );
    assert_eq!(model().buttons()[0], Button::OpenGist);
    for id in [
        "aa5a/../x",
        "aa5a?x=1",
        "aa5a#frag",
        "aa5a b",
        "AA5A315D",
        "",
        "evil.example/x",
    ] {
        let model = RollbackModel::new(SHOWN, Some(DATE), Some(id));
        assert_eq!(model.link(), None, "{id:?}");
        assert_eq!(
            model.buttons(),
            [Button::NotNow, Button::KeepLocal, Button::UseAnyway],
            "{id:?}"
        );
    }
    let none = RollbackModel::new(SHOWN, Some(DATE), None);
    assert_eq!(none.link(), None);
}

#[test]
fn not_now_is_the_default_and_use_it_anyway_is_the_danger() {
    let model = model();
    assert_eq!(model.default_button(), Button::NotNow);
    assert_eq!(Button::NotNow.role(), Role::Primary);
    assert_eq!(Button::UseAnyway.role(), Role::Danger);
    assert_eq!(Button::OpenGist.role(), Role::Link);
    assert_eq!(
        model.buttons(),
        [
            Button::OpenGist,
            Button::NotNow,
            Button::KeepLocal,
            Button::UseAnyway
        ]
    );
    assert!(model.enabled(Button::NotNow) && model.enabled(Button::UseAnyway));
}

#[test]
fn only_the_first_click_of_use_it_anyway_acts() {
    let mut model = model();
    let calls = Cell::new(0);
    let accept = |_| {
        calls.set(calls.get() + 1);
        true
    };
    assert_eq!(model.use_it_anyway(accept), Answer::Accepted);
    assert_eq!(model.use_it_anyway(accept), Answer::Ignored);
    assert_eq!(model.use_it_anyway(accept), Answer::Ignored);
    assert_eq!(calls.get(), 1);
    assert!(!model.enabled(Button::UseAnyway));
    assert!(model.enabled(Button::NotNow));
    assert_eq!(model.note(), None);
}

#[test]
fn the_accept_is_for_the_versions_shown_and_no_others() {
    // The runtime accepts only the rollback it still holds; this stands in for it.
    let held = Rollback {
        remote: 41,
        seen: 42,
    };
    let mut model = model();
    let given = Cell::new(None);
    let answer = model.use_it_anyway(|shown| {
        given.set(Some(shown));
        shown == held
    });
    assert_eq!(given.get(), Some(SHOWN));
    assert_eq!(answer, Answer::Stale);
    // Same versions held: accepted.
    let mut same = model_with(SHOWN);
    assert_eq!(same.use_it_anyway(|shown| shown == SHOWN), Answer::Accepted);
}

fn model_with(shown: Rollback) -> RollbackModel {
    RollbackModel::new(shown, Some(DATE), Some(GIST))
}

#[test]
fn a_refused_accept_makes_the_dialog_stale() {
    let mut model = model();
    assert_eq!(model.use_it_anyway(|_| false), Answer::Stale);
    assert_eq!(model.note(), Some(STALE_NOTE));
    assert_eq!(model.default_button(), Button::NotNow);
    assert!(!model.enabled(Button::UseAnyway));
    let calls = Cell::new(0);
    assert_eq!(
        model.use_it_anyway(|_| {
            calls.set(1);
            true
        }),
        Answer::Ignored
    );
    assert_eq!(calls.get(), 0);
}

#[test]
fn a_changed_rollback_makes_the_model_stale() {
    let mut model = model();
    assert!(!model.check(Some(SHOWN)));
    assert_eq!(model.note(), None);
    for current in [
        None,
        Some(Rollback {
            remote: 41,
            seen: 42,
        }),
        Some(Rollback {
            remote: 40,
            seen: 43,
        }),
    ] {
        let mut model = model_with(SHOWN);
        assert!(model.check(current), "{current:?}");
        assert_eq!(model.note(), Some(STALE_NOTE));
        assert!(!model.enabled(Button::UseAnyway));
        assert_eq!(model.use_it_anyway(|_| true), Answer::Ignored);
    }
    // Once stale it stays stale, even if the old versions come back.
    let mut model = model_with(SHOWN);
    model.check(None);
    assert!(model.check(Some(SHOWN)));
}

fn copy_of(text: &str) -> CopyId {
    CopyId::of(&crate::test_support::remote(&[("settings.json", text)], 40))
}

#[test]
fn the_accept_gets_the_copy_the_model_is_bound_to() {
    let copy = copy_of("{}");
    let mut bound = model().with_copy(copy.clone());
    let given = std::cell::RefCell::new(None);
    let answer = bound.use_it_anyway_copy(|shown, copy| {
        *given.borrow_mut() = Some((shown, copy.clone()));
        true
    });
    assert_eq!(answer, Answer::Accepted);
    assert_eq!(given.take(), Some((SHOWN, copy)));
    // The first click only.
    assert_eq!(bound.use_it_anyway_copy(|_, _| true), Answer::Ignored);
}

#[test]
fn a_model_without_a_copy_accepts_nothing() {
    let mut unbound = model();
    let calls = Cell::new(0);
    let answer = unbound.use_it_anyway_copy(|_, _| {
        calls.set(calls.get() + 1);
        true
    });
    assert_eq!(answer, Answer::Stale);
    assert_eq!(calls.get(), 0, "the accept is not even asked");
    assert_eq!(unbound.note(), Some(STALE_NOTE));
}

#[test]
fn another_copy_at_the_same_versions_makes_the_model_stale() {
    let (a, b) = (copy_of("{}"), copy_of("{}"));
    assert_ne!(a, b);
    let mut same = model().with_copy(a.clone());
    assert!(!same.check_held(Some((SHOWN, &a))));
    assert_eq!(same.note(), None);

    let mut other = model().with_copy(a.clone());
    assert!(other.check_held(Some((SHOWN, &b))));
    assert_eq!(other.note(), Some(STALE_NOTE));
    assert!(!other.enabled(Button::UseAnyway));
    assert_eq!(other.use_it_anyway_copy(|_, _| true), Answer::Ignored);

    // Other versions, or nothing held, are stale too; and it stays so.
    for current in [
        None,
        Some((
            Rollback {
                remote: 41,
                seen: 42,
            },
            &a,
        )),
    ] {
        let mut model = model().with_copy(a.clone());
        assert!(model.check_held(current), "{current:?}");
    }
    let mut stays = model().with_copy(a.clone());
    stays.check_held(Some((SHOWN, &b)));
    assert!(stays.check_held(Some((SHOWN, &a))));
}

fn names(blocked: &[&str]) -> Vec<String> {
    blocked.iter().map(|path| path.to_string()).collect()
}

#[test]
fn keep_is_secondary_before_use_it_anyway() {
    let copy = copy_of("{}");
    let mut model = model().with_copy(copy.clone());
    assert_eq!(Button::KeepLocal.label(), "Keep this Mac's copy");
    assert_eq!(Button::KeepLocal.role(), Role::Secondary);
    assert_eq!(
        model.buttons(),
        [
            Button::OpenGist,
            Button::NotNow,
            Button::KeepLocal,
            Button::UseAnyway
        ]
    );
    // Not now stays the default; Keep is on and acts through the copy shown.
    assert_eq!(model.default_button(), Button::NotNow);
    assert!(model.enabled(Button::KeepLocal));
    let given = std::cell::RefCell::new(None);
    let answer = model.keep_this_mac(|shown, copy| {
        *given.borrow_mut() = Some((shown, copy.clone()));
        true
    });
    assert_eq!(answer, Answer::Accepted);
    assert_eq!(given.take(), Some((SHOWN, copy)));
    assert_eq!(model.pressed(), Some(Button::KeepLocal));
    // A model without a copy keeps nothing: stale, and the closure is never asked.
    let calls = Cell::new(0);
    let answer = self::model().keep_this_mac(|_, _| {
        calls.set(1);
        true
    });
    assert_eq!(answer, Answer::Stale);
    assert_eq!(calls.get(), 0);
}

#[test]
fn one_answer_per_dialog() {
    type Press = fn(&mut RollbackModel, &Cell<u32>) -> Answer;
    let presses: [(Button, Press); 2] = [
        (Button::KeepLocal, |model, calls| {
            model.keep_this_mac(|_, _| {
                calls.set(calls.get() + 1);
                true
            })
        }),
        (Button::UseAnyway, |model, calls| {
            model.use_it_anyway_copy(|_, _| {
                calls.set(calls.get() + 1);
                true
            })
        }),
    ];
    for (first, press_first) in presses {
        for (second, press_second) in presses {
            let mut model = model().with_copy(copy_of("{}"));
            let calls = Cell::new(0);
            assert_eq!(press_first(&mut model, &calls), Answer::Accepted);
            let answer = press_second(&mut model, &calls);
            assert_eq!(answer, Answer::Ignored, "{second:?} after {first:?}");
            assert_eq!(calls.get(), 1, "{second:?} after {first:?}");
            assert_eq!(model.pressed(), Some(first));
            assert!(!model.enabled(Button::KeepLocal) && !model.enabled(Button::UseAnyway));
        }
        // Not now answered first: neither of the others is accepted.
        let mut model = model().with_copy(copy_of("{}"));
        model.not_now();
        let calls = Cell::new(0);
        assert_eq!(press_first(&mut model, &calls), Answer::Ignored);
        assert_eq!(calls.get(), 0, "{first:?} after Not now");
        assert_eq!(model.pressed(), Some(Button::NotNow));
    }
    // And after Keep or Use it anyway, Not now does not replace the answer.
    let mut model = model().with_copy(copy_of("{}"));
    assert_eq!(model.keep_this_mac(|_, _| true), Answer::Accepted);
    model.not_now();
    assert_eq!(model.pressed(), Some(Button::KeepLocal));
}

#[test]
fn blocked_keep_is_off_and_says_why() {
    let copy = copy_of("{}");
    assert_eq!(model().keep_note(), None);
    let cases = [
        (
            names(&["settings.json"]),
            "Keep this Mac's copy is off: settings.json here can't safely replace the older copy.",
        ),
        (
            names(&["keymap.json"]),
            "Keep this Mac's copy is off: keymap.json here can't safely replace the older copy.",
        ),
        (
            names(&["keymap.json", "settings.json"]),
            "Keep this Mac's copy is off: settings.json and keymap.json here can't safely replace the \
older copy.",
        ),
    ];
    for (blocked, note) in cases {
        let mut model = model().with_copy(copy.clone()).with_keep_blocked(&blocked);
        assert_eq!(model.keep_note().as_deref(), Some(note), "{blocked:?}");
        assert!(!model.enabled(Button::KeepLocal), "{blocked:?}");
        // Off is not stale, and the other answers stay.
        assert_eq!(model.note(), None);
        assert!(model.enabled(Button::UseAnyway) && model.enabled(Button::NotNow));
        let calls = Cell::new(0);
        let answer = model.keep_this_mac(|_, _| {
            calls.set(1);
            true
        });
        assert_eq!(answer, Answer::Ignored);
        assert_eq!(calls.get(), 0, "{blocked:?}: keep is not even asked");
        assert_eq!(model.pressed(), None);
        assert_eq!(model.note(), None);
    }
    // A path the note does not name still turns Keep off, and its text never shows.
    let odd = names(&["evil\n.json"]);
    let model = model().with_copy(copy).with_keep_blocked(&odd);
    assert!(!model.enabled(Button::KeepLocal));
    assert!(!model.keep_note().unwrap().contains("evil"));
    assert_eq!(
        model.keep_note().as_deref(),
        Some("Keep this Mac's copy is off: Some files can't safely replace the older copy.")
    );
}

#[test]
fn keep_texts_printable_ascii() {
    assert_eq!(
        KEEP_WARNING,
        "Keep this Mac's copy publishes this Mac's settings as the newest copy, and your other \
Macs will follow it. Snippets and themes that are not on this Mac are removed from the gist and \
from your other Macs at their next sync (each Mac keeps a backup). File types this Mac doesn't \
sync keep the older copy."
    );
    assert_eq!(
        KEEP_ARIA,
        "Keep this Mac's copy, publish this Mac's settings as the newest"
    );
    let mut texts = vec![
        KEEP_WARNING.to_owned(),
        KEEP_ARIA.to_owned(),
        Button::KeepLocal.label().to_owned(),
    ];
    for blocked in [
        names(&["settings.json"]),
        names(&["keymap.json"]),
        names(&["settings.json", "keymap.json"]),
        names(&["other"]),
    ] {
        texts.extend(model().with_keep_blocked(&blocked).keep_note());
    }
    assert_eq!(texts.len(), 7);
    for text in texts {
        assert!(printable(&text), "{text:?}");
    }
}
