use std::collections::{HashMap, HashSet};

use gpui_kit::*;
use store::Store;

use crate::chat_filter::ChatFilter;
use crate::sidebar_model::DateGroupWindow;

pub(super) mod unified;

/// Runtime gate for the fork's unified Inbox. When off, the sidebar renders
/// upstream's separate Chats and Channels lists. Both paths stay compiled.
const SIDEBAR_UNIFIED_INBOX_META_KEY: &str = "sidebar_unified_inbox";

pub(super) const SIDEBAR_UNREAD_FIRST_META_KEY: &str = "sidebar_unread_first";
pub(super) const SIDEBAR_SHOW_FAVORITES_META_KEY: &str = "sidebar_show_favorites";
pub(super) const SIDEBAR_SHOW_CONVERSATIONS_META_KEY: &str = "sidebar_show_conversations";
pub(super) const SIDEBAR_SORT_FAVORITES_RECENT_META_KEY: &str = "sidebar_sort_favorites_recent";
pub(super) const SIDEBAR_DATE_GROUP_WINDOW_META_KEY: &str = "sidebar_date_group_window";
const EXPERIMENTAL_DONE_CHATS_META_KEY: &str = "experimental_done_chats";
const EXPERIMENTAL_HIDDEN_CHANNELS_META_KEY: &str = "experimental_hidden_channels";
const CHAT_FILTER_PILLS_META_KEY: &str = "sidebar_unified_filter_pills";

pub(super) const DEFAULT_SCOPE_PILLS: [crate::chat_filter::ChatFilterPill; 4] = [
    crate::chat_filter::ChatFilterPill::Channels,
    crate::chat_filter::ChatFilterPill::Direct,
    crate::chat_filter::ChatFilterPill::Groups,
    crate::chat_filter::ChatFilterPill::Meetings,
];

pub(super) fn load_bool_meta(store: &Store, key: &str, default: bool) -> bool {
    match store.meta(key).ok().flatten().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default,
    }
}

pub(super) fn save_bool_meta(store: &Store, key: &str, value: bool) {
    let _ = store.set_meta(key, if value { "1" } else { "0" });
}

pub(super) fn load_date_group_window(store: &Store) -> DateGroupWindow {
    match store
        .meta(SIDEBAR_DATE_GROUP_WINDOW_META_KEY)
        .ok()
        .flatten()
        .as_deref()
    {
        Some("last_30_days") => DateGroupWindow::Last30Days,
        Some("off") => DateGroupWindow::Off,
        _ => DateGroupWindow::ThisMonth,
    }
}

pub(super) fn save_date_group_window(store: &Store, window: DateGroupWindow) {
    let value = match window {
        DateGroupWindow::ThisMonth => "this_month",
        DateGroupWindow::Last30Days => "last_30_days",
        DateGroupWindow::Off => "off",
    };
    let _ = store.set_meta(SIDEBAR_DATE_GROUP_WINDOW_META_KEY, value);
}

