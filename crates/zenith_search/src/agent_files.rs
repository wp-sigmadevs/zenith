//! Which open buffers hold agent edits not yet reviewed. `zenith_agent_review` knows, this
//! crate does not depend on it: the umbrella hands over a function (`set_agent_buffers_source`)
//! and Recent Files asks it once when it opens, to tag those rows "agent".

use std::collections::HashSet;

use gpui::{App, EntityId, Global};
use text::BufferId;

/// The pending agent buffers of the project with this entity id.
pub type AgentBuffersSource = fn(EntityId, &App) -> HashSet<BufferId>;

struct AgentBuffersGlobal(AgentBuffersSource);

impl Global for AgentBuffersGlobal {}

/// Installs the source; without one no row is tagged.
pub fn set_agent_buffers_source(source: AgentBuffersSource, cx: &mut App) {
    cx.set_global(AgentBuffersGlobal(source));
}

pub(crate) fn agent_buffers(project_id: EntityId, cx: &App) -> HashSet<BufferId> {
    cx.try_global::<AgentBuffersGlobal>()
        .map(|source| (source.0)(project_id, cx))
        .unwrap_or_default()
}
