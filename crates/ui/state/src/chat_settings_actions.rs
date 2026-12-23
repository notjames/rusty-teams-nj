use gpui_kit::Context;
use store::Store;
use teams_core::{
    ChatAccountSettings, ChatNotificationMode, ChatSettingChange, ChatSettingsDocument,
    DesktopNotifications,
};

use crate::app_state::{AppEvent, AppState};
use crate::rows::Receipt;
use crate::runtime;

const META_MARKDOWN_MODE: &str = "compose.markdown_mode";
const META_ACTIONS_ON_RIGHT_CLICK: &str = "chat.message_actions_on_right_click";
const META_CHANNEL_POST_ORDER: &str = "chat.channel_post_order";
const META_CHANNEL_LAYOUT: &str = "chat.channel_layout_v2";
const META_RECENT_ENABLED: &str = "sidebar.recent_enabled";
const META_RECENT_DAYS: &str = "sidebar.recent_days";
const META_RECENT_INCLUDE_DMS: &str = "sidebar.recent_include_dms";
const META_RECENT_INCLUDE_GROUPS: &str = "sidebar.recent_include_groups";
const META_RECENT_INCLUDE_MEETINGS: &str = "sidebar.recent_include_meetings";
const META_RECENT_INCLUDE_CHANNELS: &str = "sidebar.recent_include_channels";

pub const RECENT_MAX_DAYS: u8 = 7;
pub const RECENT_DEFAULT_DAYS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecentSectionSettings {
    pub enabled: bool,
    pub days: u8,
    pub include_dms: bool,
    pub include_groups: bool,
    pub include_meetings: bool,
    pub include_channels: bool,
}

impl Default for RecentSectionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            days: RECENT_DEFAULT_DAYS,
            include_dms: true,
            include_groups: true,
            include_meetings: true,
            include_channels: true,
        }
    }
}

impl RecentSectionSettings {
    pub fn clamped_days(days: u8) -> u8 {
        days.clamp(1, RECENT_MAX_DAYS)
    }
}

fn read_meta_bool(store: &Store, key: &str, default: bool) -> bool {
    match store.meta(key).ok().flatten().as_deref() {
        Some("true" | "1") => true,
        Some("false" | "0") => false,
        _ => default,
    }
}

pub fn stored_recent_settings(store: &Store) -> RecentSectionSettings {
    let defaults = RecentSectionSettings::default();
    let days = store
        .meta(META_RECENT_DAYS)
        .ok()
        .flatten()
        .and_then(|value| value.parse::<u8>().ok())
        .map(RecentSectionSettings::clamped_days)
        .unwrap_or(defaults.days);
    RecentSectionSettings {
        enabled: read_meta_bool(store, META_RECENT_ENABLED, defaults.enabled),
        days,
        include_dms: read_meta_bool(store, META_RECENT_INCLUDE_DMS, defaults.include_dms),
        include_groups: read_meta_bool(store, META_RECENT_INCLUDE_GROUPS, defaults.include_groups),
        include_meetings: read_meta_bool(
            store,
            META_RECENT_INCLUDE_MEETINGS,
            defaults.include_meetings,
        ),
        include_channels: read_meta_bool(
            store,
            META_RECENT_INCLUDE_CHANNELS,
            defaults.include_channels,
        ),
    }
}

fn save_recent_settings(store: &Store, settings: RecentSectionSettings) {
    let b = |v: bool| if v { "true" } else { "false" };
    let days = RecentSectionSettings::clamped_days(settings.days).to_string();
    let _ = store.set_meta(META_RECENT_ENABLED, b(settings.enabled));
    let _ = store.set_meta(META_RECENT_DAYS, &days);
    let _ = store.set_meta(META_RECENT_INCLUDE_DMS, b(settings.include_dms));
    let _ = store.set_meta(META_RECENT_INCLUDE_GROUPS, b(settings.include_groups));
    let _ = store.set_meta(META_RECENT_INCLUDE_MEETINGS, b(settings.include_meetings));
    let _ = store.set_meta(META_RECENT_INCLUDE_CHANNELS, b(settings.include_channels));
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelLayout {
    #[default]
    Posts,
    Threads,
}

impl ChannelLayout {
    fn as_meta(self) -> &'static str {
        match self {
            Self::Posts => "posts",
            Self::Threads => "threads",
        }
    }

    fn from_meta(value: Option<&str>) -> Self {
        match value {
            Some("threads") => Self::Threads,
            _ => Self::Posts,
        }
    }
}

