use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike as _, Duration, Local, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ElementExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use store::{
    ChannelNotificationLevel, ChannelNotifications, ChannelRecord, ChatRecord, SidebarTeam,
};

use super::super::super::avatar::{spec_avatar, with_presence};
use super::super::super::chat_menu::{ChatMenuTarget, MenuContext, chat_menu};
use super::super::super::section_icon::section_icon_picture;
use super::super::super::widgets::{count_badge, icon, menu_icon};
use super::super::{
    NEW_CHAT_BUTTON_SIZE, NEW_ITEMS_BUTTON_WIDTH, SECTION_HEIGHT, SIDEBAR_SCROLL_DIVIDER,
    SidebarTab, SidebarView, TEAMS_SECTION_ID, channel_menu, chat_row_selector, collapse_all_item,
    customize_view_item, lists_channels, team_expanded,
};
use crate::app_state::{AppState, Selection, chat_title};
use crate::channel_menu::ChannelMenuItem;
use crate::chat_filter::{ChatFilterPill, name_matches};
use crate::data::{FolderInfo, FolderKind, is_one_on_one, is_pending_folder};
use crate::i18n::tr;
use crate::sidebar_model::{DateGroupWindow, avatar_for, channel_shown, channel_shows_unread};
use crate::theme;
use app_ui_kit::scroll_edge::with_top_edge;
use state::chat_settings_actions::RecentSectionSettings;
use teams_core::{ChatSection, FolderSort};

const COMPACT_ROW_HEIGHT: f32 = 28.;
const SECTION_HEADER_HEIGHT: f32 = 26.;
const COMPACT_AVATAR_SIZE: f32 = 20.;

const SECTION_ORDER_META_KEY: &str = "sidebar_unified_section_order";

/// Every section of the list that folds, by its key in `collapsed_unified`.
pub(super) const SECTION_KEYS: [&str; 11] = [
    "favorites",
    "recent",
    "channels",
    "hidden-channels",
    "dms",
    "groups",
    "meetings",
    "archive",
    "archive-dms",
    "archive-groups",
    "archive-meetings",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::views::sidebar) enum InboxSection {
    Favorites,
    Recent,
    TeamsChannels,
    DirectMessages,
    Meetings,
}

impl InboxSection {
    pub(super) const DEFAULT_ORDER: [Self; 5] = [
        Self::Favorites,
        Self::Recent,
        Self::TeamsChannels,
        Self::DirectMessages,
        Self::Meetings,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Favorites => "favorites",
            Self::Recent => "recent",
            Self::TeamsChannels => "channels",
            Self::DirectMessages => "dms",
            Self::Meetings => "meetings",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Favorites => "Favorites",
            Self::Recent => "Recent",
            Self::TeamsChannels => "Teams Channels",
            Self::DirectMessages => "Direct Messages",
            Self::Meetings => "Meetings",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "favorites" => Some(Self::Favorites),
            "recent" => Some(Self::Recent),
            "channels" => Some(Self::TeamsChannels),
            "dms" => Some(Self::DirectMessages),
            "meetings" => Some(Self::Meetings),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct DraggedInboxSection {
    section: InboxSection,
    title: &'static str,
}

pub(super) fn load_section_order(store: &store::Store) -> Vec<InboxSection> {
    let mut order = Vec::with_capacity(InboxSection::DEFAULT_ORDER.len());
    if let Ok(Some(raw)) = store.meta(SECTION_ORDER_META_KEY) {
        for part in raw.split(',') {
            if let Some(section) = InboxSection::from_key(part)
                && !order.contains(&section)
            {
                order.push(section);
            }
        }
    }
    for section in InboxSection::DEFAULT_ORDER {
        if !order.contains(&section) {
            order.push(section);
        }
    }
    order
}

/// Teams, Direct and Meetings can be hidden together. A search still lists the ones it matches in.
fn lists_section(shown: bool, searching: bool, has_matches: bool) -> bool {
    shown || (searching && has_matches)
}

/// Show the bottom Show/Hide toggle only when flipping `show_conversations` would
/// reveal or hide at least one pill-enabled section with items.
#[allow(clippy::too_many_arguments)]
fn show_conversations_toggle(
    searching: bool,
    show_done: bool,
    channels_enabled: bool,
    channels_has_items: bool,
    dm_enabled: bool,
    dm_has_items: bool,
    meetings_enabled: bool,
    meetings_has_items: bool,
) -> bool {
    let channels_toggleable = channels_enabled && channels_has_items && !searching;
    let dm_toggleable = dm_enabled && dm_has_items && !searching && !show_done;
    let meetings_toggleable = meetings_enabled && meetings_has_items && !searching;
    channels_toggleable || dm_toggleable || meetings_toggleable
}

/// The bordered box Teams Channels, Direct Messages and Meetings share.
fn conversations_box() -> Stateful<Div> {
    v_flex()
        .id("unified-conversations-box")
        .debug_selector(|| "inbox/conversations-group".into())
        .mx(px(4.))
        .mb(px(4.))
        .py(px(4.))
        .rounded(px(6.))
        .border_1()
        .border_color(theme::border())
        .gap(px(1.))
}

fn save_section_order(store: &store::Store, order: &[InboxSection]) {
    let raw: Vec<&str> = order.iter().map(|s| s.key()).collect();
    let _ = store.set_meta(SECTION_ORDER_META_KEY, &raw.join(","));
}

fn reorder_section(order: &mut Vec<InboxSection>, from: InboxSection, to: InboxSection) -> bool {
    if from == to {
        return false;
    }
    let Some(from_idx) = order.iter().position(|&s| s == from) else {
        return false;
    };
    let Some(to_idx) = order.iter().position(|&s| s == to) else {
        return false;
    };
    let item = order.remove(from_idx);
    order.insert(to_idx, item);
    true
}

fn move_section(order: &mut [InboxSection], section: InboxSection, delta: isize) -> bool {
    let Some(idx) = order.iter().position(|&s| s == section) else {
        return false;
    };
    let target = idx as isize + delta;
    if target < 0 || target as usize >= order.len() {
        return false;
    }
    order.swap(idx, target as usize);
    true
}

struct UnifiedTeam {
    team_id: String,
    team_name: String,
    unread: bool,
    channels: Vec<UnifiedChannel>,
}

struct UnifiedChannel {
    channel: ChannelRecord,
    pinned: bool,
    unread: bool,
    notifications: ChannelNotifications,
}

enum RecentEntry {
    Chat(ChatRecord),
    Channel {
        team_name: String,
        channel: UnifiedChannel,
    },
}

struct RecentItem {
    timestamp: chrono::DateTime<Utc>,
    entry: RecentEntry,
}

#[allow(clippy::too_many_arguments)]
fn collect_folder_items(
    folder: &FolderInfo,
    chats: &[ChatRecord],
    teams: &[SidebarTeam],
    pinned_set: &HashSet<&str>,
    query: &str,
    only_unread: bool,
    unread_first: bool,
    sort_by_recent: bool,
    seen: &mut HashSet<String>,
) -> Vec<RecentEntry> {
    let searching = !query.is_empty();
    let chats_by_id: HashMap<&str, &ChatRecord> =
        chats.iter().map(|chat| (chat.id.as_str(), chat)).collect();
    let channels_by_id: HashMap<&str, (&SidebarTeam, &ChannelRecord)> = teams
        .iter()
        .flat_map(|team| {
            team.channels
                .iter()
                .map(move |channel| (channel.id.as_str(), (team, channel)))
        })
        .collect();
    let mut items: Vec<(bool, Option<chrono::DateTime<Utc>>, RecentEntry)> = Vec::new();

    for id in &folder.conversation_ids {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(chat) = chats_by_id.get(id.as_str()) {
            if only_unread && !chat.unread {
                continue;
            }
            if searching && !name_matches(query, &chat_title(chat)) {
                continue;
            }
            items.push((
                chat.unread,
                chat.last_message_at,
                RecentEntry::Chat((*chat).clone()),
            ));
        } else if let Some((team, channel)) = channels_by_id.get(id.as_str()) {
            let unread = channel_shows_unread(team, channel);
            if only_unread && !unread {
                continue;
            }
            if searching
                && !name_matches(query, &channel.name)
                && !name_matches(query, &team.team.name)
            {
                continue;
            }
            let unified = UnifiedChannel {
                channel: (*channel).clone(),
                pinned: pinned_set.contains(channel.id.as_str()),
                unread,
                notifications: team.channel_notifications(&channel.id),
            };
            items.push((
                unread,
                channel.last_message_at,
                RecentEntry::Channel {
                    team_name: team.team.name.clone(),
                    channel: unified,
                },
            ));
        }
    }

    if sort_by_recent || unread_first {
        items.sort_by(|a, b| {
            let unread_cmp = if unread_first {
                b.0.cmp(&a.0)
            } else {
                std::cmp::Ordering::Equal
            };
            let recent_cmp = if sort_by_recent {
                b.1.cmp(&a.1)
            } else {
                std::cmp::Ordering::Equal
            };
            unread_cmp.then(recent_cmp)
        });
    }

    items.into_iter().map(|(_, _, entry)| entry).collect()
}

#[allow(clippy::too_many_arguments)]
fn collect_favorite_items(
    folders: &[FolderInfo],
    chats: &[ChatRecord],
    teams: &[SidebarTeam],
    pinned_set: &HashSet<&str>,
    query: &str,
    only_unread: bool,
    unread_first: bool,
    sort_by_recent: bool,
) -> Vec<RecentEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut items: Vec<RecentEntry> = Vec::new();
    for folder in folders.iter().filter(|f| f.kind == FolderKind::Favorites) {
        items.extend(collect_folder_items(
            folder,
            chats,
            teams,
            pinned_set,
            query,
            only_unread,
            unread_first,
            sort_by_recent,
            &mut seen,
        ));
    }
    items
}

struct UnifiedFolderSection {
    folder: FolderInfo,
    items: Vec<RecentEntry>,
    /// Teams' own collapsed state for this folder (custom sections only).
    collapsed: bool,
}

/// Favorites and the user-created Teams sections, in folder order. A conversation listed in
/// two folders shows in the first only, as in the classic list.
#[allow(clippy::too_many_arguments)]
fn collect_folder_sections(
    folders: &[FolderInfo],
    chats: &[ChatRecord],
    teams: &[SidebarTeam],
    pinned_set: &HashSet<&str>,
    query: &str,
    only_unread: bool,
    unread_first: bool,
    sort_favorites_by_recent: bool,
) -> Vec<UnifiedFolderSection> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut sections: Vec<UnifiedFolderSection> = Vec::new();
    for folder in folders
        .iter()
        .filter(|f| matches!(f.kind, FolderKind::Favorites | FolderKind::UserCreated))
    {
        let sort_by_recent = match folder.kind {
            FolderKind::Favorites => sort_favorites_by_recent,
            _ => folder.sort == FolderSort::MostRecent,
        };
        let items = collect_folder_items(
            folder,
            chats,
            teams,
            pinned_set,
            query,
            only_unread || folder.unread_only,
            unread_first,
            sort_by_recent,
            &mut seen,
        );
        sections.push(UnifiedFolderSection {
            folder: folder.clone(),
            items,
            collapsed: false,
        });
    }
    sections
}

#[allow(clippy::too_many_arguments)]
fn collect_recent_items(
    settings: RecentSectionSettings,
    now: chrono::DateTime<Utc>,
    chats: &[ChatRecord],
    teams: &[SidebarTeam],
    pinned_set: &HashSet<&str>,
    query: &str,
    only_unread: bool,
) -> Vec<RecentItem> {
    if !settings.enabled {
        return Vec::new();
    }
    let cutoff = now
        - Duration::days(i64::from(RecentSectionSettings::clamped_days(
            settings.days,
        )));
    let searching = !query.is_empty();
    let mut items = Vec::new();

    for chat in chats {
        let Some(ts) = chat.last_message_at else {
            continue;
        };
        if ts < cutoff {
            continue;
        }
        if only_unread && !chat.unread {
            continue;
        }
        if searching && !name_matches(query, &chat_title(chat)) {
            continue;
        }
        let included = if chat.kind.eq_ignore_ascii_case("meeting") {
            settings.include_meetings
        } else if is_one_on_one(chat) {
            settings.include_dms
        } else {
            settings.include_groups
        };
        if included {
            items.push(RecentItem {
                timestamp: ts,
                entry: RecentEntry::Chat(chat.clone()),
            });
        }
    }

    if settings.include_channels {
        for entry in teams {
            let mut channels = Vec::new();
            collect_team_channels(entry, pinned_set, query, only_unread, false, &mut channels);
            for ch in channels {
                let Some(ts) = ch.channel.last_message_at else {
                    continue;
                };
                if ts < cutoff {
                    continue;
                }
                items.push(RecentItem {
                    timestamp: ts,
                    entry: RecentEntry::Channel {
                        team_name: entry.team.name.clone(),
                        channel: ch,
                    },
                });
            }
        }
    }

    items.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    items
}

impl SidebarView {
    pub(super) fn toggle_unified_section(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if !self.inbox.collapsed_unified.remove(key) {
            self.inbox.collapsed_unified.insert(key);
        }
        cx.notify();
    }

    fn reorder_inbox_section(
        &mut self,
        from: InboxSection,
        to: InboxSection,
        cx: &mut Context<Self>,
    ) {
        if reorder_section(&mut self.inbox.unified_section_order, from, to) {
            save_section_order(
                &self.state.read(cx).store,
                &self.inbox.unified_section_order,
            );
            cx.notify();
        }
    }

    fn move_inbox_section(&mut self, section: InboxSection, delta: isize, cx: &mut Context<Self>) {
        if move_section(&mut self.inbox.unified_section_order, section, delta) {
            save_section_order(
                &self.state.read(cx).store,
                &self.inbox.unified_section_order,
            );
            cx.notify();
        }
    }

    fn reset_inbox_section_order(&mut self, cx: &mut Context<Self>) {
        let default_order = InboxSection::DEFAULT_ORDER.to_vec();
        if self.inbox.unified_section_order != default_order {
            self.inbox.unified_section_order = default_order;
            save_section_order(
                &self.state.read(cx).store,
                &self.inbox.unified_section_order,
            );
            cx.notify();
        }
    }

    /// The section a drop at window y lands on: the last rendered heading at or above it,
    /// so dropping anywhere in a section's items counts as dropping on that section.
    fn section_at_pointer(&self, y: Pixels) -> Option<InboxSection> {
        let mut target = None;
        for section in &self.inbox.unified_section_order {
            if self
                .inbox
                .section_hit_bounds
                .get(section)
                .is_some_and(|bounds| bounds.top() <= y)
            {
                target = Some(*section);
            }
        }
        target.or_else(|| {
            self.inbox
                .unified_section_order
                .iter()
                .find(|section| self.inbox.section_hit_bounds.contains_key(section))
                .copied()
        })
    }

    fn track_section_drop(
        &mut self,
        event: &DragMoveEvent<DraggedInboxSection>,
        cx: &mut Context<Self>,
    ) {
        let target = self.section_at_pointer(event.event.position.y);
        if self.inbox.section_drop_target != target {
            self.inbox.section_drop_target = target;
            cx.notify();
        }
    }

