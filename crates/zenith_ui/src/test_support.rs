use std::{any::Any, sync::Arc};

use gpui::{
    AnyElement, App, AppContext as _, Entity, EventEmitter, FocusHandle, IntoElement, KeyBinding,
    Subscription, TestAppContext, Window, div,
};
use settings::SettingsStore;
use ui::InteractiveElement as _;
use ui_input::{ERASED_EDITOR_FACTORY, ErasedEditor, ErasedEditorEvent};

struct TestText(String);

impl EventEmitter<ErasedEditorEvent> for TestText {}

struct TestErasedEditor {
    text: Entity<TestText>,
    focus: FocusHandle,
}

/// What a real editor sends when the focus leaves it.
pub(crate) fn blur(editor: &Arc<dyn ErasedEditor>, cx: &mut App) {
    let editor = editor
        .as_any()
        .downcast_ref::<TestErasedEditor>()
        .expect("the test editor");
    editor
        .text
        .update(cx, |_, cx| cx.emit(ErasedEditorEvent::Blurred));
}

impl ErasedEditor for TestErasedEditor {
    fn text(&self, cx: &App) -> String {
        self.text.read(cx).0.clone()
    }

    fn set_text(&self, text: &str, _: &mut Window, cx: &mut App) {
        self.text.update(cx, |s, cx| {
            s.0 = text.to_string();
            cx.emit(ErasedEditorEvent::BufferEdited);
        });
    }

    fn clear(&self, _: &mut Window, cx: &mut App) {
        self.text.update(cx, |s, cx| {
            s.0.clear();
            cx.emit(ErasedEditorEvent::BufferEdited);
        });
    }

    fn set_placeholder_text(&self, _: &str, _: &mut Window, _: &mut App) {}
    fn move_selection_to_end(&self, _: &mut Window, _: &mut App) {}
    fn select_all(&self, _: &mut Window, _: &mut App) {}
    fn set_masked(&self, _: bool, _: &mut Window, _: &mut App) {}
    fn set_read_only(&self, _: bool, _: &mut App) {}
    fn set_multiline(&self, _: Option<usize>, _: &mut Window, _: &mut App) {}

    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }

    fn subscribe(
        &self,
        mut callback: Box<dyn FnMut(ErasedEditorEvent, &mut Window, &mut App) + 'static>,
        window: &mut Window,
        cx: &mut App,
    ) -> Subscription {
        window.subscribe(&self.text, cx, move |_, event, window, cx| {
            callback(*event, window, cx)
        })
    }

    fn render(&self, _: &mut Window, _: &App) -> AnyElement {
        div().track_focus(&self.focus).into_any_element()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn new_test_editor(_: &mut Window, cx: &mut App) -> Arc<dyn ErasedEditor> {
    Arc::new(TestErasedEditor {
        text: cx.new(|_| TestText(String::new())),
        focus: cx.focus_handle().tab_stop(true),
    })
}

pub(crate) fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        let _ = ERASED_EDITOR_FACTORY.get_or_init(|| new_test_editor);
        crate::init(cx);
        cx.bind_keys([
            KeyBinding::new("enter", menu::Confirm, None),
            KeyBinding::new("tab", crate::FocusNextControl, Some("ZenithDialog")),
            KeyBinding::new(
                "shift-tab",
                crate::FocusPreviousControl,
                Some("ZenithDialog"),
            ),
        ]);
    });
}
