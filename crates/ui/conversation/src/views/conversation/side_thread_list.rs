//! The Thread pane's replies, drawn as their own view. `ConversationView` renders the pane while it
//! is being updated, so reading the conversation from there panics. This view reads it when it draws,
//! after the conversation's render has finished.

use std::collections::HashMap;

use gpui_kit::component::v_flex;
use gpui_kit::*;

use super::ConversationView;
use super::render_env::RenderEnv;
use crate::app_state::AppState;
use crate::rows::{Row, thread_rows};
use crate::views::message_row::render_message_row;

pub(super) struct SideThreadList {
    view: WeakEntity<ConversationView>,
    app: Entity<AppState>,
    root_id: String,
    conversation_id: String,
}

impl SideThreadList {
    pub(super) fn new(
        view: WeakEntity<ConversationView>,
        app: Entity<AppState>,
        root_id: String,
        conversation_id: String,
    ) -> Self {
        Self {
            view,
            app,
            root_id,
            conversation_id,
        }
    }

    pub(super) fn is_for(&self, root_id: &str, conversation_id: &str) -> bool {
        self.root_id == root_id && self.conversation_id == conversation_id
    }
}

impl Render for SideThreadList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = v_flex()
            .id("side-thread-scroll")
            .size_full()
            .overflow_y_scroll()
            .py(px(8.));
        let Some(view) = self.view.upgrade() else {
            return list;
        };
        let (rows, env) = {
            let conversation = view.read(cx);
            let records = self
                .app
                .read(cx)
                .store
                .messages(&self.conversation_id, None, 500)
                .unwrap_or_default();
            let context = conversation.complete_context(&records, cx);
            let rows = thread_rows(&records, &self.root_id, &context);
            let env = RenderEnv {
                view: self.view.clone(),
                app: self.app.clone(),
                highlight: conversation.highlight.clone(),
                drafting: false,
                reply_editor: None,
                timeline: conversation.side_thread.bounds.clone(),
                post_message_bounds: conversation.post_message_bounds.clone(),
                post_folds: conversation.post_folds.clone(),
                agent_runs: conversation.agent_runs.clone(),
                reaction_proposals: conversation.reaction_proposals.clone(),
                forward_selection: conversation.active_forward_selection(cx),
                right_press: conversation.right_press.clone(),
                appearing: HashMap::new(),
            };
            (rows, env)
        };

        let mut list = list;
        for (i, row) in rows.iter().enumerate() {
            if let Row::Message(msg) = row {
                let actions = env.message_actions(msg, window, cx);
                if !msg.series.has_prev && msg.call.is_none() && actions.bot.is_none() {
                    env.request_author_presence(msg, cx);
                }
                list = list.child(render_message_row(msg, 10_000 + i, actions, &env.app, cx));
            }
        }
        list
    }
}
