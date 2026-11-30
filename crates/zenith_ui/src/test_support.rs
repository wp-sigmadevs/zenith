use gpui::{KeyBinding, TestAppContext};
use settings::SettingsStore;

pub(crate) fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        editor::init(cx);
        crate::init(cx);
        cx.bind_keys([
            KeyBinding::new("enter", menu::Confirm, None),
            KeyBinding::new("tab", crate::FocusNextControl, Some("ZenithDialog")),
            KeyBinding::new("shift-tab", crate::FocusPreviousControl, Some("ZenithDialog")),
        ]);
    });
}