pub fn stored_channel_layout(store: &Store) -> ChannelLayout {
    let stored = store.meta(META_CHANNEL_LAYOUT).ok().flatten();
    ChannelLayout::from_meta(stored.as_deref())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelPostOrder {
    #[default]
    NewestFirst,
    OldestFirst,
}

impl ChannelPostOrder {
    fn as_meta(self) -> &'static str {
        match self {
            Self::NewestFirst => "newest_first",
            Self::OldestFirst => "oldest_first",
        }
    }

    fn from_meta(value: Option<&str>) -> Self {
        match value {
            Some("oldest_first") => Self::OldestFirst,
            _ => Self::NewestFirst,
        }
    }
}

pub fn stored_markdown_mode(store: &Store) -> bool {
    store.meta(META_MARKDOWN_MODE).ok().flatten().as_deref() == Some("true")
}

pub fn stored_actions_on_right_click(store: &Store) -> bool {
    store
        .meta(META_ACTIONS_ON_RIGHT_CLICK)
        .ok()
        .flatten()
        .as_deref()
        == Some("true")
}

pub fn stored_channel_post_order(store: &Store) -> ChannelPostOrder {
    let stored = store.meta(META_CHANNEL_POST_ORDER).ok().flatten();
    ChannelPostOrder::from_meta(stored.as_deref())
}

/// Teams shows no read state at all while the own read receipts setting is off.
pub fn shown_receipt(settings: &ChatAccountSettings, receipt: Receipt) -> Receipt {
    if settings.read_receipts {
        receipt
    } else {
        Receipt::Hidden
    }
}

impl AppState {
    pub fn account_chat_settings(&self) -> ChatAccountSettings {
        self.chat_settings.settings()
    }

    pub fn refresh_chat_settings(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let read = runtime::spawn(async move { engine.refresh_chat_settings().await });
        cx.spawn(async move |this, cx| {
            let document = match read.await {
                Ok(Ok(document)) => document,
                Ok(Err(error)) => {
                    log::warn!("chat settings not read: {error}");
                    return;
                }
                Err(_) => return,
            };
            this.update(cx, |state, cx| state.apply_chat_settings(document, cx))
                .ok();
        })
        .detach();
    }

    pub fn save_chat_setting(&mut self, change: ChatSettingChange, cx: &mut Context<Self>) {
        let Some(engine_or_demo) = self.chat_action_engine(cx) else {
            return;
        };
        let previous = self.chat_settings.clone();
        let mut updated = previous.clone();
        updated.apply(change);
        self.apply_chat_settings(updated, cx);
        let Some(engine) = engine_or_demo else {
            return;
        };
        self.run_chat_action(
            app_base::ui_locale::tr("state.label.setting"),
            async move { engine.save_chat_setting(change).await.map(|_| ()) },
            move |state, cx| state.apply_chat_settings(previous, cx),
            |_, _| {},
            cx,
        );
    }

    fn apply_chat_settings(&mut self, document: ChatSettingsDocument, cx: &mut Context<Self>) {
        if self.chat_settings == document {
            return;
        }
        let _ = teams_core::store_chat_settings(&self.store, &document);
        self.chat_settings = document;
        cx.emit(AppEvent::ChatSettings);
        cx.notify();
    }