    fn drop_section_at(&mut self, from: InboxSection, y: Pixels, cx: &mut Context<Self>) {
        self.inbox.section_drop_target = None;
        match self.section_at_pointer(y) {
            Some(to) => self.reorder_inbox_section(from, to, cx),
            None => cx.notify(),
        }
    }

    fn inbox_section_heading(
        &self,
        section: InboxSection,
        is_first_rendered: bool,
        sidebar: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.inbox_section_heading_with_title(section, None, is_first_rendered, sidebar, cx)
    }

    fn inbox_section_heading_with_title(
        &self,
        section: InboxSection,
        title_override: Option<&'static str>,
        is_first_rendered: bool,
        sidebar: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = title_override.unwrap_or_else(|| section.title());
        let cobalt = rgb(0x2563eb);
        let rust = theme::accent_text();
        let pos = self
            .inbox
            .unified_section_order
            .iter()
            .position(|&s| s == section)
            .unwrap_or(0);
        let can_move_up = pos > 0;
        let can_move_down = pos + 1 < self.inbox.unified_section_order.len();
        let is_default = self.inbox.unified_section_order.as_slice() == InboxSection::DEFAULT_ORDER;
        let dragged = DraggedInboxSection { section, title };
        let drop_sidebar = sidebar.clone();
        let menu_sidebar = sidebar.clone();
        let channels_menu = (section == InboxSection::TeamsChannels).then(|| {
            let read_only = self.state.read(cx).mode.read_only;
            let team_ids: Vec<String> = self
                .state
                .read(cx)
                .sidebar
                .teams
                .iter()
                .map(|team| team.team.id.clone())
                .collect();
            let all_revealed = !team_ids.is_empty()
                && team_ids
                    .iter()
                    .all(|id| self.revealed_channel_teams.contains(id));
            let join_state = self.state.clone();
            let channels_sidebar = sidebar.clone();
            Button::new("unified-channels-menu")
                .ghost()
                .icon(IconName::Menu)
                .tooltip("Teams and channels options")
                .dropdown_menu(move |menu, _, _| {
                    let join_state = join_state.clone();
                    let channels_sidebar = channels_sidebar.clone();
                    menu.item(
                        PopupMenuItem::new(if all_revealed {
                            tr("sidebar.see_fewer_channels")
                        } else {
                            tr("sidebar.see_all_channels")
                        })
                        .icon(menu_icon(IconName::Hash))
                        .on_click(move |_, _, cx| {
                            channels_sidebar.update(cx, |this, cx| {
                                if all_revealed {
                                    this.hide_revealed_channels(cx);
                                } else {
                                    this.show_all_channels(cx);
                                }
                            });
                        }),
                    )
                    .item(
                        PopupMenuItem::new(tr("sidebar.join_team"))
                            .icon(menu_icon(IconName::UserPlus))
                            .disabled(read_only)
                            .on_click(move |_, _, cx| {
                                join_state.update(cx, |state, cx| state.open_join_teams(cx));
                            }),
                    )
                })
                .into_any_element()
        });

        v_flex()
            .debug_selector(move || format!("inbox/section/{}", section.key()))
            .w_full()
            .child(
                div()
                    .when(!is_first_rendered, |el| el.mt(px(14.)))
                    .w_full()
                    .h(px(2.))
                    .bg(cobalt),
            )
            .child(
                h_flex()
                    .id(SharedString::from(format!(
                        "unified-top-section-{}",
                        section.key()
                    )))
                    .mt(px(12.))
                    .px(px(16.))
                    .pb(px(4.))
                    .items_center()
                    .rounded(px(4.))
                    .cursor_grab()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rust)
                    .when(
                        self.inbox.section_drop_target == Some(section) && cx.has_active_drag(),
                        |el| el.bg(theme::drop_background()),
                    )
                    .child(title)
                    .when(section == InboxSection::TeamsChannels, |el| {
                        el.child(div().flex_1())
                    })
                    .children(channels_menu)
                    .on_prepaint({
                        let sidebar = drop_sidebar.clone();
                        move |bounds, _, cx| {
                            sidebar.update(cx, |this, _| {
                                this.inbox.section_hit_bounds.insert(section, bounds);
                            });
                        }
                    })
                    .on_drag(dragged, |dragged, _, _, cx| {
                        let title = dragged.title.to_owned();
                        cx.new(|_| super::super::DragGhost { title })
                    })
                    .drag_over::<DraggedInboxSection>(|style, _, _, _| {
                        style.bg(theme::drop_background())
                    })
                    .context_menu(move |popup, _, _| {
                        let mut popup = popup;
                        if can_move_up {
                            let sb = menu_sidebar.clone();
                            popup = popup.item(
                                PopupMenuItem::new("Move section up")
                                    .icon(menu_icon(IconName::ArrowUp))
                                    .on_click(move |_, _, cx| {
                                        sb.update(cx, |this, cx| {
                                            this.move_inbox_section(section, -1, cx);
                                        });
                                    }),
                            );
                        }
                        if can_move_down {
                            let sb = menu_sidebar.clone();
                            popup = popup.item(
                                PopupMenuItem::new("Move section down")
                                    .icon(menu_icon(IconName::ArrowDown))
                                    .on_click(move |_, _, cx| {
                                        sb.update(cx, |this, cx| {
                                            this.move_inbox_section(section, 1, cx);
                                        });
                                    }),
                            );
                        }
                        if !is_default {
                            let sb = menu_sidebar.clone();
                            popup = popup.separator().item(
                                PopupMenuItem::new("Reset section order").on_click(
                                    move |_, _, cx| {
                                        sb.update(cx, |this, cx| {
                                            this.reset_inbox_section_order(cx);
                                        });
                                    },
                                ),
                            );
                        }
                        popup
                    }),
            )
            .child(div().mx(px(16.)).mb(px(8.)).h(px(1.)).bg(rust))
            .into_any_element()
    }

    pub(super) fn set_date_group_overrides(
        &mut self,
        keys: &[String],
        expanded: bool,
        cx: &mut Context<Self>,
    ) {
        for key in keys {
            self.inbox
                .date_group_overrides
                .insert(key.clone(), expanded);
        }
        cx.notify();
    }

    fn start_month_long_press(&mut self, month_key: String, cx: &mut Context<Self>) {
        self.inbox.long_press_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(450))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.inbox.selecting_month = Some(month_key.clone());
                this.inbox.selected_days.clear();
                this.inbox.date_group_overrides.insert(month_key, true);
                this.inbox.long_press_task = None;
                cx.notify();
            });
        }));
    }

    fn cancel_month_long_press(&mut self) {
        self.inbox.long_press_task = None;
    }

    fn toggle_day_selection(&mut self, day_key: &str, cx: &mut Context<Self>) {
        if !self.inbox.selected_days.remove(day_key) {
            self.inbox.selected_days.insert(day_key.to_owned());
        }
        cx.notify();
    }

    fn clear_day_selection(&mut self, cx: &mut Context<Self>) {
        self.inbox.selecting_month = None;
        self.inbox.selected_days.clear();
        cx.notify();
    }

    pub(in crate::views::sidebar) fn unified_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.chat_filter.text.trim();
        let searching = !query.is_empty();
        let show_done = !searching && self.chat_filter.has(ChatFilterPill::Done);
        let only_unread = self.chat_filter.has(ChatFilterPill::Unread) && !searching;
        let only_channels = searching || self.chat_filter.has(ChatFilterPill::Channels);
        let only_direct = searching || self.chat_filter.has(ChatFilterPill::Direct);
        let only_groups = searching || self.chat_filter.has(ChatFilterPill::Groups);
        let only_meetings = searching || self.chat_filter.has(ChatFilterPill::Meetings);
        let show_channels_section = !show_done && only_channels;
        let show_dms_bucket = !show_done && only_direct;
        let show_groups_bucket = !show_done && only_groups;
        let show_dm_section = show_done || show_dms_bucket || show_groups_bucket;
        let show_meetings_section = !show_done && only_meetings;
        let show_favorites_section = !show_done && self.inbox.show_favorites;
        let any_unread_filter = only_unread;

        let (
            selected,
            menu_context,
            recent_settings,
            folder_sections,
            recent_items,
            teams,
            hidden_teams,
            dms,
            groups,
            meetings,
            done_list,
        ) = {
            let state = self.state.read(cx);
            let selected = state
                .selection
                .clone()
                .filter(|_| !state.new_chat && state.quick_view.is_none());
            let menu_context = MenuContext::new(&self.state, cx);
            let recent_settings = state.recent_settings;

            let pinned_set: HashSet<&str> = state
                .directory
                .pinned_channels
                .iter()
                .map(String::as_str)
                .collect();
            let mut folder_sections = if show_done {
                Vec::new()
            } else {
                collect_folder_sections(
                    &state.directory.folders,
                    &state.sidebar.chats,
                    &state.sidebar.teams,
                    &pinned_set,
                    query,
                    only_unread,
                    self.inbox.unread_first,
                    self.inbox.sort_favorites_by_recent,
                )
            };
            for section in &mut folder_sections {
                section.collapsed = state.collapsed.contains(&section.folder.id);
            }
            let recent_items = collect_recent_items(
                recent_settings,
                Utc::now(),
                &state.sidebar.chats,
                &state.sidebar.teams,
                &pinned_set,
                query,
                only_unread && recent_settings.filter_unread,
            );
            let channels_unread_only = only_unread;
            let mut teams: Vec<UnifiedTeam> = Vec::new();
            let mut hidden_teams: Vec<UnifiedTeam> = Vec::new();
            if show_channels_section {
                for entry in &state.sidebar.teams {
                    let mut all_channels = Vec::new();
                    collect_team_channels(
                        entry,
                        &pinned_set,
                        query,
                        channels_unread_only,
                        self.revealed_channel_teams.contains(&entry.team.id),
                        &mut all_channels,
                    );
                    let (mut hid, mut vis): (Vec<UnifiedChannel>, Vec<UnifiedChannel>) =
                        all_channels
                            .into_iter()
                            .partition(|ch| self.inbox.hidden_channels.contains(&ch.channel.id));
                    let sort_ch = |list: &mut Vec<UnifiedChannel>| {
                        list.sort_by(|a, b| {
                            b.pinned.cmp(&a.pinned).then_with(|| {
                                a.channel
                                    .name
                                    .to_lowercase()
                                    .cmp(&b.channel.name.to_lowercase())
                            })
                        });
                    };
                    sort_ch(&mut vis);
                    sort_ch(&mut hid);
                    if !vis.is_empty() {
                        let unread = vis.iter().any(|c| c.unread);
                        teams.push(UnifiedTeam {
                            team_id: entry.team.id.clone(),
                            team_name: entry.team.name.clone(),
                            unread,
                            channels: vis,
                        });
                    }
                    if !hid.is_empty() {
                        let unread = hid.iter().any(|c| c.unread);
                        hidden_teams.push(UnifiedTeam {
                            team_id: entry.team.id.clone(),
                            team_name: entry.team.name.clone(),
                            unread,
                            channels: hid,
                        });
                    }
                }
                teams.sort_by_key(|a| a.team_name.to_lowercase());
                hidden_teams.sort_by_key(|a| a.team_name.to_lowercase());
            }

            let mut dms: Vec<ChatRecord> = Vec::new();
            let mut groups: Vec<ChatRecord> = Vec::new();
            let mut meetings: Vec<ChatRecord> = Vec::new();
            let mut done_list: Vec<ChatRecord> = Vec::new();

            for chat in &state.sidebar.chats {
                let title = chat_title(chat);
                if searching && !name_matches(query, &title) {
                    continue;
                }
                let is_done = self.inbox.done_chats.contains(&chat.id);
                if is_done {
                    if !only_unread || chat.unread {
                        done_list.push(chat.clone());
                    }
                    continue;
                }
                if show_done {
                    continue;
                }
                if only_unread && !chat.unread {
                    continue;
                }
                let is_meeting = chat.kind.eq_ignore_ascii_case("meeting");
                if is_meeting {
                    if show_meetings_section {
                        meetings.push(chat.clone());
                    }
                    continue;
                }
                let direct = is_one_on_one(chat);
                if direct {
                    if show_dms_bucket {
                        dms.push(chat.clone());
                    }
                } else if show_groups_bucket {
                    groups.push(chat.clone());
                }
            }

            let unread_first = self.inbox.unread_first;
            let sort_chats = |list: &mut Vec<ChatRecord>| {
                list.sort_by(|a, b| {
                    let unread_cmp = if unread_first {
                        b.unread.cmp(&a.unread)
                    } else {
                        std::cmp::Ordering::Equal
                    };
                    unread_cmp.then_with(|| b.last_message_at.cmp(&a.last_message_at))
                });
            };
            sort_chats(&mut dms);
            sort_chats(&mut groups);
            // Meetings are always sorted strictly by timestamp (newest first).
            meetings.sort_by(|a, b| b.last_message_at.cmp(&a.last_message_at));
            sort_chats(&mut done_list);
            (
                selected,
                menu_context,
                recent_settings,
                folder_sections,
                recent_items,
                teams,
                hidden_teams,
                dms,
                groups,
                meetings,
                done_list,
            )
        };

        let shown = self.inbox.show_conversations;
        let channels_has_items = !teams.is_empty() || !hidden_teams.is_empty();
        let dm_has_items = !dms.is_empty() || !groups.is_empty() || !done_list.is_empty();
        let meetings_has_items = !meetings.is_empty();
        let show_toggle = show_conversations_toggle(
            searching,
            show_done,
            show_channels_section,
            channels_has_items,
            show_dm_section,
            dm_has_items,
            show_meetings_section,
            meetings_has_items,
        );
        let show_channels_section =
            show_channels_section && lists_section(shown, searching, channels_has_items);
        // The Done filter lists the archive here, so it opens the section too.
        let show_dm_section =
            show_done || (show_dm_section && lists_section(shown, searching, dm_has_items));
        let show_meetings_section =
            show_meetings_section && lists_section(shown, searching, meetings_has_items);
        let show_dms_bucket = show_dms_bucket && (shown || !dms.is_empty());
        let show_groups_bucket = show_groups_bucket && (shown || !groups.is_empty());

        let sidebar_entity = cx.entity().clone();
        let mut list = v_flex()
            .id("unified-inbox-list")
            .w_full()
            .py(px(4.))
            .gap(px(1.))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DraggedInboxSection>, _, cx| {
                    this.track_section_drop(event, cx);
                }),
            )
            .on_drop(
                cx.listener(|this, dragged: &DraggedInboxSection, window, cx| {
                    let y = window.mouse_position().y;
                    this.drop_section_at(dragged.section, y, cx);
                }),
            );
        let filter_non_default = searching
            || only_unread
            || show_done
            || !only_channels
            || !only_direct
            || !only_groups
            || !only_meetings;
        let folder_sections_empty = folder_sections
            .iter()
            .filter(|section| {
                section.folder.kind == FolderKind::UserCreated || show_favorites_section
            })
            .all(|section| section.items.is_empty());
        let nothing_matches = filter_non_default
            && folder_sections_empty
            && recent_items.is_empty()
            && teams.is_empty()
            && hidden_teams.is_empty()
            && dms.is_empty()
            && groups.is_empty()
            && meetings.is_empty()
            && done_list.is_empty();
        if nothing_matches {
            list = list.child(self.filter_empty_state(cx));
        }

        let cobalt = rgb(0x2563eb);
        let section_order = self.inbox.unified_section_order.clone();
        let mut rendered_any = false;
        let mut parked_rendered_any = false;
        let mut in_conv = false;
        let mut conv_list = conversations_box();

        for section in &section_order {
            let skip_conv = match *section {
                InboxSection::TeamsChannels => !show_channels_section,
                InboxSection::DirectMessages => !show_dm_section,
                InboxSection::Meetings => !show_meetings_section,
                _ => false,
            };
            if skip_conv {
                continue;
            }
            let is_conv = matches!(
                *section,
                InboxSection::TeamsChannels | InboxSection::DirectMessages | InboxSection::Meetings
            );
            // Teams Channels, Direct Messages and Meetings render inside the bordered
            // conversations box; flush that segment into the main list when the order
            // leaves it, so any interleaving of sections renders where it was dropped.
            if is_conv && !in_conv {
                std::mem::swap(&mut list, &mut conv_list);
                std::mem::swap(&mut rendered_any, &mut parked_rendered_any);
                in_conv = true;
            } else if !is_conv && in_conv {
                let segment_rendered = rendered_any;
                std::mem::swap(&mut list, &mut conv_list);
                std::mem::swap(&mut rendered_any, &mut parked_rendered_any);
                rendered_any = segment_rendered || rendered_any;
                parked_rendered_any = false;
                list = list.child(conv_list);
                conv_list = conversations_box();
                in_conv = false;
            }
            match *section {
                InboxSection::Favorites => {
                    // Favorites and the user-created Teams sections share this slot, in
                    // folder order. Custom sections show even when Favorites is hidden.
                    let visible_sections: Vec<&UnifiedFolderSection> = folder_sections
                        .iter()
                        .filter(|section| {
                            (section.folder.kind == FolderKind::Favorites && show_favorites_section
                                || section.folder.kind == FolderKind::UserCreated)
                                && !(searching && section.items.is_empty())
                        })
                        .collect();
                    if visible_sections.is_empty() {
                        continue;
                    }
                    list = list.child(self.inbox_section_heading(
                        InboxSection::Favorites,
                        !rendered_any,
                        &sidebar_entity,
                        cx,
                    ));
                    rendered_any = true;
                    for section in visible_sections {
                        match section.folder.kind {
                            FolderKind::Favorites => {
                                let favorite_items = &section.items;
                                let fav_expanded = searching
                                    || (any_unread_filter
                                        && favorite_items.iter().any(|entry| match entry {
                                            RecentEntry::Chat(chat) => chat.unread,
                                            RecentEntry::Channel { channel, .. } => channel.unread,
                                        }))
                                    || !self.inbox.collapsed_unified.contains("favorites");
                                list = list.child(self.unified_section_header_colored(
                                    "favorites",
                                    "FAVORITES",
                                    favorite_items.len(),
                                    fav_expanded,
                                    Some(cobalt.into()),
                                    cx,
                                ));
                                if fav_expanded {
                                    if favorite_items.is_empty() {
                                        list = list.child(empty_hint("No favorites"));
                                    } else {
                                        for entry in favorite_items.iter() {
                                            match entry {
                                                RecentEntry::Chat(chat) => {
                                                    let is_sel = selected
                                                        == Some(Selection::Chat(chat.id.clone()));
                                                    list = list.child(self.unified_chat_row(
                                                        chat,
                                                        &self.state.read(cx).directory,
                                                        &menu_context,
                                                        is_sel,
                                                        &sidebar_entity,
                                                        "favorites",
                                                    ));
                                                }
                                                RecentEntry::Channel { team_name, channel } => {
                                                    let is_sel = selected
                                                        == Some(Selection::Channel(
                                                            channel.channel.id.clone(),
                                                        ));
                                                    list = list.child(self.unified_channel_row(
                                                        channel,
                                                        is_sel,
                                                        &sidebar_entity,
                                                        "favorites",
                                                        Some(team_name.as_str()),
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {
                                let has_unread = section.items.iter().any(|entry| match entry {
                                    RecentEntry::Chat(chat) => chat.unread,
                                    RecentEntry::Channel { channel, .. } => channel.unread,
                                });
                                let expanded = searching
                                    || (any_unread_filter && has_unread)
                                    || !section.collapsed;
                                list = list.child(self.unified_custom_section_header(
                                    section,
                                    expanded,
                                    &sidebar_entity,
                                    cx,
                                ));
                                if expanded {
                                    if section.items.is_empty() {
                                        list = list.child(empty_hint("No chats"));
                                    } else {
                                        for entry in &section.items {
                                            match entry {
                                                RecentEntry::Chat(chat) => {
                                                    let is_sel = selected
                                                        == Some(Selection::Chat(chat.id.clone()));
                                                    list = list.child(self.unified_chat_row(
                                                        chat,
                                                        &self.state.read(cx).directory,
                                                        &menu_context,
                                                        is_sel,
                                                        &sidebar_entity,
                                                        &section.folder.id,
                                                    ));
                                                }
                                                RecentEntry::Channel { team_name, channel } => {
                                                    let is_sel = selected
                                                        == Some(Selection::Channel(
                                                            channel.channel.id.clone(),
                                                        ));
                                                    list = list.child(self.unified_channel_row(
                                                        channel,
                                                        is_sel,
                                                        &sidebar_entity,
                                                        &section.folder.id,
                                                        Some(team_name.as_str()),
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                InboxSection::Recent => {
                    if !recent_settings.enabled {
                        continue;
                    }
                    list = list.child(self.inbox_section_heading(
                        InboxSection::Recent,
                        !rendered_any,
                        &sidebar_entity,
                        cx,
                    ));
                    rendered_any = true;
                    let recent_expanded =
                        searching || !self.inbox.collapsed_unified.contains("recent");
                    list = list.child(self.unified_section_header_colored(
                        "recent",
                        "RECENT",
                        recent_items.len(),
                        recent_expanded,
                        Some(cobalt.into()),
                        cx,
                    ));
                    if recent_expanded {
                        if recent_items.is_empty() {
                            list = list.child(empty_hint("No recent conversations"));
                        } else {
                            let mut recent_groups: Vec<(&'static str, Vec<&RecentItem>)> =
                                Vec::new();
                            for sub_section in &section_order {
                                match *sub_section {
                                    InboxSection::Favorites | InboxSection::Recent => {}
                                    InboxSection::TeamsChannels => {
                                        let items: Vec<&RecentItem> = recent_items
                                            .iter()
                                            .filter(|item| {
                                                matches!(item.entry, RecentEntry::Channel { .. })
                                            })
                                            .collect();
                                        if !items.is_empty() {
                                            recent_groups.push(("Channels", items));
                                        }
                                    }
                                    InboxSection::DirectMessages => {
                                        let dm_items: Vec<&RecentItem> = recent_items
                                            .iter()
                                            .filter(|item| match &item.entry {
                                                RecentEntry::Chat(chat) => {
                                                    !chat.kind.eq_ignore_ascii_case("meeting")
                                                        && is_one_on_one(chat)
                                                }
                                                RecentEntry::Channel { .. } => false,
                                            })
                                            .collect();
                                        if !dm_items.is_empty() {
                                            recent_groups.push(("Direct Messages", dm_items));
                                        }
                                        let group_items: Vec<&RecentItem> = recent_items
                                            .iter()
                                            .filter(|item| match &item.entry {
                                                RecentEntry::Chat(chat) => {
                                                    !chat.kind.eq_ignore_ascii_case("meeting")
                                                        && !is_one_on_one(chat)
                                                }
                                                RecentEntry::Channel { .. } => false,
                                            })
                                            .collect();
                                        if !group_items.is_empty() {
                                            recent_groups.push(("Group Messages", group_items));
                                        }
                                    }
                                    InboxSection::Meetings => {
                                        let meeting_items: Vec<&RecentItem> = recent_items
                                            .iter()
                                            .filter(|item| match &item.entry {
                                                RecentEntry::Chat(chat) => {
                                                    chat.kind.eq_ignore_ascii_case("meeting")
                                                }
                                                RecentEntry::Channel { .. } => false,
                                            })
                                            .collect();
                                        if !meeting_items.is_empty() {
                                            recent_groups.push(("Meetings", meeting_items));
                                        }
                                    }
                                }
                            }
                            for (group_label, items) in recent_groups {
                                list = list.child(
                                    div()
                                        .flex_none()
                                        .px(px(16.))
                                        .pt(px(6.))
                                        .pb(px(2.))
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_muted())
                                        .child(group_label),
                                );
                                for item in items {
                                    match &item.entry {
                                        RecentEntry::Chat(chat) => {
                                            let is_sel =
                                                selected == Some(Selection::Chat(chat.id.clone()));
                                            list = list.child(self.unified_chat_row(
                                                chat,
                                                &self.state.read(cx).directory,
                                                &menu_context,
                                                is_sel,
                                                &sidebar_entity,
                                                "recent",
                                            ));
                                        }
                                        RecentEntry::Channel { team_name, channel } => {
                                            let is_sel = selected
                                                == Some(Selection::Channel(
                                                    channel.channel.id.clone(),
                                                ));
                                            list = list.child(self.unified_channel_row(
                                                channel,
                                                is_sel,
                                                &sidebar_entity,
                                                "recent",
                                                Some(team_name.as_str()),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                InboxSection::TeamsChannels => {
                    if !show_channels_section {
                        continue;
                    }
                    list = list.child(self.inbox_section_heading(
                        InboxSection::TeamsChannels,
                        !rendered_any,
                        &sidebar_entity,
                        cx,
                    ));
                    rendered_any = true;
                    let total_channels: usize = teams.iter().map(|t| t.channels.len()).sum();

                    // Folded "CHANNELS" section (hierarchical: Team -> Channels, cobalt blue title)
                    let channels_has_unread = teams.iter().any(|t| t.unread);
                    let channels_expanded = searching
                        || (any_unread_filter && channels_has_unread)
                        || !self.inbox.collapsed_unified.contains("channels");
                    list = list.child(self.unified_section_header_colored(
                        "channels",
                        "CHANNELS",
                        total_channels,
                        channels_expanded,
                        Some(cobalt.into()),
                        cx,
                    ));
                    if channels_expanded {
                        if teams.is_empty() {
                            list = list.child(empty_hint(if only_unread {
                                "No unread channels"
                            } else {
                                "No matching channels"
                            }));
                        } else {
                            for team in &teams {
                                let expanded = searching
                                    || (any_unread_filter && team.unread)
                                    || !self.collapsed_teams.contains(&team.team_id);
                                list = list.child(self.unified_team_header(
                                    team,
                                    expanded,
                                    true,
                                    &sidebar_entity,
                                    "chan",
                                    cx,
                                ));
                                if !expanded {
                                    continue;
                                }
                                for ch in &team.channels {
                                    let is_sel =
                                        selected == Some(Selection::Channel(ch.channel.id.clone()));
                                    list = list.child(self.unified_channel_row(
                                        ch,
                                        is_sel,
                                        &sidebar_entity,
                                        "chan",
                                        None,
                                    ));
                                }
                            }
                        }
                    }

                    // Hidden channels section (separated by a line, like Archive)
                    let total_hidden_channels: usize =
                        hidden_teams.iter().map(|t| t.channels.len()).sum();
                    if total_hidden_channels > 0 {
                        let hidden_has_unread = hidden_teams.iter().any(|t| t.unread);
                        let hidden_expanded = searching
                            || (any_unread_filter && hidden_has_unread)
                            || !self.inbox.collapsed_unified.contains("hidden-channels");
                        list = list.child(
                            v_flex()
                                .w_full()
                                .mt(px(8.))
                                .pt(px(4.))
                                .border_t_1()
                                .border_color(theme::border())
                                .child(self.unified_subdued_section_header(
                                    "hidden-channels",
                                    "HIDDEN",
                                    total_hidden_channels,
                                    hidden_expanded,
                                    hidden_has_unread,
                                    cx,
                                )),
                        );
                        if hidden_expanded {
                            for team in &hidden_teams {
                                let expanded = searching
                                    || (any_unread_filter && team.unread)
                                    || !self.collapsed_teams.contains(&team.team_id);
                                list = list.child(self.unified_team_header(
                                    team,
                                    expanded,
                                    false,
                                    &sidebar_entity,
                                    "hid",
                                    cx,
                                ));
                                if !expanded {
                                    continue;
                                }
                                for ch in &team.channels {
                                    let is_sel =
                                        selected == Some(Selection::Channel(ch.channel.id.clone()));
                                    list = list.child(self.unified_channel_row(
                                        ch,
                                        is_sel,
                                        &sidebar_entity,
                                        "hid",
                                        None,
                                    ));
                                }
                            }
                        }
                    }
                }
                InboxSection::DirectMessages => {
                    if !show_dm_section {
                        continue;
                    }
                    list = list.child(self.inbox_section_heading_with_title(
                        InboxSection::DirectMessages,
                        show_done.then_some("Archive"),
                        !rendered_any,
                        &sidebar_entity,
                        cx,
                    ));
                    rendered_any = true;

                    if show_done {
                        let archive_force =
                            searching || (only_unread && done_list.iter().any(|c| c.unread));
                        list = list.child(self.unified_archive_section(
                            &done_list,
                            &selected,
                            &menu_context,
                            &sidebar_entity,
                            true,
                            archive_force,
                            false,
                            false,
                            cx,
                        ));
                    } else {
                        // 3. Messages & Group Messages sections (kept in their own respective buckets)
                        if show_dms_bucket || show_groups_bucket {
                            let show_dms = show_dms_bucket;
                            let show_groups = show_groups_bucket;
                            let now = Utc::now();
                            for (
                                visible,
                                sec_key,
                                sec_label,
                                key_prefix,
                                row_scope,
                                empty_msg,
                                bucket,
                            ) in [
                                (
                                    show_dms,
                                    "dms",
                                    "MESSAGES",
                                    "",
                                    "dm",
                                    "No active direct messages",
                                    &dms,
                                ),
                                (
                                    show_groups,
                                    "groups",
                                    "GROUP MESSAGES",
                                    "grp-",
                                    "grp",
                                    "No active group messages",
                                    &groups,
                                ),
                            ] {
                                if !visible {
                                    continue;
                                }
                                let sec_expanded =
                                    searching || !self.inbox.collapsed_unified.contains(sec_key);
                                let years = if self.inbox.date_group_window != DateGroupWindow::Off
                                {
                                    group_chats_by_year_month(
                                        bucket,
                                        now,
                                        self.inbox.date_group_window,
                                    )
                                } else {
                                    Vec::new()
                                };
                                let year_keys: Vec<String> = years
                                    .iter()
                                    .map(|y| format!("{key_prefix}{}", y.key))
                                    .collect();
                                let any_year_expanded = years.iter().any(|y| {
                                    let yk = format!("{key_prefix}{}", y.key);
                                    self.inbox
                                        .date_group_overrides
                                        .get(&yk)
                                        .copied()
                                        .unwrap_or(y.default_expanded)
                                });
                                let sec_btn = (sec_expanded && !year_keys.is_empty()).then(|| {
                                    fold_children_button(
                                        format!("{row_scope}-fold-years"),
                                        year_keys,
                                        any_year_expanded,
                                        &sidebar_entity,
                                    )
                                });
                                list = list.child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .child(div().flex_1().min_w_0().child(
                                            self.unified_section_header_colored(
                                                sec_key,
                                                sec_label,
                                                bucket.len(),
                                                sec_expanded,
                                                Some(cobalt.into()),
                                                cx,
                                            ),
                                        ))
                                        .children(sec_btn),
                                );
                                if sec_expanded {
                                    if bucket.is_empty() {
                                        list = list.child(empty_hint(empty_msg));
                                    } else if self.inbox.date_group_window != DateGroupWindow::Off {
                                        let force_expand = searching || only_unread;
                                        for year in years {
                                            let year_key = format!("{key_prefix}{}", year.key);
                                            let year_expanded = force_expand
                                                || self
                                                    .inbox
                                                    .date_group_overrides
                                                    .get(&year_key)
                                                    .copied()
                                                    .unwrap_or(year.default_expanded);
                                            let year_chat_ids: Vec<String> = year
                                                .months
                                                .iter()
                                                .flat_map(|m| m.chats.iter().map(|c| c.id.clone()))
                                                .collect();
                                            let month_keys: Vec<String> = year
                                                .months
                                                .iter()
                                                .map(|m| format!("{key_prefix}{}", m.key))
                                                .collect();
                                            let any_month_expanded = year.months.iter().any(|m| {
                                                let mk = format!("{key_prefix}{}", m.key);
                                                self.inbox
                                                    .date_group_overrides
                                                    .get(&mk)
                                                    .copied()
                                                    .unwrap_or(m.default_expanded)
                                            });
                                            let year_header = self.unified_date_group_header(
                                                year_key.clone(),
                                                year.label,
                                                year_expanded,
                                                year.unread_chats,
                                                false,
                                                year_chat_ids,
                                                true,
                                                &sidebar_entity,
                                                cx,
                                            );
                                            let year_toggle_btn = if year_expanded
                                                && !month_keys.is_empty()
                                            {
                                                let btn_sidebar = sidebar_entity.clone();
                                                let btn_keys = month_keys.clone();
                                                let target_expanded = !any_month_expanded;
                                                let symbol =
                                                    if any_month_expanded { "−" } else { "+" };
                                                Some(
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "{row_scope}-fold-months-{year_key}"
                                                        )))
                                                        .w(px(20.))
                                                        .h(px(20.))
                                                        .mr(px(10.))
                                                        .flex()
                                                        .flex_none()
                                                        .items_center()
                                                        .justify_center()
                                                        .rounded(px(4.))
                                                        .cursor_pointer()
                                                        .text_size(px(13.))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(theme::text_muted())
                                                        .hover(|el| {
                                                            el.bg(theme::popup_hover())
                                                                .text_color(theme::text())
                                                        })
                                                        .child(symbol)
                                                        .on_click(move |_, _, cx| {
                                                            cx.stop_propagation();
                                                            btn_sidebar.update(cx, |this, cx| {
                                                                this.set_date_group_overrides(
                                                                    &btn_keys,
                                                                    target_expanded,
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                )
                                            } else {
                                                None
                                            };
                                            list = list.child(
                                                h_flex()
                                                    .w_full()
                                                    .items_center()
                                                    .child(
                                                        div().flex_1().min_w_0().child(year_header),
                                                    )
                                                    .children(year_toggle_btn),
                                            );
                                            if !year_expanded {
                                                continue;
                                            }
                                            for month in year.months {
                                                let month_key =
                                                    format!("{key_prefix}{}", month.key);
                                                let month_expanded = force_expand
                                                    || self
                                                        .inbox
                                                        .date_group_overrides
                                                        .get(&month_key)
                                                        .copied()
                                                        .unwrap_or(month.default_expanded);
                                                let month_chat_ids: Vec<String> = month
                                                    .chats
                                                    .iter()
                                                    .map(|c| c.id.clone())
                                                    .collect();
                                                list = list.child(self.unified_date_group_header(
                                                    month_key,
                                                    month.label.to_owned(),
                                                    month_expanded,
                                                    month.unread_chats,
                                                    true,
                                                    month_chat_ids,
                                                    true,
                                                    &sidebar_entity,
                                                    cx,
                                                ));
                                                if !month_expanded {
                                                    continue;
                                                }
                                                for chat in &month.chats {
                                                    let is_sel = selected
                                                        == Some(Selection::Chat(chat.id.clone()));
                                                    list = list.child(self.unified_chat_row(
                                                        chat,
                                                        &self.state.read(cx).directory,
                                                        &menu_context,
                                                        is_sel,
                                                        &sidebar_entity,
                                                        row_scope,
                                                    ));
                                                }
                                            }
                                        }
                                    } else {
                                        for chat in bucket {
                                            let is_sel =
                                                selected == Some(Selection::Chat(chat.id.clone()));
                                            list = list.child(self.unified_chat_row(
                                                chat,
                                                &self.state.read(cx).directory,
                                                &menu_context,
                                                is_sel,
                                                &sidebar_entity,
                                                row_scope,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        // ARCHIVE section under a divider line (collapsed by default, date-folded)
                        if !done_list.is_empty() {
                            let archive_has_unread = done_list.iter().any(|c| c.unread);
                            let archive_expanded = searching
                                || (any_unread_filter && archive_has_unread)
                                || !self.inbox.collapsed_unified.contains("archive");
                            list = list.child(self.unified_archive_section(
                                &done_list,
                                &selected,
                                &menu_context,
                                &sidebar_entity,
                                archive_expanded,
                                searching || (any_unread_filter && archive_has_unread),
                                true,
                                true,
                                cx,
                            ));
                        }
                    }
                }
                InboxSection::Meetings => {
                    if show_meetings_section {
                        list = list.child(self.inbox_section_heading(
                            InboxSection::Meetings,
                            !rendered_any,
                            &sidebar_entity,
                            cx,
                        ));
                        rendered_any = true;

                        let expanded = searching
                            || (any_unread_filter && meetings.iter().any(|c| c.unread))
                            || !self.inbox.collapsed_unified.contains("meetings");
                        let now = Utc::now();
                        let mtg_years = if self.inbox.date_group_window != DateGroupWindow::Off {
                            group_chats_by_year_month(&meetings, now, self.inbox.date_group_window)
                        } else {
                            Vec::new()
                        };
                        let mtg_year_keys: Vec<String> =
                            mtg_years.iter().map(|y| format!("mtg-{}", y.key)).collect();
                        let any_mtg_year_expanded = mtg_years.iter().any(|y| {
                            let yk = format!("mtg-{}", y.key);
                            self.inbox
                                .date_group_overrides
                                .get(&yk)
                                .copied()
                                .unwrap_or(y.default_expanded)
                        });
                        let mtg_sec_btn = (expanded && !mtg_year_keys.is_empty()).then(|| {
                            fold_children_button(
                                "mtg-fold-years".to_owned(),
                                mtg_year_keys,
                                any_mtg_year_expanded,
                                &sidebar_entity,
                            )
                        });
                        list = list.child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .child(div().flex_1().min_w_0().child(
                                    self.unified_section_header_colored(
                                        "meetings",
                                        "MEETINGS",
                                        meetings.len(),
                                        expanded,
                                        Some(cobalt.into()),
                                        cx,
                                    ),
                                ))
                                .children(mtg_sec_btn),
                        );
                        if expanded {
                            if meetings.is_empty() {
                                list = list.child(empty_hint("No meeting chats"));
                            } else if self.inbox.date_group_window != DateGroupWindow::Off {
                                let force_expand = searching || only_unread;
                                for year in mtg_years {
                                    let year_key = format!("mtg-{}", year.key);
                                    let year_expanded = force_expand
                                        || self
                                            .inbox
                                            .date_group_overrides
                                            .get(&year_key)
                                            .copied()
                                            .unwrap_or(year.default_expanded);
                                    let year_chat_ids: Vec<String> = year
                                        .months
                                        .iter()
                                        .flat_map(|m| m.chats.iter().map(|c| c.id.clone()))
                                        .collect();
                                    let month_keys: Vec<String> = year
                                        .months
                                        .iter()
                                        .map(|m| format!("mtg-{}", m.key))
                                        .collect();
                                    let any_month_expanded = year.months.iter().any(|m| {
                                        let mk = format!("mtg-{}", m.key);
                                        self.inbox
                                            .date_group_overrides
                                            .get(&mk)
                                            .copied()
                                            .unwrap_or(m.default_expanded)
                                    });
                                    let mtg_year_header = self.unified_date_group_header(
                                        year_key.clone(),
                                        year.label,
                                        year_expanded,
                                        year.unread_chats,
                                        false,
                                        year_chat_ids,
                                        true,
                                        &sidebar_entity,
                                        cx,
                                    );
                                    let mtg_year_btn = (year_expanded && !month_keys.is_empty())
                                        .then(|| {
                                            fold_children_button(
                                                format!("mtg-fold-months-{year_key}"),
                                                month_keys,
                                                any_month_expanded,
                                                &sidebar_entity,
                                            )
                                        });
                                    list = list.child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .child(div().flex_1().min_w_0().child(mtg_year_header))
                                            .children(mtg_year_btn),
                                    );
                                    if !year_expanded {
                                        continue;
                                    }
                                    for month in year.months {
                                        let month_key = format!("mtg-{}", month.key);
                                        let month_expanded = force_expand
                                            || self
                                                .inbox
                                                .date_group_overrides
                                                .get(&month_key)
                                                .copied()
                                                .unwrap_or(month.default_expanded);
                                        let month_chat_ids: Vec<String> =
                                            month.chats.iter().map(|c| c.id.clone()).collect();
                                        let days = group_chats_by_day(&month.chats, now);
                                        let day_keys: Vec<String> =
                                            days.iter().map(|d| format!("mtg-{}", d.key)).collect();
                                        let any_day_expanded = days.iter().any(|d| {
                                            let dk = format!("mtg-{}", d.key);
                                            self.inbox
                                                .date_group_overrides
                                                .get(&dk)
                                                .copied()
                                                .unwrap_or(d.default_expanded)
                                        });
                                        let is_selecting_month =
                                            self.inbox.selecting_month.as_deref()
                                                == Some(month_key.as_str());
                                        let month_header = div()
                                            .flex_1()
                                            .min_w_0()
                                            .on_mouse_down(MouseButton::Left, {
                                                let lp_sidebar = sidebar_entity.clone();
                                                let lp_key = month_key.clone();
                                                move |_, _, cx| {
                                                    lp_sidebar.update(cx, |this, cx| {
                                                        this.start_month_long_press(
                                                            lp_key.clone(),
                                                            cx,
                                                        );
                                                    });
                                                }
                                            })
                                            .on_mouse_up(MouseButton::Left, {
                                                let lp_sidebar = sidebar_entity.clone();
                                                move |_, _, cx| {
                                                    lp_sidebar.update(cx, |this, _| {
                                                        this.cancel_month_long_press();
                                                    });
                                                }
                                            })
                                            .child(self.unified_date_group_header(
                                                month_key.clone(),
                                                month.label.to_owned(),
                                                month_expanded,
                                                month.unread_chats,
                                                true,
                                                month_chat_ids,
                                                true,
                                                &sidebar_entity,
                                                cx,
                                            ));
                                        let archive_selected_btn = if is_selecting_month {
                                            let selected_ids: Vec<String> = days
                                                .iter()
                                                .filter(|d| {
                                                    self.inbox
                                                        .selected_days
                                                        .contains(&format!("mtg-{}", d.key))
                                                })
                                                .flat_map(|d| d.chats.iter().map(|c| c.id.clone()))
                                                .collect();
                                            let has_selection = !selected_ids.is_empty();
                                            let btn_sidebar = sidebar_entity.clone();
                                            let cancel_sidebar = sidebar_entity.clone();
                                            Some(
                                        h_flex()
                                            .mr(px(8.))
                                            .gap(px(4.))
                                            .items_center()
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "mtg-archive-sel-{month_key}"
                                                    )))
                                                    .h(px(20.))
                                                    .px(px(6.))
                                                    .flex()
                                                    .items_center()
                                                    .rounded(px(4.))
                                                    .text_size(px(11.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .when(has_selection, |el| {
                                                        el.bg(theme::accent())
                                                            .text_color(theme::on_accent())
                                                            .cursor_pointer()
                                                    })
                                                    .when(!has_selection, |el| {
                                                        el.bg(theme::surface_raised())
                                                            .text_color(theme::text_faint())
                                                    })
                                                    .child("Archive Selected")
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        if !selected_ids.is_empty() {
                                                            btn_sidebar.update(cx, |this, cx| {
                                                                this.set_done_chats(
                                                                    &selected_ids,
                                                                    true,
                                                                    cx,
                                                                );
                                                                this.clear_day_selection(cx);
                                                            });
                                                        }
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "mtg-archive-cancel-{month_key}"
                                                    )))
                                                    .w(px(18.))
                                                    .h(px(18.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .rounded(px(4.))
                                                    .cursor_pointer()
                                                    .text_size(px(12.))
                                                    .text_color(theme::text_muted())
                                                    .hover(|el| el.bg(theme::popup_hover()))
                                                    .child("×")
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        cancel_sidebar.update(cx, |this, cx| {
                                                            this.clear_day_selection(cx);
                                                        });
                                                    }),
                                            ),
                                    )
                                        } else {
                                            None
                                        };
                                        let toggle_btn = if !is_selecting_month
                                            && month_expanded
                                            && !days.is_empty()
                                        {
                                            let btn_sidebar = sidebar_entity.clone();
                                            let btn_keys = day_keys.clone();
                                            let target_expanded = !any_day_expanded;
                                            let symbol = if any_day_expanded { "−" } else { "+" };
                                            Some(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "mtg-fold-days-{month_key}"
                                                    )))
                                                    .w(px(20.))
                                                    .h(px(20.))
                                                    .mr(px(10.))
                                                    .flex()
                                                    .flex_none()
                                                    .items_center()
                                                    .justify_center()
                                                    .rounded(px(4.))
                                                    .cursor_pointer()
                                                    .text_size(px(13.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme::text_muted())
                                                    .hover(|el| {
                                                        el.bg(theme::popup_hover())
                                                            .text_color(theme::text())
                                                    })
                                                    .child(symbol)
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        btn_sidebar.update(cx, |this, cx| {
                                                            this.set_date_group_overrides(
                                                                &btn_keys,
                                                                target_expanded,
                                                                cx,
                                                            );
                                                        });
                                                    }),
                                            )
                                        } else {
                                            None
                                        };
                                        list = list.child(
                                            h_flex()
                                                .w_full()
                                                .items_center()
                                                .child(month_header)
                                                .children(archive_selected_btn)
                                                .children(toggle_btn),
                                        );
                                        if !month_expanded {
                                            continue;
                                        }
                                        for day in days {
                                            let day_key = format!("mtg-{}", day.key);
                                            let day_expanded = force_expand
                                                || self
                                                    .inbox
                                                    .date_group_overrides
                                                    .get(&day_key)
                                                    .copied()
                                                    .unwrap_or(day.default_expanded);
                                            let day_chat_ids: Vec<String> =
                                                day.chats.iter().map(|c| c.id.clone()).collect();
                                            let radio = if is_selecting_month {
                                                let checked =
                                                    self.inbox.selected_days.contains(&day_key);
                                                let r_sidebar = sidebar_entity.clone();
                                                let r_key = day_key.clone();
                                                Some(
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "mtg-radio-{day_key}"
                                                        )))
                                                        .ml(px(16.))
                                                        .size(px(14.))
                                                        .flex()
                                                        .flex_none()
                                                        .items_center()
                                                        .justify_center()
                                                        .rounded_full()
                                                        .border_1()
                                                        .border_color(if checked {
                                                            theme::accent()
                                                        } else {
                                                            theme::text_muted()
                                                        })
                                                        .cursor_pointer()
                                                        .when(checked, |el| {
                                                            el.bg(theme::accent()).child(
                                                                div()
                                                                    .size(px(6.))
                                                                    .rounded_full()
                                                                    .bg(theme::on_accent()),
                                                            )
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            cx.stop_propagation();
                                                            r_sidebar.update(cx, |this, cx| {
                                                                this.toggle_day_selection(
                                                                    &r_key, cx,
                                                                );
                                                            });
                                                        }),
                                                )
                                            } else {
                                                None
                                            };
                                            list = list.child(
                                                h_flex()
                                                    .w_full()
                                                    .items_center()
                                                    .children(radio)
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .when(!is_selecting_month, |el| {
                                                                el.pl(px(10.))
                                                            })
                                                            .child(self.unified_date_group_header(
                                                                day_key,
                                                                day.label,
                                                                day_expanded,
                                                                day.unread_chats,
                                                                true,
                                                                day_chat_ids,
                                                                true,
                                                                &sidebar_entity,
                                                                cx,
                                                            )),
                                                    ),
                                            );
                                            if !day_expanded {
                                                continue;
                                            }
                                            for chat in &day.chats {
                                                let is_sel = selected
                                                    == Some(Selection::Chat(chat.id.clone()));
                                                list = list.child(div().pl(px(10.)).child(
                                                    self.unified_chat_row(
                                                        chat,
                                                        &self.state.read(cx).directory,
                                                        &menu_context,
                                                        is_sel,
                                                        &sidebar_entity,
                                                        "mtg",
                                                    ),
                                                ));
                                            }
                                        }
                                    }
                                }
                            } else {
                                for chat in &meetings {
                                    let is_sel = selected == Some(Selection::Chat(chat.id.clone()));
                                    list = list.child(self.unified_chat_row(
                                        chat,
                                        &self.state.read(cx).directory,
                                        &menu_context,
                                        is_sel,
                                        &sidebar_entity,
                                        "mtg",
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        if in_conv {
            let segment_rendered = rendered_any;
            std::mem::swap(&mut list, &mut conv_list);
            std::mem::swap(&mut rendered_any, &mut parked_rendered_any);
            rendered_any = segment_rendered || rendered_any;
            list = list.child(conv_list);
        }

        if show_toggle {
            let toggle_label = if shown { "Hide" } else { "Show" };
            let toggle_sidebar = sidebar_entity.clone();
            list = list.child(
                h_flex()
                    .w_full()
                    .px(px(10.))
                    .when(rendered_any, |el| el.mt(px(8.)))
                    .pb(px(2.))
                    .items_center()
                    .child(
                        div()
                            .id("inbox-conversations-toggle")
                            .debug_selector(|| "inbox/conversations-toggle".into())
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text_muted())
                            .hover(|el| el.bg(theme::popup_hover()).text_color(theme::text()))
                            .child(toggle_label)
                            .on_click(move |_, _, cx| {
                                toggle_sidebar.update(cx, |this, cx| {
                                    this.toggle_show_conversations(cx);
                                });
                            }),
                    ),
            );
        }
        let scroll_area = div()
            .id("unified-sidebar-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .track_scroll(&self.chats_scroll)
            .child(list);
        with_top_edge(scroll_area, &self.chats_scroll, SIDEBAR_SCROLL_DIVIDER).into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn unified_archive_section(
        &self,
        archived: &[ChatRecord],
        selected: &Option<Selection>,
        menu_context: &MenuContext,
        sidebar_entity: &Entity<Self>,
        expanded: bool,
        force_expand: bool,
        with_divider: bool,
        show_root_header: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut section = v_flex()
            .w_full()
            .gap(px(1.))
            .mx(px(4.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(theme::surface_raised().opacity(0.45));
        if with_divider {
            section = section
                .mt(px(10.))
                .pt(px(4.))
                .border_t_1()
                .border_color(theme::border());
        }
        if show_root_header {
            let has_unread = archived.iter().any(|c| c.unread);
            section = section.child(self.unified_subdued_section_header(
                "archive",
                "ARCHIVE",
                archived.len(),
                expanded,
                has_unread,
                cx,
            ));
        }
        if expanded {
            if archived.is_empty() {
                section = section.child(empty_hint("No archived chats"));
            } else {
                let mut archived_dms = Vec::new();
                let mut archived_groups = Vec::new();
                let mut archived_meetings = Vec::new();
                for chat in archived {
                    if chat.kind.eq_ignore_ascii_case("meeting") {
                        archived_meetings.push(chat.clone());
                    } else if is_one_on_one(chat) {
                        archived_dms.push(chat.clone());
                    } else {
                        archived_groups.push(chat.clone());
                    }
                }
                let now = Utc::now();
                let window = if self.inbox.date_group_window == DateGroupWindow::Off {
                    DateGroupWindow::ThisMonth
                } else {
                    self.inbox.date_group_window
                };
                let sub_indent = if show_root_header { px(8.) } else { px(0.) };
                for (sub_key, sub_label, scope, group_chats) in [
                    ("archive-dms", "DIRECT MESSAGES", "arch-dm", archived_dms),
                    (
                        "archive-groups",
                        "GROUP MESSAGES",
                        "arch-grp",
                        archived_groups,
                    ),
                    (
                        "archive-meetings",
                        "MEETINGS",
                        "arch-mtg",
                        archived_meetings,
                    ),
                ] {
                    if group_chats.is_empty() {
                        continue;
                    }
                    let sub_expanded =
                        force_expand || !self.inbox.collapsed_unified.contains(sub_key);
                    let archive_years = group_chats_by_year_month(&group_chats, now, window);
                    let archive_year_keys: Vec<String> = archive_years
                        .iter()
                        .map(|y| format!("{sub_key}-{}", y.key))
                        .collect();
                    let any_arch_year_expanded = archive_years.iter().any(|y| {
                        let yk = format!("{sub_key}-{}", y.key);
                        self.inbox
                            .date_group_overrides
                            .get(&yk)
                            .copied()
                            .unwrap_or(y.default_expanded)
                    });
                    let sub_btn = (sub_expanded && !archive_year_keys.is_empty()).then(|| {
                        fold_children_button(
                            format!("arch-fold-years-{sub_key}"),
                            archive_year_keys,
                            any_arch_year_expanded,
                            sidebar_entity,
                        )
                    });
                    section = section.child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .child(div().flex_1().min_w_0().pl(sub_indent).child(
                                self.unified_section_header_state(
                                    sub_key,
                                    sub_label,
                                    group_chats.len(),
                                    sub_expanded,
                                    cx,
                                ),
                            ))
                            .children(sub_btn),
                    );
                    if !sub_expanded {
                        continue;
                    }
                    for year in archive_years {
                        let year_key = format!("{sub_key}-{}", year.key);
                        let year_expanded = force_expand
                            || self
                                .inbox
                                .date_group_overrides
                                .get(&year_key)
                                .copied()
                                .unwrap_or(year.default_expanded);
                        let year_chat_ids: Vec<String> = year
                            .months
                            .iter()
                            .flat_map(|m| m.chats.iter().map(|c| c.id.clone()))
                            .collect();
                        let arch_month_keys: Vec<String> = year
                            .months
                            .iter()
                            .map(|m| format!("{sub_key}-{}", m.key))
                            .collect();
                        let any_arch_month_expanded = year.months.iter().any(|m| {
                            let mk = format!("{sub_key}-{}", m.key);
                            self.inbox
                                .date_group_overrides
                                .get(&mk)
                                .copied()
                                .unwrap_or(m.default_expanded)
                        });
                        let arch_year_header = self.unified_date_group_header(
                            year_key.clone(),
                            year.label,
                            year_expanded,
                            year.unread_chats,
                            false,
                            year_chat_ids,
                            false,
                            sidebar_entity,
                            cx,
                        );
                        let arch_year_btn =
                            (year_expanded && !arch_month_keys.is_empty()).then(|| {
                                fold_children_button(
                                    format!("arch-fold-months-{year_key}"),
                                    arch_month_keys,
                                    any_arch_month_expanded,
                                    sidebar_entity,
                                )
                            });
                        section = section.child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .child(div().flex_1().min_w_0().child(arch_year_header))
                                .children(arch_year_btn),
                        );
                        if !year_expanded {
                            continue;
                        }
                        for month in year.months {
                            let month_key = format!("{sub_key}-{}", month.key);
                            let month_expanded = force_expand
                                || self
                                    .inbox
                                    .date_group_overrides
                                    .get(&month_key)
                                    .copied()
                                    .unwrap_or(month.default_expanded);
                            let month_chat_ids: Vec<String> =
                                month.chats.iter().map(|c| c.id.clone()).collect();
                            section = section.child(self.unified_date_group_header(
                                month_key,
                                month.label.to_owned(),
                                month_expanded,
                                month.unread_chats,
                                true,
                                month_chat_ids,
                                false,
                                sidebar_entity,
                                cx,
                            ));
                            if !month_expanded {
                                continue;
                            }
                            for chat in &month.chats {
                                let is_sel = *selected == Some(Selection::Chat(chat.id.clone()));
                                section = section.child(self.unified_chat_row(
                                    chat,
                                    &self.state.read(cx).directory,
                                    menu_context,
                                    is_sel,
                                    sidebar_entity,
                                    scope,
                                ));
                            }
                        }
                    }
                }
            }
        }
        section.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn unified_date_group_header(
        &self,
        key: String,
        label: String,
        expanded: bool,
        unread_chats: u32,
        indented: bool,
        chat_ids: Vec<String>,
        archive_action: bool,
        sidebar: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = chat_ids.len();
        let menu_label = if archive_action {
            format!("Archive all in {label} ({count})")
        } else {
            format!("Unarchive all in {label} ({count})")
        };
        let glyph = if archive_action {
            IconName::Check
        } else {
            IconName::Eye
        };
        let sidebar = sidebar.clone();
        div()
            .w_full()
            .child(self.date_group_header(key, label, expanded, unread_chats, indented, cx))
            .context_menu(move |popup, _, _| {
                let sidebar = sidebar.clone();
                let chat_ids = chat_ids.clone();
                popup.item(
                    PopupMenuItem::new(menu_label.clone())
                        .icon(menu_icon(glyph))
                        .on_click(move |_, _, cx| {
                            sidebar.update(cx, |this, cx| {
                                this.set_done_chats(&chat_ids, archive_action, cx);
                            });
                        }),
                )
            })
            .into_any_element()
    }

    fn unified_custom_section_header(
        &self,
        section: &UnifiedFolderSection,
        expanded: bool,
        sidebar: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let cobalt: Hsla = rgb(0x2563eb).into();
        let folder_id = section.folder.id.clone();
        let toggle_sidebar = sidebar.clone();
        let icon_picture = section_icon_picture(
            section.folder.emoji.as_deref(),
            14.,
            &self.state.read(cx).directory,
        );
        let count = section.items.len();
        h_flex()
            .id(SharedString::from(format!(
                "unified-sec-custom-{}",
                section.folder.id
            )))
            .h(px(SECTION_HEADER_HEIGHT))
            .mt(px(8.))
            .px(px(12.))
            .gap(px(6.))
            .items_center()
            .cursor_pointer()
            .hover(|row| row.text_color(theme::text()))
            .child(icon(chevron, 12., cobalt))
            .children(icon_picture)
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cobalt)
                    .child(section.folder.name.clone()),
            )
            .when(count > 0, |row| {
                row.child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::text_faint())
                        .child(count.to_string()),
                )
            })
            .on_click(move |_, _, cx| {
                toggle_sidebar.update(cx, |this, cx| {
                    this.state
                        .update(cx, |state, cx| state.toggle_collapsed(&folder_id, cx));
                });
            })
            .into_any_element()
    }

    fn unified_section_header_state(
        &self,
        key: &'static str,
        label: &'static str,
        count: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.unified_section_header_colored(key, label, count, expanded, None, cx)
    }

    fn unified_section_header_colored(
        &self,
        key: &'static str,
        label: &'static str,
        count: usize,
        expanded: bool,
        title_color: Option<Hsla>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let label_color = title_color.unwrap_or_else(theme::text_muted);
        h_flex()
            .id(SharedString::from(format!("unified-sec-{key}")))
            .h(px(SECTION_HEADER_HEIGHT))
            .mt(px(8.))
            .px(px(12.))
            .gap(px(6.))
            .items_center()
            .cursor_pointer()
            .hover(|row| row.text_color(theme::text()))
            .child(icon(chevron, 12., label_color))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(label_color)
                    .child(label),
            )
            .when(count > 0, |row| {
                row.child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::text_faint())
                        .child(count.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_unified_section(key, cx);
            }))
            .into_any_element()
    }

    fn unified_subdued_section_header(
        &self,
        key: &'static str,
        label: &'static str,
        count: usize,
        expanded: bool,
        has_unread: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let subdued: Hsla = if has_unread {
            theme::accent_text()
        } else {
            rgb(0x4b5563).into()
        };
        h_flex()
            .id(SharedString::from(format!("unified-sec-{key}")))
            .h(px(SECTION_HEADER_HEIGHT - 2.))
            .mt(px(6.))
            .px(px(12.))
            .gap(px(5.))
            .items_center()
            .cursor_pointer()
            .hover(|row| row.text_color(theme::text_muted()))
            .child(icon(chevron, 10., subdued))
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(if has_unread {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(subdued)
                    .child(label),
            )
            .when(count > 0, |row| {
                row.child(
                    div()
                        .text_size(px(10.))
                        .text_color(subdued)
                        .child(count.to_string()),
                )
            })
            .when(has_unread, |row| row.child(unread_dot()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_unified_section(key, cx);
            }))
            .into_any_element()
    }

    fn unified_team_header(
        &self,
        team: &UnifiedTeam,
        expanded: bool,
        hide_action: bool,
        sidebar: &Entity<Self>,
        scope: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let toggle_id = team.team_id.clone();
        let team_channel_ids: Vec<String> =
            team.channels.iter().map(|c| c.channel.id.clone()).collect();
        let count = team_channel_ids.len();
        let menu_label = if hide_action {
            format!("Hide all in {} ({count})", team.team_name)
        } else {
            format!("Unhide all in {} ({count})", team.team_name)
        };
        let glyph = if hide_action {
            IconName::EyeOff
        } else {
            IconName::Eye
        };
        let menu_sidebar = sidebar.clone();
        h_flex()
            .id(SharedString::from(format!(
                "unified-{scope}-team-{}",
                team.team_id
            )))
            .h(px(COMPACT_ROW_HEIGHT))
            .flex_none()
            .mx(px(8.))
            .px(px(6.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|row| row.bg(theme::popup_hover()))
            .child(icon(chevron, 12., theme::text_muted()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(if team.unread {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if team.unread {
                        theme::text()
                    } else {
                        theme::text_soft()
                    })
                    .child(team.team_name.clone()),
            )
            .when(team.unread && !expanded, |row| row.child(unread_dot()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.collapsed_teams.remove(&toggle_id) {
                    this.collapsed_teams.insert(toggle_id.clone());
                }
                super::super::save_collapsed_teams(
                    &this.state.read(cx).store,
                    &this.collapsed_teams,
                );
                cx.notify();
            }))
            .context_menu(move |popup, _, _| {
                let menu_sidebar = menu_sidebar.clone();
                let team_channel_ids = team_channel_ids.clone();
                popup.item(
                    PopupMenuItem::new(menu_label.clone())
                        .icon(menu_icon(glyph))
                        .on_click(move |_, _, cx| {
                            menu_sidebar.update(cx, |this, cx| {
                                this.set_hidden_channels(&team_channel_ids, hide_action, cx);
                            });
                        }),
                )
            })
            .into_any_element()
    }

    fn unified_channel_row(
        &self,
        item: &UnifiedChannel,
        selected: bool,
        sidebar: &Entity<Self>,
        scope: &str,
        team_label: Option<&str>,
    ) -> AnyElement {
        let state = self.state.clone();
        let menu_state = self.state.clone();
        let channel_id = item.channel.id.clone();
        let menu_channel_id = item.channel.id.clone();
        let hide_channel_id = item.channel.id.clone();
        let is_hidden = self.inbox.hidden_channels.contains(&hide_channel_id);
        let hide_sidebar = sidebar.clone();
        let notifications = item.notifications;
        let selection = Selection::Channel(channel_id);
        let highlight_unread = item.unread && is_hidden;
        let text_color = if selected || item.unread {
            theme::text()
        } else {
            theme::text_soft()
        };
        let weight = if item.unread {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        let left_pad = if team_label.is_some() { 8. } else { 22. };
        let display_name = match team_label {
            Some(team) => format!("{} · {team}", item.channel.name),
            None => item.channel.name.clone(),
        };

        h_flex()
            .id(SharedString::from(format!(
                "unified-{scope}-chan-{}",
                item.channel.id
            )))
            .h(px(COMPACT_ROW_HEIGHT))
            .flex_none()
            .mx(px(8.))
            .pl(px(left_pad))
            .pr(px(8.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .when(selected, |row| row.bg(theme::surface_raised()))
            .when(!selected && highlight_unread, |row| {
                row.bg(theme::accent().opacity(0.14))
                    .hover(|row| row.bg(theme::accent().opacity(0.22)))
            })
            .when(!selected && !highlight_unread, |row| {
                row.hover(|row| row.bg(theme::popup_hover()))
            })
            .child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if item.unread {
                        theme::accent_text()
                    } else {
                        theme::text_muted()
                    })
                    .child("#"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(weight)
                    .text_color(text_color)
                    .child(display_name),
            )
            .when(item.unread, |row| row.child(unread_dot()))
            .on_click(move |_, _, cx| {
                let selection = selection.clone();
                state.update(cx, |state, cx| state.select(selection, cx));
            })
            .context_menu(move |popup, window, cx| {
                let label = if is_hidden {
                    "Unhide (move to Channels)"
                } else {
                    "Hide (local)"
                };
                let glyph = if is_hidden {
                    IconName::Eye
                } else {
                    IconName::EyeOff
                };
                let hide_sidebar = hide_sidebar.clone();
                let hide_channel_id = hide_channel_id.clone();
                channel_menu(
                    popup,
                    window,
                    cx,
                    menu_state.clone(),
                    &menu_channel_id,
                    notifications,
                )
                .separator()
                .item(
                    PopupMenuItem::new(label)
                        .icon(menu_icon(glyph))
                        .on_click(move |_, _, cx| {
                            hide_sidebar.update(cx, |this, cx| {
                                this.toggle_hidden_channel(&hide_channel_id, cx);
                            });
                        }),
                )
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn unified_chat_row(
        &self,
        chat: &ChatRecord,
        directory: &crate::data::Directory,
        menu: &MenuContext,
        selected: bool,
        sidebar: &Entity<Self>,
        scope: &str,
    ) -> AnyElement {
        let state = self.state.clone();
        let me = directory.me.as_ref();
        let chat_id = chat.id.clone();
        let title = chat_title(chat);
        let ring = if selected {
            theme::surface_raised()
        } else {
            theme::surface()
        };
        let avatar_spec = avatar_for(chat, me);
        let me_id = me.map(|person| person.user_id.as_str());
        let presence_user = if is_one_on_one(chat) {
            chat.members
                .iter()
                .filter_map(|member| member.user_id.as_deref())
                .find(|uid| Some(*uid) != me_id)
        } else {
            None
        };
        let avatar = spec_avatar(directory, &avatar_spec, COMPACT_AVATAR_SIZE, ring);
        let avatar: AnyElement = match presence_user {
            Some(uid) => with_presence(
                avatar,
                directory.presence_of(uid),
                COMPACT_AVATAR_SIZE,
                ring,
            )
            .into_any_element(),
            None => avatar.into_any_element(),
        };
        let unread = chat.unread;
        let unread_count = directory.unread_counts.get(&chat.id).copied().unwrap_or(0);
        let text_color = if selected || unread {
            theme::text()
        } else {
            theme::text_soft()
        };
        let weight = if unread {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        let menu_context = menu.clone();
        let target = ChatMenuTarget {
            id: chat.id.clone(),
            title: title.clone(),
            folder_id: None,
            unread,
            muted: chat.muted,
            is_group: !is_one_on_one(chat),
            member_count: chat.members.len(),
        };
        let sidebar_clone = sidebar.clone();
        let done_chat_id = chat.id.clone();
        let is_done = self.inbox.done_chats.contains(&done_chat_id);

        let row_tag = (scope != "recent").then(|| chat_row_selector(&chat.id));
        let highlight_unread = unread && is_done;
        let mut row = h_flex()
            .id(SharedString::from(format!(
                "unified-{scope}-chat-{}",
                chat.id
            )))
            .h(px(COMPACT_ROW_HEIGHT))
            .flex_none()
            .mx(px(8.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .when(selected, |row| row.bg(theme::surface_raised()))
            .when(!selected && highlight_unread, |row| {
                row.bg(theme::accent().opacity(0.14))
                    .hover(|row| row.bg(theme::accent().opacity(0.22)))
            })
            .when(!selected && !highlight_unread, |row| {
                row.hover(|row| row.bg(theme::popup_hover()))
            });
        if let Some(row_tag) = row_tag {
            row = row.debug_selector(move || row_tag.clone());
        }
        row.child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(weight)
                    .text_color(text_color)
                    .child(title),
            )
            .when(unread && unread_count > 0, |row| {
                row.child(unread_pill(unread_count))
            })
            .when(unread && unread_count == 0, |row| row.child(unread_dot()))
            .on_click(move |_, _, cx| {
                let selection = Selection::Chat(chat_id.clone());
                state.update(cx, |state, cx| state.select(selection, cx));
            })
            .context_menu(move |popup, window, cx| {
                let label = if is_done {
                    "Unarchive (move to Inbox)"
                } else {
                    "Archive (local)"
                };
                let glyph = if is_done {
                    IconName::Eye
                } else {
                    IconName::Check
                };
                let sidebar = sidebar_clone.clone();
                let done_chat_id = done_chat_id.clone();
                chat_menu(popup, window, cx, &menu_context, &target)
                    .separator()
                    .item(PopupMenuItem::new(label).icon(menu_icon(glyph)).on_click(
                        move |_, _, cx| {
                            sidebar.update(cx, |this, cx| {
                                this.toggle_done_chat(&done_chat_id, cx);
                            });
                        },
                    ))
            })
            .into_any_element()
    }
}

fn collect_team_channels(
    entry: &SidebarTeam,
    pinned_set: &HashSet<&str>,
    query: &str,
    only_unread: bool,
    include_hidden: bool,
    out: &mut Vec<UnifiedChannel>,
) {
    let searching = !query.is_empty();
    for channel in &entry.channels {
        if !searching && !include_hidden && !channel_shown(entry, &channel.id) {
            continue;
        }
        let unread = channel_shows_unread(entry, channel);
        if only_unread && !unread {
            continue;
        }
        if searching
            && !name_matches(query, &channel.name)
            && !name_matches(query, &entry.team.name)
        {
            continue;
        }
        out.push(UnifiedChannel {
            channel: channel.clone(),
            pinned: pinned_set.contains(channel.id.as_str()),
            unread,
            notifications: entry.channel_notifications(&channel.id),
        });
    }
}

fn unread_dot() -> Div {
    div()
        .size(px(7.))
        .flex_none()
        .rounded_full()
        .bg(theme::accent())
}

fn unread_pill(count: u32) -> Div {
    let label = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    div()
        .h(px(16.))
        .min_w(px(18.))
        .px(px(5.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme::accent())
        .text_color(theme::on_accent())
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

struct UnifiedYearGroup {
    key: String,
    label: String,
    default_expanded: bool,
    unread_chats: u32,
    months: Vec<UnifiedMonthGroup>,
}

struct UnifiedMonthGroup {
    key: String,
    label: &'static str,
    default_expanded: bool,
    unread_chats: u32,
    chats: Vec<ChatRecord>,
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Unknown",
    }
}

fn group_chats_by_year_month(
    chats: &[ChatRecord],
    now: chrono::DateTime<Utc>,
    window: DateGroupWindow,
) -> Vec<UnifiedYearGroup> {
    let now_local = now.with_timezone(&Local);
    let cutoff = now - Duration::days(30);
    // Year 0 / month 0 holds chats without a cached last_message_at timestamp.
    let mut by_year: BTreeMap<i32, BTreeMap<u32, Vec<ChatRecord>>> = BTreeMap::new();
    for chat in chats {
        let (year, month) = match chat.last_message_at {
            Some(dt) => {
                let local = dt.with_timezone(&Local);
                (local.year(), local.month())
            }
            None => (0, 0),
        };
        by_year
            .entry(year)
            .or_default()
            .entry(month)
            .or_default()
            .push(chat.clone());
    }
    by_year
        .into_iter()
        .rev()
        .map(|(year, months_map)| {
            let mut year_unread = 0u32;
            let mut year_expanded = false;
            let months: Vec<UnifiedMonthGroup> = months_map
                .into_iter()
                .rev()
                .map(|(month, items)| {
                    let unread_chats = items.iter().filter(|c| c.unread).count() as u32;
                    year_unread += unread_chats;
                    let default_expanded = if year == 0 {
                        false
                    } else {
                        match window {
                            DateGroupWindow::ThisMonth => {
                                year == now_local.year() && month == now_local.month()
                            }
                            DateGroupWindow::Last30Days => items
                                .iter()
                                .any(|c| c.last_message_at.is_some_and(|dt| dt >= cutoff)),
                            DateGroupWindow::Off => true,
                        }
                    };
                    if default_expanded {
                        year_expanded = true;
                    }
                    UnifiedMonthGroup {
                        key: format!("unified-{year}-{month:02}"),
                        label: if month == 0 {
                            "No date yet"
                        } else {
                            month_name(month)
                        },
                        default_expanded,
                        unread_chats,
                        chats: items,
                    }
                })
                .collect();
            UnifiedYearGroup {
                key: format!("unified-{year}"),
                label: if year == 0 {
                    "Earlier / Undated".to_owned()
                } else {
                    year.to_string()
                },
                default_expanded: year_expanded,
                unread_chats: year_unread,
                months,
            }
        })
        .collect()
}

struct UnifiedDayGroup {
    key: String,
    label: String,
    default_expanded: bool,
    unread_chats: u32,
    chats: Vec<ChatRecord>,
}

fn group_chats_by_day(chats: &[ChatRecord], now: chrono::DateTime<Utc>) -> Vec<UnifiedDayGroup> {
    let today = now.with_timezone(&Local).date_naive();
    let recent_cutoff = today - Duration::days(7);
    let mut by_day: BTreeMap<Option<chrono::NaiveDate>, Vec<ChatRecord>> = BTreeMap::new();
    for chat in chats {
        let day = chat
            .last_message_at
            .map(|dt| dt.with_timezone(&Local).date_naive());
        by_day.entry(day).or_default().push(chat.clone());
    }
    by_day
        .into_iter()
        .rev()
        .map(|(date_opt, mut items)| {
            items.sort_by(|a, b| b.last_message_at.cmp(&a.last_message_at));
            let unread_chats = items.iter().filter(|c| c.unread).count() as u32;
            match date_opt {
                Some(date) => {
                    let label = if date == today {
                        format!("Today · {}", date.format("%b %-d"))
                    } else if date == today - Duration::days(1) {
                        format!("Yesterday · {}", date.format("%b %-d"))
                    } else {
                        date.format("%a, %b %-d").to_string()
                    };
                    UnifiedDayGroup {
                        key: format!("day-{}", date.format("%Y-%m-%d")),
                        label,
                        default_expanded: date >= recent_cutoff,
                        unread_chats,
                        chats: items,
                    }
                }
                None => UnifiedDayGroup {
                    key: "day-undated".to_owned(),
                    label: "No date yet".to_owned(),
                    default_expanded: false,
                    unread_chats,
                    chats: items,
                },
            }
        })
        .collect()
}

fn fold_children_button(
    id: String,
    keys: Vec<String>,
    any_expanded: bool,
    sidebar: &Entity<SidebarView>,
) -> Stateful<Div> {
    let btn_sidebar = sidebar.clone();
    let target_expanded = !any_expanded;
    let symbol = if any_expanded { "−" } else { "+" };
    div()
        .id(SharedString::from(id))
        .w(px(20.))
        .h(px(20.))
        .mr(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_muted())
        .hover(|el| el.bg(theme::popup_hover()).text_color(theme::text()))
        .child(symbol)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            btn_sidebar.update(cx, |this, cx| {
                this.set_date_group_overrides(&keys, target_expanded, cx);
            });
        })
}

fn empty_hint(text: &'static str) -> AnyElement {
    div()
        .px(px(20.))
        .py(px(6.))
        .text_size(px(12.))
        .text_color(theme::text_faint())
        .child(text)
        .into_any_element()
}

impl SidebarView {
    pub(in crate::views::sidebar) fn new_chat_draft_row(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (has_draft, active, title, preview) = {
            let state = self.state.read(cx);
            (
                state.has_new_chat_draft(),
                state.new_chat,
                state.new_chat_draft_title(),
                state.new_chat_draft_preview().map(str::to_owned),
            )
        };
        if !has_draft {
            return None;
        }
        let subtitle = match preview {
            Some(text) => format!("{}: {text}", tr("sidebar.quick_view.drafts")),
            None => tr("sidebar.quick_view.drafts"),
        };
        Some(
            h_flex()
                .id("new-chat-draft-row")
                .mx(px(8.))
                .mb(px(4.))
                .px(px(10.))
                .py(px(7.))
                .gap(px(8.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .bg(if active {
                    theme::popup_hover()
                } else {
                    theme::surface_raised()
                })
                .hover(|row| row.bg(theme::row_hover()))
                .child(icon(IconName::Pencil, 14., theme::accent_text()))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(title),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(theme::accent_text())
                                .child(subtitle),
                        ),
                )
                .child(
                    div()
                        .id("discard-new-chat-draft")
                        .size(px(22.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|btn| btn.bg(theme::popup_hover()))
                        .child(icon(IconName::X, 12., theme::text_muted()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.state
                                .update(cx, |state, cx| state.discard_new_chat_draft(cx));
                        })),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |state, cx| state.start_new_chat(cx));
                }))
                .into_any_element(),
        )
    }

    pub(in crate::views::sidebar) fn inbox_chat_list_menu_button(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = self.state.clone();
        let read_only = self.state.read(cx).mode.read_only;
        Button::new("chat-list-more")
            .icon(IconName::Ellipsis)
            .ghost()
            .w(px(NEW_ITEMS_BUTTON_WIDTH))
            .h(px(NEW_CHAT_BUTTON_SIZE))
            .rounded(px(8.))
            .tooltip(tr("sidebar.more_options"))
            .dropdown_menu({
                let view = cx.entity().downgrade();
                let unread_first = self.inbox.unread_first;
                let show_favorites = self.inbox.show_favorites;
                let show_conversations = self.inbox.show_conversations;
                let sort_favorites_by_recent = self.inbox.sort_favorites_by_recent;
                let date_group_window = self.inbox.date_group_window;
                move |menu, _, cx| {
                    let read_state = state.clone();
                    let all_collapsed = view
                        .read_with(cx, |this, cx| this.all_sections_collapsed(cx))
                        .unwrap_or(false);
                    let preview_state = state.clone();
                    let previews = state
                        .read(cx)
                        .directory
                        .section_settings
                        .enabled(ChatSection::MessagePreviews);
                    let unread_view = view.clone();
                    let show_fav_view = view.clone();
                    let show_conversations_view = view.clone();
                    let fav_view = view.clone();
                    let month_view = view.clone();
                    let days_view = view.clone();
                    let off_view = view.clone();
                    menu.item(
                        PopupMenuItem::new(tr("sidebar.mark_all_read"))
                            .icon(menu_icon(IconName::CheckCheck))
                            .disabled(read_only)
                            .on_click(move |_, _, cx| {
                                read_state.update(cx, |state, cx| state.mark_all_chats_read(cx));
                            }),
                    )
                    .item(collapse_all_item(&view, all_collapsed))
                    .item(
                        PopupMenuItem::new(tr("sidebar.show_message_previews"))
                            .checked(previews)
                            .disabled(read_only)
                            .on_click(move |_, _, cx| {
                                preview_state.update(cx, |state, cx| {
                                    state.set_chat_section(
                                        ChatSection::MessagePreviews,
                                        !previews,
                                        cx,
                                    )
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Unread first")
                            .checked(unread_first)
                            .on_click(move |_, _, cx| {
                                let _ = unread_view.update(cx, |this, cx| {
                                    this.inbox.unread_first = !this.inbox.unread_first;
                                    super::save_bool_meta(
                                        &this.state.read(cx).store,
                                        super::SIDEBAR_UNREAD_FIRST_META_KEY,
                                        this.inbox.unread_first,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Show favorites")
                            .checked(show_favorites)
                            .on_click(move |_, _, cx| {
                                let _ = show_fav_view.update(cx, |this, cx| {
                                    this.inbox.show_favorites = !this.inbox.show_favorites;
                                    super::save_bool_meta(
                                        &this.state.read(cx).store,
                                        super::SIDEBAR_SHOW_FAVORITES_META_KEY,
                                        this.inbox.show_favorites,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Show Teams, Direct, and Meetings")
                            .checked(show_conversations)
                            .on_click(move |_, _, cx| {
                                let _ = show_conversations_view
                                    .update(cx, |this, cx| this.toggle_show_conversations(cx));
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Sort favorites by recent")
                            .checked(sort_favorites_by_recent)
                            .on_click(move |_, _, cx| {
                                let _ = fav_view.update(cx, |this, cx| {
                                    this.inbox.sort_favorites_by_recent =
                                        !this.inbox.sort_favorites_by_recent;
                                    super::save_bool_meta(
                                        &this.state.read(cx).store,
                                        super::SIDEBAR_SORT_FAVORITES_RECENT_META_KEY,
                                        this.inbox.sort_favorites_by_recent,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("Group by date: This month")
                            .checked(date_group_window == DateGroupWindow::ThisMonth)
                            .on_click(move |_, _, cx| {
                                let _ = month_view.update(cx, |this, cx| {
                                    this.inbox.date_group_window = DateGroupWindow::ThisMonth;
                                    this.inbox.date_group_overrides.clear();
                                    super::save_date_group_window(
                                        &this.state.read(cx).store,
                                        this.inbox.date_group_window,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Group by date: Last 30 days")
                            .checked(date_group_window == DateGroupWindow::Last30Days)
                            .on_click(move |_, _, cx| {
                                let _ = days_view.update(cx, |this, cx| {
                                    this.inbox.date_group_window = DateGroupWindow::Last30Days;
                                    this.inbox.date_group_overrides.clear();
                                    super::save_date_group_window(
                                        &this.state.read(cx).store,
                                        this.inbox.date_group_window,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Group by date: Off")
                            .checked(date_group_window == DateGroupWindow::Off)
                            .on_click(move |_, _, cx| {
                                let _ = off_view.update(cx, |this, cx| {
                                    this.inbox.date_group_window = DateGroupWindow::Off;
                                    this.inbox.date_group_overrides.clear();
                                    super::save_date_group_window(
                                        &this.state.read(cx).store,
                                        this.inbox.date_group_window,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .separator()
                    .item(customize_view_item(&state))
                }
            })
    }

    /// Reveals every team's hidden channels here and opens the Teams sections.
    pub(super) fn show_all_channels(&mut self, cx: &mut Context<Self>) {
        let team_ids: Vec<String> = self
            .state
            .read(cx)
            .sidebar
            .teams
            .iter()
            .map(|team| team.team.id.clone())
            .collect();
        self.revealed_channel_teams.extend(team_ids.iter().cloned());
        self.inbox.collapsed_unified.remove("channels");
        self.inbox.collapsed_unified.remove("hidden-channels");
        self.collapsed_teams.retain(|id| !team_ids.contains(id));
        super::super::save_collapsed_teams(&self.state.read(cx).store, &self.collapsed_teams);
        if !self.inbox.show_conversations {
            self.inbox.show_conversations = true;
            super::save_bool_meta(
                &self.state.read(cx).store,
                super::SIDEBAR_SHOW_CONVERSATIONS_META_KEY,
                true,
            );
        }
        cx.notify();
    }

    pub(super) fn hide_revealed_channels(&mut self, cx: &mut Context<Self>) {
        self.revealed_channel_teams.clear();
        cx.notify();
    }

    pub(super) fn toggle_show_conversations(&mut self, cx: &mut Context<Self>) {
        self.inbox.show_conversations = !self.inbox.show_conversations;
        super::save_bool_meta(
            &self.state.read(cx).store,
            super::SIDEBAR_SHOW_CONVERSATIONS_META_KEY,
            self.inbox.show_conversations,
        );
        cx.notify();
    }

    fn custom_section_ids(&self, cx: &App) -> Vec<String> {
        let folders = &self.state.read(cx).directory.folders;
        folders
            .iter()
            .filter(|folder| folder.kind == FolderKind::UserCreated)
            .map(|folder| folder.id.clone())
            .collect()
    }

    /// Whether the open list shows the teams: upstream's combined view, or the Inbox's Teams pill.
    pub(in crate::views::sidebar) fn inbox_lists_teams(&self, cx: &App) -> bool {
        lists_channels(self.tab, self.state.read(cx))
            || self.inbox.enabled()
                && (self.chat_filter.has(ChatFilterPill::Channels)
                    || !self.chat_filter.text.trim().is_empty())
    }

    /// Whether the Inbox has nothing left to close. A search and the Unread filter hold rows open.
    pub(in crate::views::sidebar) fn all_inbox_sections_collapsed(&self, cx: &App) -> bool {
        if !self.chat_filter.text.trim().is_empty() || self.chat_filter.has(ChatFilterPill::Unread)
        {
            return false;
        }
        let state = self.state.read(cx);
        let sections_closed = self.tab != SidebarTab::Chats
            || (SECTION_KEYS
                .iter()
                .all(|key| self.inbox.collapsed_unified.contains(key))
                && self
                    .custom_section_ids(cx)
                    .iter()
                    .filter(|id| !is_pending_folder(id))
                    .all(|id| state.collapsed.contains(id)));
        let teams_closed = !self.inbox_lists_teams(cx)
            || state
                .sidebar
                .teams
                .iter()
                .all(|entry| !team_expanded(&entry.team.id, &self.collapsed_teams));
        sections_closed && teams_closed
    }

    /// Collapses every section and team of the open list, or expands them when all are already collapsed.
    pub fn collapse_list(&mut self, cx: &mut Context<Self>) {
        if self.all_sections_collapsed(cx) {
            if self.tab == SidebarTab::Chats {
                let mut section_ids = self.section_ids.borrow().clone();
                if self.inbox.enabled() {
                    self.inbox.collapsed_unified.clear();
                    self.inbox.date_group_overrides.clear();
                    section_ids = self.custom_section_ids(cx);
                    cx.notify();
                }
                if lists_channels(self.tab, self.state.read(cx)) {
                    section_ids.push(TEAMS_SECTION_ID.to_owned());
                }
                self.state
                    .update(cx, |state, cx| state.expand_sections(&section_ids, cx));
            }
            if self.inbox_lists_teams(cx) {
                self.expand_all_teams(cx);
            }
            return;
        }
        if self.tab == SidebarTab::Chats {
            let mut section_ids = if self.inbox.enabled() {
                self.inbox.collapsed_unified.extend(SECTION_KEYS);
                self.custom_section_ids(cx)
            } else {
                self.section_ids.borrow().clone()
            };
            if !self.inbox.enabled() && lists_channels(self.tab, self.state.read(cx)) {
                section_ids.push(super::super::TEAMS_SECTION_ID.to_owned());
            }
            if !section_ids.is_empty() {
                self.state
                    .update(cx, |state, cx| state.collapse_sections(&section_ids, cx));
            }
            cx.notify();
        }
        if self.inbox_lists_teams(cx) {
            self.collapse_all_teams(cx);
        }
    }

    pub fn collapsed_section_count(&self) -> usize {
        self.inbox.collapsed_unified.len()
    }

    fn date_group_header(
        &self,
        key: String,
        label: String,
        expanded: bool,
        unread_chats: u32,
        indented: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let toggle_key = key.clone();
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        h_flex()
            .id(SharedString::from(format!("date-group-{key}")))
            .h(px(SECTION_HEIGHT))
            .pl(px(if indented { 24. } else { 14. }))
            .pr(px(14.))
            .gap(px(6.))
            .items_center()
            .cursor_pointer()
            .rounded(px(6.))
            .hover(|row| row.bg(theme::popup_hover()))
            .child(icon(chevron, 12., theme::text_muted()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(if indented { 12. } else { 12.5 }))
                    .font_weight(if indented {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .text_color(if indented {
                        theme::text_soft()
                    } else {
                        theme::text()
                    })
                    .child(label),
            )
            .when(!expanded && unread_chats > 0, |row| {
                row.child(count_badge(unread_chats, false))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.inbox
                    .date_group_overrides
                    .insert(toggle_key.clone(), !expanded);
                cx.notify();
            }))
    }

    fn toggle_done_chat(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        if !self.inbox.done_chats.remove(chat_id) {
            self.inbox.done_chats.insert(chat_id.to_owned());
        }
        super::save_done_chats(&self.state.read(cx).store, &self.inbox.done_chats);
        cx.notify();
    }

    pub(super) fn set_done_chats(
        &mut self,
        chat_ids: &[String],
        archived: bool,
        cx: &mut Context<Self>,
    ) {
        for chat_id in chat_ids {
            if archived {
                self.inbox.done_chats.insert(chat_id.clone());
            } else {
                self.inbox.done_chats.remove(chat_id);
            }
        }
        super::save_done_chats(&self.state.read(cx).store, &self.inbox.done_chats);
        cx.notify();
    }

    pub(super) fn toggle_hidden_channel(&mut self, channel_id: &str, cx: &mut Context<Self>) {
        if !self.inbox.hidden_channels.remove(channel_id) {
            self.inbox.hidden_channels.insert(channel_id.to_owned());
        }
        super::save_hidden_channels(&self.state.read(cx).store, &self.inbox.hidden_channels);
        cx.notify();
    }

    pub(super) fn set_hidden_channels(
        &mut self,
        channel_ids: &[String],
        hidden: bool,
        cx: &mut Context<Self>,
    ) {
        for channel_id in channel_ids {
            if hidden {
                self.inbox.hidden_channels.insert(channel_id.clone());
            } else {
                self.inbox.hidden_channels.remove(channel_id);
            }
        }
        super::save_hidden_channels(&self.state.read(cx).store, &self.inbox.hidden_channels);
        cx.notify();
    }
}

/// Teams channel menu: Move to, then the user's chat sections, like the chat menu.
fn move_to_submenu(
    popup: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    state: &Entity<AppState>,
    channel_id: &str,
) -> PopupMenu {
    let folders = state.read(cx).channel_move_targets(channel_id);
    let (state, channel_id) = (state.clone(), channel_id.to_owned());
    popup.submenu_with_icon(
        Some(menu_icon(channel_menu_icon(ChannelMenuItem::MoveTo))),
        ChannelMenuItem::MoveTo.label(),
        window,
        cx,
        move |submenu, _, _| {
            folders.iter().fold(submenu, |submenu, (folder_id, name)| {
                let (state, channel_id, folder_id) =
                    (state.clone(), channel_id.clone(), folder_id.clone());
                submenu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| {
                        state.move_chat(&channel_id, Some(&folder_id), cx)
                    });
                }))
            })
        },
    )
}

fn channel_menu_icon(item: ChannelMenuItem) -> IconName {
    match item {
        ChannelMenuItem::Notifications => IconName::Bell,
        ChannelMenuItem::Pin => IconName::Pin,
        ChannelMenuItem::Unpin => IconName::PinOff,
        ChannelMenuItem::MoveTo => IconName::Folder,
        ChannelMenuItem::RemoveFromSection => IconName::FolderMinus,
        ChannelMenuItem::Show => IconName::Eye,
        ChannelMenuItem::Hide => IconName::EyeOff,
        ChannelMenuItem::EditChannel => IconName::Pencil,
        ChannelMenuItem::ManageChannel => IconName::Settings,
        ChannelMenuItem::CopyLinkAndEmail | ChannelMenuItem::CopyLink => IconName::Link,
        ChannelMenuItem::ShareChannel => IconName::Share,
        ChannelMenuItem::ArchiveChannel => IconName::Archive,
        ChannelMenuItem::RestoreChannel => IconName::ArchiveRestore,
        ChannelMenuItem::DeleteChannel => IconName::Trash,
        ChannelMenuItem::PopOut => IconName::ExternalLink,
        ChannelMenuItem::Workflows => IconName::Zap,
        ChannelMenuItem::LeaveChannel => IconName::LogOut,
    }
}

fn notifications_submenu(
    popup: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    state: &Entity<AppState>,
    channel_id: &str,
    notifications: ChannelNotifications,
) -> PopupMenu {
    let (state, channel_id) = (state.clone(), channel_id.to_owned());
    popup.submenu_with_icon(
        Some(menu_icon(IconName::Bell)),
        tr("sidebar.notifications"),
        window,
        cx,
        move |submenu, _, _| {
            let level_item = |label: String, level: ChannelNotificationLevel| {
                let (state, channel_id) = (state.clone(), channel_id.clone());
                PopupMenuItem::new(label)
                    .checked(notifications.level == level)
                    .on_click(move |_, _, cx| {
                        let changed = ChannelNotifications {
                            level,
                            include_replies: notifications.include_replies
                                && level != ChannelNotificationLevel::Off,
                        };
                        state.update(cx, |state, cx| {
                            state.set_channel_notifications(&channel_id, changed, cx)
                        });
                    })
            };
            let (replies_state, replies_id) = (state.clone(), channel_id.clone());
            submenu
                .item(level_item(
                    tr("sidebar.notify_banner_activity"),
                    ChannelNotificationLevel::BannerAndFeed,
                ))
                .item(level_item(
                    tr("sidebar.notify_activity_only"),
                    ChannelNotificationLevel::Feed,
                ))
                .item(level_item(
                    tr("sidebar.notify_off"),
                    ChannelNotificationLevel::Off,
                ))
                .separator()
                .item(
                    PopupMenuItem::new(tr("sidebar.include_thread_replies"))
                        .checked(notifications.include_replies)
                        .disabled(notifications.level == ChannelNotificationLevel::Off)
                        .on_click(move |_, _, cx| {
                            let changed = ChannelNotifications {
                                level: notifications.level,
                                include_replies: !notifications.include_replies,
                            };
                            replies_state.update(cx, |state, cx| {
                                state.set_channel_notifications(&replies_id, changed, cx)
                            });
                        }),
                )
        },
    )
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use chrono::{Duration, Utc};
    use store::{ChannelRecord, ChatRecord, SidebarTeam, TeamRecord, TeamRights};

    use super::{
        InboxSection, RecentEntry, RecentItem, collect_favorite_items, collect_folder_sections,
        collect_recent_items, collect_team_channels, load_section_order, move_section,
        reorder_section, save_section_order,
    };
    use crate::data::{FolderInfo, FolderKind};
    use state::chat_settings_actions::RecentSectionSettings;

    fn test_chat(id: &str, kind: &str, ts: chrono::DateTime<Utc>, unread: bool) -> ChatRecord {
        ChatRecord {
            id: id.to_owned(),
            kind: kind.to_owned(),
            title: id.to_owned(),
            member_summary: String::new(),
            last_message_at: Some(ts),
            preview_at: None,
            last_read_at: None,
            read_from_server: false,
            unread,
            muted: false,
            keeps_stored_time: false,
            members: Vec::new(),
            bots: Vec::new(),
            last_message_preview: None,
            last_message_sender_id: None,
            last_message_sender_name: None,
            last_message_deleted: false,
            last_event_system: false,
            keeps_stored_preview: false,
            without_last_message: false,
            picture_url: None,
            picture_known: false,
            threaded: None,
            request: None,
            writing: None,
            marked_unread: false,
            mark_changed_at: None,
            meeting_answer: None,
        }
    }

    fn test_team(
        team_id: &str,
        channel_id: &str,
        ts: chrono::DateTime<Utc>,
        unread: bool,
    ) -> SidebarTeam {
        SidebarTeam {
            team: TeamRecord {
                id: team_id.to_owned(),
                name: "Platform".to_owned(),
            },
            channels: vec![ChannelRecord {
                id: channel_id.to_owned(),
                team_id: team_id.to_owned(),
                name: "General".to_owned(),
                membership_type: None,
                last_message_at: Some(ts),
                unread,
            }],
            hidden: false,
            rights: TeamRights::default(),
            hidden_channel_ids: Vec::new(),
            threaded_channel_ids: Vec::new(),
            notifications: HashMap::new(),
            mentions: HashMap::new(),
            access: HashMap::new(),
        }
    }

    fn item_id(item: &RecentItem) -> &str {
        match &item.entry {
            RecentEntry::Chat(chat) => &chat.id,
            RecentEntry::Channel { channel, .. } => &channel.channel.id,
        }
    }

    #[test]
    fn recent_items_respect_retention_window_and_sort_newest_first() {
        let now = Utc::now();
        let chats = vec![
            test_chat("dm-recent", "oneOnOne", now - Duration::hours(2), false),
            test_chat("dm-expired", "oneOnOne", now - Duration::days(4), true),
            test_chat("grp-recent", "group", now - Duration::hours(1), true),
            test_chat("mtg-recent", "meeting", now - Duration::days(2), false),
        ];
        let teams = vec![test_team(
            "t1",
            "ch-recent",
            now - Duration::minutes(30),
            true,
        )];
        let pinned = HashSet::new();

        let items = collect_recent_items(
            RecentSectionSettings::default(),
            now,
            &chats,
            &teams,
            &pinned,
            "",
            false,
        );
        let ids: Vec<&str> = items.iter().map(item_id).collect();
        assert_eq!(
            ids,
            vec!["ch-recent", "grp-recent", "dm-recent", "mtg-recent"]
        );

        let unread_only = collect_recent_items(
            RecentSectionSettings::default(),
            now,
            &chats,
            &teams,
            &pinned,
            "",
            true,
        );
        let unread_ids: Vec<&str> = unread_only.iter().map(item_id).collect();
        assert_eq!(unread_ids, vec!["ch-recent", "grp-recent"]);
    }

    #[test]
    fn recent_items_respect_enabled_and_type_toggles() {
        let now = Utc::now();
        let chats = vec![
            test_chat("dm", "oneOnOne", now - Duration::hours(1), false),
            test_chat("grp", "group", now - Duration::hours(2), false),
            test_chat("mtg", "meeting", now - Duration::hours(3), false),
        ];
        let teams = vec![test_team("t1", "ch", now - Duration::hours(4), false)];
        let pinned = HashSet::new();

        let disabled = RecentSectionSettings {
            enabled: false,
            ..RecentSectionSettings::default()
        };
        assert!(collect_recent_items(disabled, now, &chats, &teams, &pinned, "", false).is_empty());

        let only_dm_and_chan = RecentSectionSettings {
            enabled: true,
            days: 7,
            include_dms: true,
            include_groups: false,
            include_meetings: false,
            include_channels: true,
            ..RecentSectionSettings::default()
        };
        let filtered =
            collect_recent_items(only_dm_and_chan, now, &chats, &teams, &pinned, "", false);
        let ids: Vec<&str> = filtered.iter().map(item_id).collect();
        assert_eq!(ids, vec!["dm", "ch"]);
    }

    #[test]
    fn inbox_section_order_persists_reorders_and_appends_missing_defaults() {
        let store = store::Store::open_in_memory().unwrap();
        let mut order = load_section_order(&store);
        assert_eq!(order, InboxSection::DEFAULT_ORDER);
        assert_eq!(order[0], InboxSection::Favorites);
        assert_eq!(order[1], InboxSection::Recent);

        assert!(reorder_section(
            &mut order,
            InboxSection::Meetings,
            InboxSection::Favorites
        ));
        assert_eq!(
            order,
            vec![
                InboxSection::Meetings,
                InboxSection::Favorites,
                InboxSection::Recent,
                InboxSection::TeamsChannels,
                InboxSection::DirectMessages,
            ]
        );

        assert!(move_section(&mut order, InboxSection::Recent, 1));
        assert_eq!(
            order,
            vec![
                InboxSection::Meetings,
                InboxSection::Favorites,
                InboxSection::TeamsChannels,
                InboxSection::Recent,
                InboxSection::DirectMessages,
            ]
        );
        assert!(!move_section(&mut order, InboxSection::Meetings, -1));

        save_section_order(&store, &order);
        assert_eq!(load_section_order(&store), order);

        store
            .set_meta("sidebar_unified_section_order", "dms,unknown,dms")
            .unwrap();
        assert_eq!(
            load_section_order(&store),
            vec![
                InboxSection::DirectMessages,
                InboxSection::Favorites,
                InboxSection::Recent,
                InboxSection::TeamsChannels,
                InboxSection::Meetings,
            ]
        );
    }

    #[test]
    fn favorite_items_collect_chats_and_channels_and_respect_filters() {
        let now = Utc::now();
        let chats = vec![
            test_chat("dm-read", "oneOnOne", now - Duration::hours(1), false),
            test_chat("dm-unread", "oneOnOne", now - Duration::hours(3), true),
            test_chat("dm-other", "oneOnOne", now, true),
        ];
        let teams = vec![test_team("t1", "ch-fav", now - Duration::hours(2), false)];
        let folders = vec![FolderInfo {
            id: "fav".into(),
            name: "Favorites".into(),
            kind: FolderKind::Favorites,
            expanded: Some(true),
            sort: teams_core::FolderSort::Custom,
            unread_only: false,
            emoji: None,
            conversation_ids: vec!["dm-read".into(), "ch-fav".into(), "dm-unread".into()],
        }];
        let pinned = HashSet::new();
        fn entry_id(entry: &RecentEntry) -> &str {
            match entry {
                RecentEntry::Chat(chat) => chat.id.as_str(),
                RecentEntry::Channel { channel, .. } => channel.channel.id.as_str(),
            }
        }

        let items =
            collect_favorite_items(&folders, &chats, &teams, &pinned, "", false, true, true);
        let ids: Vec<&str> = items.iter().map(entry_id).collect();
        assert_eq!(ids, vec!["dm-unread", "dm-read", "ch-fav"]);

        let unread =
            collect_favorite_items(&folders, &chats, &teams, &pinned, "", true, true, true);
        let unread_ids: Vec<&str> = unread.iter().map(entry_id).collect();
        assert_eq!(unread_ids, vec!["dm-unread"]);
    }

    #[test]
    fn custom_sections_keep_folder_order_and_respect_sort_and_unread_only() {
        fn entry_id(entry: &RecentEntry) -> &str {
            match entry {
                RecentEntry::Chat(chat) => chat.id.as_str(),
                RecentEntry::Channel { channel, .. } => channel.channel.id.as_str(),
            }
        }
        fn folder(
            id: &str,
            name: &str,
            kind: FolderKind,
            sort: teams_core::FolderSort,
            unread_only: bool,
            ids: &[&str],
        ) -> FolderInfo {
            FolderInfo {
                id: id.into(),
                name: name.into(),
                kind,
                expanded: Some(true),
                sort,
                unread_only,
                emoji: None,
                conversation_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
            }
        }

        let now = Utc::now();
        let chats = vec![
            test_chat("a", "oneOnOne", now - Duration::hours(3), false),
            test_chat("b", "oneOnOne", now - Duration::hours(1), true),
            test_chat("c", "oneOnOne", now - Duration::hours(2), false),
            test_chat("d", "group", now - Duration::hours(4), true),
        ];
        let teams = vec![test_team("t1", "ch", now - Duration::hours(5), false)];
        let folders = vec![
            folder(
                "fav",
                "Favorites",
                FolderKind::Favorites,
                teams_core::FolderSort::Custom,
                false,
                &["a"],
            ),
            folder(
                "work",
                "Work",
                FolderKind::UserCreated,
                teams_core::FolderSort::MostRecent,
                false,
                &["a", "b", "c"],
            ),
            folder(
                "todo",
                "Todo",
                FolderKind::UserCreated,
                teams_core::FolderSort::Custom,
                true,
                &["d", "c", "ch"],
            ),
        ];
        let pinned = HashSet::new();

        let sections =
            collect_folder_sections(&folders, &chats, &teams, &pinned, "", false, false, false);
        let names: Vec<&str> = sections.iter().map(|s| s.folder.name.as_str()).collect();
        assert_eq!(names, vec!["Favorites", "Work", "Todo"]);
        let work_ids: Vec<&str> = sections[1].items.iter().map(entry_id).collect();
        // Most-recent first; "a" already shown under Favorites.
        assert_eq!(work_ids, vec!["b", "c"]);
        let todo_ids: Vec<&str> = sections[2].items.iter().map(entry_id).collect();
        // Unread-only folder: only the unread chat, in custom order.
        assert_eq!(todo_ids, vec!["d"]);
    }

    #[test]
    fn revealed_team_channels_include_hidden_channels() {
        let now = Utc::now();
        let mut team = test_team("t1", "ch-hidden", now, false);
        team.channels.push(ChannelRecord {
            id: "ch-shown".into(),
            team_id: "t1".into(),
            name: "Shown".into(),
            membership_type: None,
            last_message_at: Some(now),
            unread: false,
        });
        team.hidden_channel_ids = vec!["ch-hidden".into()];
        let pinned = HashSet::new();

        let mut shown = Vec::new();
        collect_team_channels(&team, &pinned, "", false, false, &mut shown);
        let shown_ids: Vec<&str> = shown.iter().map(|c| c.channel.id.as_str()).collect();
        assert_eq!(shown_ids, vec!["ch-shown"]);

        let mut all = Vec::new();
        collect_team_channels(&team, &pinned, "", false, true, &mut all);
        let all_ids: Vec<&str> = all.iter().map(|c| c.channel.id.as_str()).collect();
        assert_eq!(all_ids, vec!["ch-hidden", "ch-shown"]);
    }

    #[test]
    fn conversations_toggle_hidden_when_noop() {
        use super::show_conversations_toggle;

        // No items in any pill-enabled section -> hidden.
        assert!(!show_conversations_toggle(
            false, false, true, false, true, false, true, false,
        ));
        // Items exist, but their pills are disabled -> hidden.
        assert!(!show_conversations_toggle(
            false, false, false, true, false, true, false, true,
        ));
        // Search forces matching sections open -> hidden.
        assert!(!show_conversations_toggle(
            true, false, true, true, true, true, true, true,
        ));
        // Done filter disables Teams/Meetings and forces Direct open -> hidden.
        assert!(!show_conversations_toggle(
            false, true, false, false, true, true, false, false,
        ));
        // Any single pill-enabled section with items in normal view -> shown.
        assert!(show_conversations_toggle(
            false, false, true, true, false, false, false, false,
        ));
        assert!(show_conversations_toggle(
            false, false, false, false, true, true, false, false,
        ));
        assert!(show_conversations_toggle(
            false, false, false, false, false, false, true, true,
        ));
    }
}
