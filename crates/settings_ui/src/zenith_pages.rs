//! Zenith's own rows in the settings window. Each section is one function that `page_data.rs`
//! lists in a single line, so upstream's file stays untouched apart from that line.

use crate::{SettingField, SettingItem, SettingsPageItem, USER};

/// Window & Layout: the tool window rails' name labels (`zenith.rails.labels`).
pub(crate) fn rails_section() -> [SettingsPageItem; 2] {
    [
        SettingsPageItem::SectionHeader("Tool Window Rails"),
        SettingsPageItem::SettingItem(SettingItem {
            title: "Show names under tool window icons",
            description: "Show each tool window's name under its icon in the rails down the sides of the window. Off by default: icons only, with the name in the tooltip.",
            field: Box::new(SettingField {
                organization_override: None,
                json_path: Some("zenith.rails.labels"),
                pick: |settings_content| {
                    settings_content
                        .zenith
                        .as_ref()?
                        .rails
                        .as_ref()?
                        .labels
                        .as_ref()
                },
                write: |settings_content, value, _| {
                    settings_content
                        .zenith
                        .get_or_insert_default()
                        .rails
                        .get_or_insert_default()
                        .labels = value;
                },
            }),
            metadata: None,
            files: USER,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use settings::SettingsStore;

    fn labels_item() -> SettingItem {
        match rails_section().into_iter().nth(1) {
            Some(SettingsPageItem::SettingItem(item)) => item,
            _ => panic!("the second row is the setting"),
        }
    }

    /// The row reads the shipped default (off) and writes `zenith.rails.labels`.
    #[gpui::test]
    fn test_rail_labels_row_is_off_by_default_and_writes_its_key(cx: &mut gpui::TestAppContext) {
        let item = labels_item();
        assert_eq!(item.title, "Show names under tool window icons");
        assert_eq!(item.files, USER, "a user-file-only row");
        let field = item.field.as_any().downcast_ref::<SettingField<bool>>();
        let field = field.expect("a bool field");
        assert_eq!(field.json_path, Some("zenith.rails.labels"));
        cx.update(|cx| {
            let store = SettingsStore::new(cx, &settings::default_settings());
            assert_eq!((field.pick)(store.raw_default_settings()), Some(&false));
            let mut content = settings::SettingsContent::default();
            (field.write)(&mut content, Some(true), cx);
            assert_eq!((field.pick)(&content), Some(&true));
        });
    }
}