    pub fn set_markdown_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.markdown_mode = enabled;
        let _ = self
            .store
            .set_meta(META_MARKDOWN_MODE, if enabled { "true" } else { "false" });
        cx.emit(AppEvent::ChatSettings);
        cx.notify();
    }

    pub fn set_actions_on_right_click(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.actions_on_right_click = enabled;
        let _ = self.store.set_meta(
            META_ACTIONS_ON_RIGHT_CLICK,
            if enabled { "true" } else { "false" },
        );
        cx.emit(AppEvent::ChatSettings);
        cx.notify();
    }

    pub fn set_channel_post_order(&mut self, order: ChannelPostOrder, cx: &mut Context<Self>) {
        if self.channel_post_order == order {
            return;
        }
        self.channel_post_order = order;
        let _ = self
            .store
            .set_meta(META_CHANNEL_POST_ORDER, order.as_meta());
        cx.emit(AppEvent::ChatSettings);
        cx.notify();
    }

    pub fn set_channel_layout(&mut self, layout: ChannelLayout, cx: &mut Context<Self>) {
        if self.channel_layout == layout {
            return;
        }
        self.channel_layout = layout;
        let _ = self.store.set_meta(META_CHANNEL_LAYOUT, layout.as_meta());
        cx.emit(AppEvent::ChatSettings);
        cx.notify();
    }

    pub fn set_recent_settings(
        &mut self,
        mut settings: RecentSectionSettings,
        cx: &mut Context<Self>,
    ) {
        settings.days = RecentSectionSettings::clamped_days(settings.days);
        if self.recent_settings == settings {
            return;
        }
        self.recent_settings = settings;
        save_recent_settings(&self.store, settings);
        cx.emit(AppEvent::Sidebar);
        cx.emit(AppEvent::ChatSettings);
        cx.notify();
    }

    pub fn chat_desktop_notifications(&self, chat_id: &str) -> DesktopNotifications {
        match &self.engine {
            Some(engine) => engine.chat_desktop_notifications(chat_id),
            None => self
                .demo_chat_desktop
                .get(chat_id)
                .copied()
                .unwrap_or_default(),
        }
    }

    pub fn set_chat_notifications(
        &mut self,
        chat_id: &str,
        mode: ChatNotificationMode,
        desktop: DesktopNotifications,
        cx: &mut Context<Self>,
    ) {
        let Some(previous_muted) = self.chat_record(chat_id).map(|chat| chat.muted) else {
            return;
        };
        let Some(engine_or_demo) = self.chat_action_engine(cx) else {
            return;
        };
        let muted = mode == ChatNotificationMode::Mute;
        let _ = self.store.set_chat_muted(chat_id, muted);
        self.reload_sidebar(cx);
        let Some(engine) = engine_or_demo else {
            self.demo_chat_desktop.insert(chat_id.to_owned(), desktop);
            return;
        };
        let owned_id = chat_id.to_owned();
        let revert_id = owned_id.clone();
        self.run_chat_action(
            app_base::ui_locale::tr("state.label.chat_notifications"),
            async move {
                engine
                    .set_chat_notifications(&owned_id, mode, desktop)
                    .await
            },
            move |state, cx| {
                let _ = state.store.set_chat_muted(&revert_id, previous_muted);
                state.reload_sidebar(cx);
            },
            |_, _| {},
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipts_disappear_while_the_own_setting_is_off() {
        let mut settings = ChatAccountSettings::default();
        assert_eq!(shown_receipt(&settings, Receipt::Read), Receipt::Read);
        assert_eq!(shown_receipt(&settings, Receipt::Sent), Receipt::Sent);
        settings.read_receipts = false;
        assert_eq!(shown_receipt(&settings, Receipt::Read), Receipt::Hidden);
        assert_eq!(shown_receipt(&settings, Receipt::Sent), Receipt::Hidden);
    }

    #[test]
    fn right_click_actions_are_a_local_setting_that_starts_off() {
        let store = Store::open_in_memory().unwrap();
        assert!(!stored_actions_on_right_click(&store));
        store.set_meta(META_ACTIONS_ON_RIGHT_CLICK, "true").unwrap();
        assert!(stored_actions_on_right_click(&store));
    }

    #[test]
    fn markdown_mode_is_a_local_setting_that_starts_off() {
        let store = Store::open_in_memory().unwrap();
        assert!(!stored_markdown_mode(&store));
        store.set_meta(META_MARKDOWN_MODE, "true").unwrap();
        assert!(stored_markdown_mode(&store));
    }

    #[test]
    fn channel_post_order_is_a_local_setting_that_defaults_to_newest_first() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            stored_channel_post_order(&store),
            ChannelPostOrder::NewestFirst
        );
        store
            .set_meta(META_CHANNEL_POST_ORDER, "oldest_first")
            .unwrap();
        assert_eq!(
            stored_channel_post_order(&store),
            ChannelPostOrder::OldestFirst
        );
        store.set_meta(META_CHANNEL_POST_ORDER, "unknown").unwrap();
        assert_eq!(
            stored_channel_post_order(&store),
            ChannelPostOrder::NewestFirst
        );
    }

    #[test]
    fn recent_settings_default_to_three_days_and_clamp_to_seven() {
        let store = Store::open_in_memory().unwrap();
        let defaults = stored_recent_settings(&store);
        assert_eq!(defaults, RecentSectionSettings::default());
        assert!(defaults.enabled);
        assert_eq!(defaults.days, 3);
        assert!(defaults.include_dms);
        assert!(defaults.include_groups);
        assert!(defaults.include_meetings);
        assert!(defaults.include_channels);

        let custom = RecentSectionSettings {
            enabled: false,
            days: 99,
            include_dms: true,
            include_groups: false,
            include_meetings: false,
            include_channels: true,
        };
        save_recent_settings(&store, custom);
        let loaded = stored_recent_settings(&store);
        assert!(!loaded.enabled);
        assert_eq!(loaded.days, RECENT_MAX_DAYS);
        assert!(loaded.include_dms);
        assert!(!loaded.include_groups);
        assert!(!loaded.include_meetings);
        assert!(loaded.include_channels);

        store.set_meta(META_RECENT_DAYS, "0").unwrap();
        assert_eq!(stored_recent_settings(&store).days, 1);
    }
}