pub(super) fn load_done_chats(store: &Store) -> HashSet<String> {
    let Some(raw) = store.meta(EXPERIMENTAL_DONE_CHATS_META_KEY).ok().flatten() else {
        return HashSet::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

pub(super) fn save_done_chats(store: &Store, done: &HashSet<String>) {
    let list: Vec<&String> = done.iter().collect();
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = store.set_meta(EXPERIMENTAL_DONE_CHATS_META_KEY, &json);
    }
}

pub(super) fn load_hidden_channels(store: &Store) -> HashSet<String> {
    let Some(raw) = store
        .meta(EXPERIMENTAL_HIDDEN_CHANNELS_META_KEY)
        .ok()
        .flatten()
    else {
        return HashSet::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

pub(super) fn save_hidden_channels(store: &Store, hidden: &HashSet<String>) {
    let list: Vec<&String> = hidden.iter().collect();
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = store.set_meta(EXPERIMENTAL_HIDDEN_CHANNELS_META_KEY, &json);
    }
}

fn pill_key(pill: crate::chat_filter::ChatFilterPill) -> &'static str {
    use crate::chat_filter::ChatFilterPill;
    match pill {
        ChatFilterPill::Unread => "unread",
        ChatFilterPill::Channels => "channels",
        ChatFilterPill::Mentions => "mentions",
        ChatFilterPill::Chats => "chats",
        ChatFilterPill::Direct => "direct",
        ChatFilterPill::Groups => "groups",
        ChatFilterPill::Meetings => "meetings",
        ChatFilterPill::Muted => "muted",
        ChatFilterPill::Done => "done",
    }
}

fn pill_from_key(key: &str) -> Option<crate::chat_filter::ChatFilterPill> {
    use crate::chat_filter::ChatFilterPill;
    match key {
        "unread" => Some(ChatFilterPill::Unread),
        "channels" => Some(ChatFilterPill::Channels),
        "mentions" => Some(ChatFilterPill::Mentions),
        "chats" => Some(ChatFilterPill::Chats),
        "direct" => Some(ChatFilterPill::Direct),
        "groups" => Some(ChatFilterPill::Groups),
        "meetings" => Some(ChatFilterPill::Meetings),
        "muted" => Some(ChatFilterPill::Muted),
        "done" => Some(ChatFilterPill::Done),
        _ => None,
    }
}

pub(super) fn load_chat_filter(store: &Store) -> ChatFilter {
    let mut filter = ChatFilter::default();
    let Some(raw) = store.meta(CHAT_FILTER_PILLS_META_KEY).ok().flatten() else {
        filter.pills = DEFAULT_SCOPE_PILLS.to_vec();
        return filter;
    };
    let keys: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
    for key in keys {
        if let Some(pill) = pill_from_key(&key) {
            filter.toggle(pill);
        }
    }
    filter
}

pub(super) fn save_chat_filter_pills(store: &Store, pills: &[crate::chat_filter::ChatFilterPill]) {
    let keys: Vec<&'static str> = pills.iter().copied().map(pill_key).collect();
    if let Ok(json) = serde_json::to_string(&keys) {
        let _ = store.set_meta(CHAT_FILTER_PILLS_META_KEY, &json);
    }
}

/// Fork-only Inbox state, kept off `SidebarView` so the upstream file stays
/// nearly verbatim. `SidebarView` holds one `InboxState` and gates on it.
pub(super) struct InboxState {
    pub(super) use_unified_inbox: bool,
    pub(super) done_chats: HashSet<String>,
    pub(super) hidden_channels: HashSet<String>,
    pub(super) collapsed_unified: HashSet<&'static str>,
    pub(super) unified_section_order: Vec<unified::InboxSection>,
    pub(super) selecting_month: Option<String>,
    pub(super) selected_days: HashSet<String>,
    pub(super) long_press_task: Option<Task<()>>,
    pub(super) unread_first: bool,
    pub(super) show_favorites: bool,
    /// Teams, Direct and Meetings, shown or hidden together.
    pub(super) show_conversations: bool,
    pub(super) sort_favorites_by_recent: bool,
    pub(super) date_group_window: DateGroupWindow,
    pub(super) date_group_overrides: HashMap<String, bool>,
    /// Window bounds of each rendered section heading, from the last paint. A section
    /// drag landing anywhere in the list drops on the nearest heading at or above it.
    pub(super) section_hit_bounds: HashMap<unified::InboxSection, Bounds<Pixels>>,
    /// Section a section drag is over right now, highlighted on its heading.
    pub(super) section_drop_target: Option<unified::InboxSection>,
}

impl InboxState {
    pub(super) fn load(store: &Store) -> Self {
        Self {
            use_unified_inbox: load_bool_meta(store, SIDEBAR_UNIFIED_INBOX_META_KEY, true),
            done_chats: load_done_chats(store),
            hidden_channels: load_hidden_channels(store),
            collapsed_unified: HashSet::from(["meetings", "archive", "hidden-channels"]),
            unified_section_order: unified::load_section_order(store),
            selecting_month: None,
            selected_days: HashSet::new(),
            long_press_task: None,
            unread_first: load_bool_meta(store, SIDEBAR_UNREAD_FIRST_META_KEY, true),
            show_favorites: load_bool_meta(store, SIDEBAR_SHOW_FAVORITES_META_KEY, false),
            show_conversations: load_bool_meta(store, SIDEBAR_SHOW_CONVERSATIONS_META_KEY, true),
            sort_favorites_by_recent: load_bool_meta(
                store,
                SIDEBAR_SORT_FAVORITES_RECENT_META_KEY,
                true,
            ),
            date_group_window: load_date_group_window(store),
            date_group_overrides: HashMap::new(),
            section_hit_bounds: HashMap::new(),
            section_drop_target: None,
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.use_unified_inbox
    }
}
