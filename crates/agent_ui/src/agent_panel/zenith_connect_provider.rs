//! Zenith: "Connect a model provider" (mockup 70, "No provider") in place of the welcome card
//! for Zed's own AI. A new thread shows it while no provider can answer.

use gpui::{Action as _, App, Context, Entity, IntoElement, ParentElement as _, Styled as _};
use language_model::{LanguageModelRegistry, ZED_CLOUD_PROVIDER_ID};
use ui::{ActiveTheme as _, IconName, div};
use zenith_ui::{EmptyState, ZButton};

use super::{AgentPanel, BaseView, UserStore};

/// Draws the panel again when a provider appears or goes away.
pub(super) fn follow_providers(user_store: &Entity<UserStore>, cx: &mut Context<AgentPanel>) {
    let registry = LanguageModelRegistry::global(cx);
    cx.subscribe(&registry, |_, _, _: &language_model::Event, cx| cx.notify())
        .detach();
    cx.observe(user_store, |_, _, cx| cx.notify()).detach();
}

impl AgentPanel {
    pub(super) fn zenith_needs_provider(&self, cx: &App) -> bool {
        let BaseView::AgentThread { conversation_view } = &self.base_view else {
            return false;
        };
        let Some(thread) = conversation_view.read(cx).as_native_thread(cx) else {
            return false;
        };
        // The free plan of a Zed account has no models.
        let free_plan = self.user_store.read(cx).is_on_free_plan();
        thread.read(cx).is_empty()
            && !LanguageModelRegistry::read_global(cx)
                .providers()
                .iter()
                .any(|provider| {
                    provider.is_authenticated(cx)
                        && !(free_plan && provider.id() == ZED_CLOUD_PROVIDER_ID)
                })
    }

    pub(super) fn zenith_connect_provider(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.zenith_needs_provider(cx).then(|| {
            div().bg(cx.theme().colors().panel_background).child(
                EmptyState::new(IconName::ZenithKey, "Connect a model provider")
                    .description("The agent needs a provider before it can answer.")
                    .action(
                        ZButton::primary("configure-provider", "Configure provider").on_click(
                            |_, window, cx| {
                                window.dispatch_action(
                                    zed_actions::agent::OpenSettings.boxed_clone(),
                                    cx,
                                );
                            },
                        ),
                    ),
            )
        })
    }
}
