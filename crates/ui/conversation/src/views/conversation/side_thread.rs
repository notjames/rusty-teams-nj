use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::super::composer::{Composer, ComposerEvent};
use super::super::toolbar_placement::{TimelineBounds, record_bounds};
use super::super::widgets::icon;
use super::ConversationView;
use super::side_thread_list::SideThreadList;
use crate::app_state::Selection;
use crate::i18n::tr;
use crate::theme;

/// Fork-only inline side-thread pane state, kept off `ConversationView` so the
/// upstream files stay nearly verbatim.
pub(super) struct SideThreadState {
    pub(super) root: Option<String>,
    pub(super) width: f32,
    pub(super) composer: Option<Entity<Composer>>,
    pub(super) list: Option<Entity<SideThreadList>>,
    pub(super) subscription: Option<Subscription>,
    pub(super) bounds: TimelineBounds,
    pub(super) folded_posts: HashMap<String, bool>,
}

impl SideThreadState {
    pub(super) fn new(width: f32) -> Self {
        Self {
            root: None,
            width,
            composer: None,
            list: None,
            subscription: None,
            bounds: TimelineBounds::default(),
            folded_posts: HashMap::new(),
        }
    }
}

impl ConversationView {
    pub(super) fn is_post_folded(&self, root_key: &str, default_folded: bool) -> bool {
        self.side_thread
            .folded_posts
            .get(root_key)
            .copied()
            .unwrap_or(default_folded)
    }

    pub(super) fn toggle_post_fold(
        &mut self,
        root_key: String,
        default_folded: bool,
        cx: &mut Context<Self>,
    ) {
        let current = self.is_post_folded(&root_key, default_folded);
        self.side_thread.folded_posts.insert(root_key, !current);
        cx.notify();
    }

    pub(super) fn open_side_thread(
        &mut self,
        root_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side_thread.root = Some(root_id);
        let composer = self.ensure_side_thread_composer(window, cx);
        let conversation_id = self.conversation_id();
        composer.update(cx, |composer, cx| {
            if let Some(conversation_id) = conversation_id.as_deref() {
                composer.set_conversation(conversation_id, window, cx);
            }
            composer.set_placeholder(|| tr("composer.reply_in_thread"), window, cx);
            composer.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_side_thread(&mut self, cx: &mut Context<Self>) {
        self.side_thread.root = None;
        cx.notify();
    }

    pub(super) fn ensure_side_thread_composer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Composer> {
        if let Some(composer) = &self.side_thread.composer {
            return composer.clone();
        }
        let composer = cx.new(|cx| Composer::new(self.app.clone(), window, cx).inline());
        let conversation_id = self.conversation_id();
        composer.update(cx, |composer, cx| {
            if let Some(conversation_id) = conversation_id.as_deref() {
                composer.set_conversation(conversation_id, window, cx);
            }
            composer.set_placeholder(|| tr("composer.reply_in_thread"), window, cx);
        });
        let subscription =
            cx.subscribe_in(
                &composer,
                window,
                |this, _, event, window, cx| match event {
                    ComposerEvent::Submit(outgoing) => {
                        if outgoing.edit.is_some() {
                            this.send_edit((**outgoing).clone(), None, window, cx);
                        } else if let Some(root_id) = this.side_thread.root.clone() {
                            let id = format!(
                                "side-thread-{}",
                                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
                            );
                            this.send_as(id, (**outgoing).clone(), Some(root_id), window, cx);
                        }
                    }
                    ComposerEvent::Typing => {
                        this.send_typing_in(this.side_thread.root.clone(), cx);
                    }
                    ComposerEvent::FocusMessages => window.focus(&this.focus_handle, cx),
                    ComposerEvent::LocalOutput { title, body } => {
                        this.ephemeral_output = Some((title.clone(), body.clone()));
                        cx.notify();
                    }
                    _ => {}
                },
            );
        self.side_thread.subscription = Some(subscription);
        self.side_thread.composer = Some(composer.clone());
        composer
    }

    /// The Thread pane's list is its own view: it reads this conversation when it draws, not while
    /// this one is rendering (which would re-enter the entity).
    pub(super) fn ensure_side_thread_list(
        &mut self,
        root_id: &str,
        conversation_id: &str,
        cx: &mut Context<Self>,
    ) -> Entity<SideThreadList> {
        if let Some(list) = &self.side_thread.list
            && list.read(cx).is_for(root_id, conversation_id)
        {
            return list.clone();
        }
        let (view, app) = (cx.weak_entity(), self.app.clone());
        let list = cx.new(|_| {
            SideThreadList::new(view, app, root_id.to_owned(), conversation_id.to_owned())
        });
        self.side_thread.list = Some(list.clone());
        list
    }

    pub(super) fn render_side_thread_pane(
        &mut self,
        root_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let composer = self.ensure_side_thread_composer(window, cx);
        let Some(conversation_id) = self.current.as_ref().map(|c| match &c.selection {
            Selection::Chat(id) | Selection::Channel(id) => id.clone(),
        }) else {
            return div().into_any_element();
        };
        let list = self.ensure_side_thread_list(root_id, &conversation_id, cx);

        v_flex()
            .w(px(self.side_thread.width))
            .flex_none()
            .h_full()
            .bg(theme::surface())
            .rounded(px(12.))
            .shadow(theme::toast_shadow())
            .overflow_hidden()
            .child(
                h_flex()
                    .h(px(48.))
                    .flex_none()
                    .px(px(14.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child("Thread"),
                    )
                    .child(
                        div()
                            .id("side-thread-close")
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|btn| btn.bg(theme::popup_hover()))
                            .child(icon(IconName::X, 15., theme::text_muted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_side_thread(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(record_bounds(&self.side_thread.bounds, px(0.)))
                    .child(list),
            )
            .child(
                div()
                    .flex_none()
                    .p(px(10.))
                    .border_t_1()
                    .border_color(theme::border())
                    .child(composer),
            )
            .into_any_element()
    }
}
