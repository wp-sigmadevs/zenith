//! The extensions list of one sync run (plan UI-56 56.7a): which ids the next payload lists, what
//! this Mac keeps as its base, and which ids it may offer. Pure: sets in, a verdict out. Nothing
//! here installs or removes an extension; an offer is only an id for the user to look at.
//!
//! Names used below: L the ids installed here that sync (no dev extension), O the other ids the
//! extension store knows (dev, being installed or removed, or an id that is not a valid shape),
//! D the ids uninstalled here while sync was on (memory only), R the list in the remote payload,
//! B `extensions_base` (the ids this Mac saw on the list at its last run), I `extensions_ignored`.
//!
//! L never holds an id of O (a caller that puts one in both still cannot push it), and D means
//! only the ids of D that are not installed now (D - L): an id uninstalled and installed again in
//! one session stays on the list.
//!
//! * added = L - B: the ids installed here since the last run.
//! * R' = sorted((R + added) - (D and B)): an id leaves the list only when it was uninstalled
//!   here and was on the list before (B); an id missing from R alone (another Mac removed it) is
//!   never put back, and an uninstall here of an id that never was on the list changes nothing.
//! * B' = ((B - D) + L) and (L + R'): ids that are neither installed here nor listed are
//!   forgotten, so the base cannot grow past 200 + 200. (`B - D` changes nothing: a D id of B is
//!   gone from R' and so from B' unless it is in L.)
//! * offers = R' - L - O - B' - I - D - snoozed: listed ids this Mac may be asked about. (L is
//!   inside B'.)
//!
//! A list that cannot be kept within the cap of 200 ids (`TooManyHere`, `ListFull`) or no
//! extension store (`None`) changes nothing: R, B and I stay as they were and nothing is offered.
//! The caller saves B' and I' only after the PATCH landed or when none was needed.

use std::collections::BTreeSet;

use crate::files::{MAX_EXTENSIONS, check_extension_id};

pub(crate) mod host;
#[cfg(test)]
mod tests;

/// What this Mac knows about its own extensions, gathered by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LocalExtensions {
    /// L: installed here and syncing. An id that is not a valid shape is dropped, never pushed.
    pub installed: BTreeSet<String>,
    /// O: ids the store knows that never sync (dev, installing or removing, a shape that is not
    /// allowed). They are never listed and never offered.
    pub other: BTreeSet<String>,
    /// D: ids uninstalled here while sync was on.
    pub uninstalled: BTreeSet<String>,
    /// Ids the user put off for this session.
    pub snoozed: BTreeSet<String>,
    /// Ids the user answered `Don't ask for these` for since the last run, oldest first.
    pub ignore: Vec<String>,
}

/// Why the list was left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtSkip {
    /// More than 200 extensions are installed here.
    TooManyHere,
    /// Adding the ids installed here would put more than 200 on the list.
    ListFull,
}

/// The verdict of [`plan_extensions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExtPlan {
    /// The list the next payload carries: R' sorted when it changed, R as it was when not.
    pub remote: Vec<String>,
    /// R' differs from R: the run must send a PATCH.
    pub changed: bool,
    /// B', sorted. Saved after the PATCH landed.
    pub base: Vec<String>,
    /// I', oldest first, at most 200. Saved after the PATCH landed.
    pub ignored: Vec<String>,
    /// Ids to offer, sorted.
    pub offers: Vec<String>,
    pub skip: Option<ExtSkip>,
    /// The full path ran (a store, within the caps): B', I' and the removed ids may be settled.
    /// False for every skipped or no-store verdict, which changes nothing.
    pub applied: bool,
    /// (D - L) and B: the uninstalled ids this run took off the list, so the caller forgets them.
    pub removed: Vec<String>,
}

impl ExtPlan {
    /// Nothing changes: the inputs come back as they were.
    fn unchanged(
        remote: &[String],
        base: &[String],
        ignored: &[String],
        skip: Option<ExtSkip>,
    ) -> Self {
        Self {
            remote: remote.to_vec(),
            changed: false,
            base: base.to_vec(),
            ignored: ignored.to_vec(),
            offers: Vec::new(),
            skip,
            applied: false,
            removed: Vec::new(),
        }
    }
}

/// Decides the list of one run; see the module docs. `local` is `None` when the kind is switched
/// off or there is no extension store: the list is then carried over untouched.
pub(crate) fn plan_extensions(
    local: Option<&LocalExtensions>,
    remote: &[String],
    base: &[String],
    ignored: &[String],
) -> ExtPlan {
    let Some(local) = local else {
        return ExtPlan::unchanged(remote, base, ignored, None);
    };
    let installed: BTreeSet<&str> = local
        .installed
        .iter()
        .map(String::as_str)
        .filter(|id| check_extension_id(id).is_ok() && !local.other.contains(*id))
        .collect();
    if installed.len() > MAX_EXTENSIONS {
        return ExtPlan::unchanged(remote, base, ignored, Some(ExtSkip::TooManyHere));
    }
    let listed: BTreeSet<&str> = remote.iter().map(String::as_str).collect();
    let before: BTreeSet<&str> = base.iter().map(String::as_str).collect();
    // An id uninstalled and installed again in one session is installed: it counts as nothing.
    let uninstalled: BTreeSet<&str> = local
        .uninstalled
        .iter()
        .map(String::as_str)
        .filter(|id| !installed.contains(id))
        .collect();

    let mut next = listed.clone();
    next.extend(installed.difference(&before));
    for id in uninstalled.intersection(&before) {
        next.remove(id);
    }
    if next.len() > MAX_EXTENSIONS {
        return ExtPlan::unchanged(remote, base, ignored, Some(ExtSkip::ListFull));
    }
    // `(B - D) + L` of the module docs is `B + L` here: an id of D and B left `next` above, so
    // only L keeps it, and L is added anyway.
    let kept: BTreeSet<&str> = before
        .iter()
        .chain(&installed)
        .copied()
        .filter(|id| installed.contains(id) || next.contains(id))
        .collect();

    let mut ignored_next = ignored.to_vec();
    for id in &local.ignore {
        if check_extension_id(id).is_ok() && !ignored_next.contains(id) {
            ignored_next.push(id.clone());
        }
    }
    if ignored_next.len() > MAX_EXTENSIONS {
        ignored_next.drain(..ignored_next.len() - MAX_EXTENSIONS);
    }
    // `R' - L` of the module docs needs no term: L is inside `kept`.
    let offers = next
        .iter()
        .copied()
        .filter(|id| {
            !local.other.contains(*id)
                && !kept.contains(id)
                && !ignored_next.iter().any(|ignored| ignored == id)
                && !uninstalled.contains(id)
                && !local.snoozed.contains(*id)
        })
        .map(str::to_string)
        .collect();

    let changed = next != listed;
    ExtPlan {
        remote: if changed {
            next.iter().map(|id| (*id).to_string()).collect()
        } else {
            remote.to_vec()
        },
        changed,
        base: kept.iter().map(|id| (*id).to_string()).collect(),
        ignored: ignored_next,
        offers,
        skip: None,
        applied: true,
        removed: uninstalled
            .intersection(&before)
            .map(|id| (*id).to_string())
            .collect(),
    }
}
