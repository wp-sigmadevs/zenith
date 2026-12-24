//! Status bar order from the design boards (UI-05): problems and agent on the left;
//! interpreter, cursor, encoding, line ending, indent on the right.

use std::any::TypeId;

use gpui::App;
use workspace::ZenithStatusOrder;

pub fn order() -> ZenithStatusOrder {
    let mut left = vec![TypeId::of::<diagnostics::items::DiagnosticIndicator>()];
    #[cfg(feature = "trust")]
    left.insert(0, TypeId::of::<zenith_trust::RestrictedStatus>());
    #[cfg(feature = "agent_review")]
    left.push(TypeId::of::<zenith_agent_review::AgentStatus>());
    #[cfg(feature = "navbar")]
    left.push(TypeId::of::<zenith_navbar::NavBar>());

    let mut right = Vec::new();
    #[cfg(feature = "php")]
    right.push(TypeId::of::<zenith_php_tools::PhpStatus>());
    right.extend([
        TypeId::of::<go_to_line::cursor_position::CursorPosition>(),
        TypeId::of::<encoding_selector::ActiveBufferEncoding>(),
        TypeId::of::<line_ending_selector::LineEndingIndicator>(),
    ]);
    #[cfg(feature = "look")]
    right.push(TypeId::of::<zenith_look::IndentIndicator>());
    #[cfg(feature = "settings_sync")]
    right.push(TypeId::of::<zenith_settings_sync::SyncStatusItem>());
    ZenithStatusOrder { left, right }
}

pub fn init(cx: &mut App) {
    cx.set_global(order());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cursor_before_encoding_before_line_ending() {
        let right = order().right;
        let pos = |t: TypeId| right.iter().position(|r| *r == t).unwrap();
        assert!(
            pos(TypeId::of::<go_to_line::cursor_position::CursorPosition>())
                < pos(TypeId::of::<encoding_selector::ActiveBufferEncoding>())
        );
        assert!(
            pos(TypeId::of::<encoding_selector::ActiveBufferEncoding>())
                < pos(TypeId::of::<line_ending_selector::LineEndingIndicator>())
        );
    }

    #[test]
    fn test_problems_first_on_the_left() {
        // The Restricted badge (when built in) comes before it.
        let first = usize::from(cfg!(feature = "trust"));
        assert_eq!(
            order().left[first],
            TypeId::of::<diagnostics::items::DiagnosticIndicator>()
        );
    }

    #[cfg(feature = "settings_sync")]
    #[test]
    fn test_sync_item_rightmost() {
        assert_eq!(
            order().right.last(),
            Some(&TypeId::of::<zenith_settings_sync::SyncStatusItem>())
        );
    }

    #[cfg(feature = "trust")]
    #[test]
    fn test_restricted_badge_first_on_the_left() {
        assert_eq!(
            order().left[0],
            TypeId::of::<zenith_trust::RestrictedStatus>()
        );
    }
}
