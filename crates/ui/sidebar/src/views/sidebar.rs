use std::collections::{HashMap, HashSet};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use store::{ChannelNotificationLevel, ChannelNotifications, Store};
use teams_core::ChatSection;

use super::activity_panel::ActivityPanel;
use super::channel_admin_dialogs::{confirm_delete_channel, open_edit_channel_dialog};
use super::last_views::LastViews;
use super::profile_card::previews_profile;
use super::scroll_edge::{scroll_offset, with_top_edge};
use super::section_dialog::{SectionNameTarget, open_section_name_dialog};
use super::shortcuts::{COLLAPSE_ALL_LABEL, MARK_ALL_READ_LABEL, keys_for_label};
use super::widgets::{
    count_badge, icon, menu_hint_row, menu_icon, page_header, symbol, unread_marker,
};
use crate::agents::AgentsPanel;
use crate::app_state::{AppEvent, AppState, QuickView, Selection};
use crate::channel_filter::ChannelFilter;
use crate::channel_menu::{
    ChannelMenuItem, MenuEntry, TeamMenuItem, TeamMenuState, channel_menu_entries,
    team_menu_entries,
};
use crate::chat_actions::TITLE_LIMIT;
use crate::chat_filter::{ChatFilter, ChatFilterPill, filtered_sections, has_no_matches};
use crate::data::{AvatarState, Directory, is_pending_folder};
use crate::format;
use crate::i18n::{tr, tr_args};
use crate::local_previews::LocalPreview;
use crate::notice::truncated;
use crate::settings_section::SettingsSection;
use crate::sidebar_model::{
    ChannelOrderInput, DateGroupWindow, Step, step_id, visible_channel_ids,
};
use crate::theme;

pub mod chat_filter_bar;
mod unified;

pub const SIDEBAR_SCROLL_DIVIDER: &str = "shell/islands/sidebar/divider-scroll";
const COLLAPSED_TEAMS_META_KEY: &str = "sidebar_collapsed_teams";
const CHAT_FILTER_PILLS_META_KEY: &str = "sidebar_unified_filter_pills";
pub(super) const DEFAULT_SCOPE_PILLS: [crate::chat_filter::ChatFilterPill; 4] = [
    crate::chat_filter::ChatFilterPill::Channels,
    crate::chat_filter::ChatFilterPill::Direct,
    crate::chat_filter::ChatFilterPill::Groups,
    crate::chat_filter::ChatFilterPill::Meetings,
];
const SECTION_HEIGHT: f32 = 30.;
const NEW_CHAT_BUTTON_SIZE: f32 = 32.;
const NEW_ITEMS_BUTTON_WIDTH: f32 = 20.;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Activity,
    Chats,
    Channels,
    Calendar,
    Calls,
    Agents,
}

impl SidebarTab {
    fn title(self) -> String {
        match self {
            SidebarTab::Activity => tr("rail.activity"),
            SidebarTab::Chats => tr("rail.chat"),
            SidebarTab::Channels => tr("rail.teams"),
            SidebarTab::Calendar => tr("rail.calendar"),
            SidebarTab::Calls => tr("rail.calls"),
            SidebarTab::Agents => tr("rail.agents"),
        }
    }

    /// The name a saved view uses for this tab.
    pub fn key(self) -> &'static str {
        match self {
            SidebarTab::Activity => "activity",
            SidebarTab::Chats => "chats",
            SidebarTab::Channels => "channels",
            SidebarTab::Calendar => "calendar",
            SidebarTab::Calls => "calls",
            SidebarTab::Agents => "agents",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [
            SidebarTab::Activity,
            SidebarTab::Chats,
            SidebarTab::Channels,
            SidebarTab::Calendar,
            SidebarTab::Calls,
            SidebarTab::Agents,
        ]
        .into_iter()
        .find(|tab| tab.key() == key)
    }
}

pub fn chat_row_selector(chat_id: &str) -> String {
    format!("chat-row/{chat_id}")
}

struct DragGhost {
    title: String,
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.))
            .py(px(6.))
            .rounded(px(8.))
            .bg(theme::surface_raised())
            .border_1()
            .border_color(theme::accent())
            .text_size(px(13.))
            .text_color(theme::text())
            .child(self.title.clone())
    }
}

/// Teams are listed in their own tab, or below the chats in the combined view.
fn lists_channels(tab: SidebarTab, state: &AppState) -> bool {
    match tab {
        SidebarTab::Channels => true,
        SidebarTab::Chats => state.combined_chat_view(),
        _ => false,
    }
}

fn customize_view_item(state: &Entity<AppState>) -> PopupMenuItem {
    let state = state.clone();
    PopupMenuItem::new(tr("settings.chats.customize_view"))
        .icon(menu_icon(IconName::Settings))
        .on_click(move |_, _, cx| {
            state.update(cx, |state, cx| {
                state.open_settings(SettingsSection::Chats, cx)
            });
        })
}

fn new_section_item(state: &Entity<AppState>, read_only: bool) -> PopupMenuItem {
    let state = state.clone();
    PopupMenuItem::new(tr("sidebar.new_section"))
        .icon(menu_icon(IconName::Plus))
        .disabled(read_only)
        .on_click(move |_, window, cx| {
            open_section_name_dialog(state.clone(), SectionNameTarget::New, window, cx);
        })
}

fn new_chat_item(state: &Entity<AppState>) -> PopupMenuItem {
    let state = state.clone();
    PopupMenuItem::new(tr("sidebar.new_message"))
        .icon(menu_icon(IconName::MessageSquare))
        .on_click(move |_, _, cx| state.update(cx, |state, cx| state.start_new_chat(cx)))
}

pub enum SidebarEvent {
    RestoreFocus,
    TabChanged,
}

impl EventEmitter<SidebarEvent> for SidebarView {}

pub struct SidebarView {
    state: Entity<AppState>,
    tab: SidebarTab,
    activity_panel: Entity<ActivityPanel>,
    agents_panel: Option<Entity<AgentsPanel>>,
    collapsed_teams: HashSet<String>,
    revealed_channel_teams: HashSet<String>,
    hidden_teams_open: bool,
    chats_scroll: ScrollHandle,
    chat_filter: ChatFilter,
    done_chats: HashSet<String>,
    hidden_channels: HashSet<String>,
    collapsed_unified: HashSet<&'static str>,
    unified_section_order: Vec<unified::InboxSection>,
    selecting_month: Option<String>,
    selected_days: HashSet<String>,
    long_press_task: Option<Task<()>>,
    unread_first: bool,
    show_favorites: bool,
    /// Teams, Direct and Meetings, shown or hidden together.
    show_conversations: bool,
    sort_favorites_by_recent: bool,
    date_group_window: DateGroupWindow,
    date_group_overrides: HashMap<String, bool>,
    filter_box_open: bool,
    filter_input: Option<Entity<InputState>>,
    filter_subscription: Option<Subscription>,
    last_views: LastViews,
    _activity_observation: Subscription,
    _subscription: Subscription,
    _agent_observation: Option<Subscription>,
    _runs_observation: Option<Subscription>,
}

impl SidebarView {
    pub fn new(
        state: Entity<AppState>,
        activity_panel: Entity<ActivityPanel>,
        agents_panel: Option<Entity<AgentsPanel>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(&state, |this, state, event: &AppEvent, cx| {
            if matches!(event, AppEvent::Selection) {
                if let Some(selection) = &state.read(cx).selection {
                    this.last_views.remember(selection);
                }
                if state.read(cx).new_chat {
                    this.tab = SidebarTab::Chats;
                }
                this.expand_team_of_selection(cx);
            }
            if matches!(
                event,
                AppEvent::Sidebar
                    | AppEvent::CallHistory
                    | AppEvent::Selection
                    | AppEvent::Directory
                    | AppEvent::Typing
                    | AppEvent::LocalPreviews
                    | AppEvent::Messages(_)
                    | AppEvent::Saved
                    | AppEvent::Pins(_)
                    | AppEvent::Refresh
            ) {
                cx.notify();
            }
        });
        let agent_observation =
            crate::agent_api::handle(cx).map(|api| cx.observe(&api, |_, _, cx| cx.notify()));
        let runs_observation = crate::agents::runs_handle(cx).map(|runs| {
            cx.observe(&runs, |view, _, cx| {
                if view.tab == SidebarTab::Agents && !crate::agents::agents_enabled(cx) {
                    view.open_tab(SidebarTab::Chats, cx);
                }
            })
        });
        let tab = if state.read(cx).start_on_channels
            && state.read(cx).mode.capabilities().teams_and_channels
        {
            SidebarTab::Channels
        } else {
            SidebarTab::Chats
        };
        let collapsed_teams = load_collapsed_teams(&state.read(cx).store);
        let chat_filter = load_chat_filter(&state.read(cx).store);
        let done_chats = load_done_chats(&state.read(cx).store);
        let hidden_channels = load_hidden_channels(&state.read(cx).store);
        let activity = activity_panel.read(cx).activity();
        let activity_observation = cx.observe(&activity, |view, _, cx| {
            if view
                .chat_filter
                .has(crate::chat_filter::ChatFilterPill::Mentions)
            {
                cx.notify();
            }
        });
        let show_conversations = load_bool_meta(
            &state.read(cx).store,
            SIDEBAR_SHOW_CONVERSATIONS_META_KEY,
            true,
        );
        let (unread_first, show_favorites, sort_favorites_by_recent, date_group_window) = {
            let store = &state.read(cx).store;
            (
                load_bool_meta(store, SIDEBAR_UNREAD_FIRST_META_KEY, true),
                load_bool_meta(store, SIDEBAR_SHOW_FAVORITES_META_KEY, false),
                load_bool_meta(store, SIDEBAR_SORT_FAVORITES_RECENT_META_KEY, true),
                load_date_group_window(store),
            )
        };
        let unified_section_order = unified::load_section_order(&state.read(cx).store);
        SidebarView {
            state,
            tab,
            activity_panel,
            agents_panel,
            collapsed_teams,
            revealed_channel_teams: HashSet::new(),
            hidden_teams_open: false,
            chats_scroll: ScrollHandle::new(),
            chat_filter,
            done_chats,
            hidden_channels,
            collapsed_unified: HashSet::from(["meetings", "archive", "hidden-channels"]),
            unified_section_order,
            selecting_month: None,
            selected_days: HashSet::new(),
            long_press_task: None,
            unread_first,
            show_favorites,
            show_conversations,
            sort_favorites_by_recent,
            date_group_window,
            date_group_overrides: HashMap::new(),
            filter_box_open: false,
            filter_input: None,
            filter_subscription: None,
            last_views: LastViews::default(),
            _activity_observation: activity_observation,
            _subscription: subscription,
            _agent_observation: agent_observation,
            _runs_observation: runs_observation,
        }
    }

    pub fn tab(&self) -> SidebarTab {
        self.tab
    }

    pub fn show_activity(&mut self, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Activity, cx);
    }

    pub fn show_chats(&mut self, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Chats, cx);
    }

    pub fn show_channels(&mut self, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Channels, cx);
    }

    pub fn show_calls(&mut self, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Calls, cx);
    }

    pub fn show_calendar(&mut self, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Calendar, cx);
    }

    pub fn open_quick_view(&mut self, view: QuickView, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Chats, cx);
        self.state
            .update(cx, |state, cx| state.open_quick_view(view, cx));
    }

    pub fn show_agents(&mut self, cx: &mut Context<Self>) {
        self.open_tab(SidebarTab::Agents, cx);
    }

    pub fn tab_available(&self, tab: SidebarTab, cx: &App) -> bool {
        let state = self.state.read(cx);
        match tab {
            SidebarTab::Agents => crate::agents::agents_enabled(cx),
            SidebarTab::Calendar => state.calendar_available(),
            SidebarTab::Channels => state.mode.capabilities().teams_and_channels,
            SidebarTab::Calls => state.mode.capabilities().calls(),
            SidebarTab::Activity | SidebarTab::Chats => true,
        }
    }

    /// Shows the tab of the last run. [`Self::enter_tab`] follows once the user sees the window.
    /// `hidden_selection` is the conversation to open when the user goes back to its tab.
    pub fn restore_tab(
        &mut self,
        tab: SidebarTab,
        hidden_selection: Option<&Selection>,
        cx: &mut Context<Self>,
    ) {
        self.tab = tab;
        if let Some(selection) = hidden_selection {
            self.last_views.remember(selection);
        }
        cx.notify();
    }

    pub fn open_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        if !self.tab_available(tab, cx) {
            return;
        }
        let changed = self.tab != tab;
        self.tab = tab;
        if changed {
            if tab != SidebarTab::Calendar {
                self.state.update(cx, |state, cx| state.close_calendar(cx));
            }
            self.restore_last_view(tab, cx);
            cx.emit(SidebarEvent::TabChanged);
        }
        self.enter_tab(cx);
    }

    /// What opening the current tab does besides showing it.
    pub fn enter_tab(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            SidebarTab::Calls => self.state.update(cx, |state, cx| {
                state.refresh_call_history(cx);
                state.refresh_calendar(cx);
            }),
            SidebarTab::Calendar => self.state.update(cx, |state, cx| state.open_calendar(cx)),
            SidebarTab::Activity => {
                let activity = self.activity_panel.read(cx).activity();
                activity.update(cx, |activity, cx| activity.mark_seen(cx));
            }
            _ => {}
        }
        cx.notify();
    }

    fn restore_last_view(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        let first_channel_id = self.first_channel_id(cx);
        let state = self.state.read(cx);
        if let Some(current) = &state.selection {
            self.last_views.remember(current);
        }
        let first_chat_id = state.sidebar.chats.first().map(|chat| chat.id.as_str());
        if let Some(selection) = self.last_views.restore(
            tab,
            state.selection.as_ref(),
            first_chat_id,
            first_channel_id.as_deref(),
        ) {
            self.state
                .update(cx, |state, cx| state.select(selection, cx));
        }
    }

    pub fn select_adjacent(&mut self, step: Step, cx: &mut Context<Self>) {
        let selection = match self.tab {
            SidebarTab::Chats => self.state.read(cx).adjacent_chat_selection(step),
            SidebarTab::Channels => self.adjacent_channel_id(step, cx).map(Selection::Channel),
            SidebarTab::Activity
            | SidebarTab::Calendar
            | SidebarTab::Calls
            | SidebarTab::Agents => None,
        };
        if let Some(selection) = selection {
            self.state
                .update(cx, |state, cx| state.select(selection, cx));
        }
    }

    fn adjacent_channel_id(&self, step: Step, cx: &mut Context<Self>) -> Option<String> {
        let state = self.state.read(cx);
        let selected_channel = match &state.selection {
            Some(Selection::Channel(channel_id)) => Some(channel_id.as_str()),
            _ => None,
        };
        let input = self.channel_order_input(state, selected_channel);
        step_id(&visible_channel_ids(&input), selected_channel, step)
    }

    fn first_channel_id(&self, cx: &App) -> Option<String> {
        let input = self.channel_order_input(self.state.read(cx), None);
        visible_channel_ids(&input)
            .first()
            .map(|id| (*id).to_owned())
    }

    fn channel_order_input<'a>(
        &'a self,
        state: &'a AppState,
        selected_channel: Option<&'a str>,
    ) -> ChannelOrderInput<'a> {
        ChannelOrderInput {
            teams: &state.sidebar.teams,
            pinned_ids: &state.directory.pinned_channels,
            collapsed_teams: &self.collapsed_teams,
            revealed_channel_teams: &self.revealed_channel_teams,
            hidden_teams_open: self.hidden_teams_open,
            selected_channel,
        }
    }

    fn expand_team_of_selection(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(Selection::Channel(channel_id)) = state.selection.clone() else {
            return;
        };
        let team_id = state
            .sidebar
            .teams
            .iter()
            .find(|entry| {
                entry
                    .channels
                    .iter()
                    .any(|channel| channel.id == channel_id)
            })
            .map(|entry| entry.team.id.clone());
        if let Some(team_id) = team_id
            && self.collapsed_teams.remove(&team_id)
        {
            save_collapsed_teams(&self.state.read(cx).store, &self.collapsed_teams);
        }
    }

    fn new_chat_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.state.read(cx).new_chat;
        div()
            .id("new-chat")
            .size(px(NEW_CHAT_BUTTON_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(theme::surface_raised())
            .cursor_pointer()
            .when(active, |button| button.bg(theme::popup_hover()))
            .hover(|button| button.bg(theme::popup_hover()))
            .tooltip(|window, cx| Tooltip::new(tr("sidebar.new_chat_shortcut")).build(window, cx))
            .child(icon(IconName::Pencil, 16., theme::text_soft()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.update(cx, |state, cx| state.start_new_chat(cx));
            }))
    }

    fn new_chat_draft_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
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

    fn chat_list_menu_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                let unread_first = self.unread_first;
                let show_favorites = self.show_favorites;
                let show_conversations = self.show_conversations;
                let sort_favorites_by_recent = self.sort_favorites_by_recent;
                let date_group_window = self.date_group_window;
                move |menu, _, cx| {
                    let read_state = state.clone();
                    let collapse_view = view.clone();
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
                    .item(
                        PopupMenuItem::new(tr("sidebar.collapse_all"))
                            .icon(menu_icon(IconName::ChevronsDownUp))
                            .on_click(move |_, _, cx| {
                                let _ = collapse_view.update(cx, |this, cx| this.collapse_list(cx));
                            }),
                    )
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
                                    this.unread_first = !this.unread_first;
                                    save_bool_meta(
                                        &this.state.read(cx).store,
                                        SIDEBAR_UNREAD_FIRST_META_KEY,
                                        this.unread_first,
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
                                    this.show_favorites = !this.show_favorites;
                                    save_bool_meta(
                                        &this.state.read(cx).store,
                                        SIDEBAR_SHOW_FAVORITES_META_KEY,
                                        this.show_favorites,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Show Teams, Direct, and Meetings")
                            .checked(show_conversations)
                            .on_click(move |_, _, cx| {
                                let _ = show_conversations_view.update(cx, |this, cx| {
                                    this.show_conversations = !this.show_conversations;
                                    save_bool_meta(
                                        &this.state.read(cx).store,
                                        SIDEBAR_SHOW_CONVERSATIONS_META_KEY,
                                        this.show_conversations,
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Sort favorites by recent")
                            .checked(sort_favorites_by_recent)
                            .on_click(move |_, _, cx| {
                                let _ = fav_view.update(cx, |this, cx| {
                                    this.sort_favorites_by_recent = !this.sort_favorites_by_recent;
                                    save_bool_meta(
                                        &this.state.read(cx).store,
                                        SIDEBAR_SORT_FAVORITES_RECENT_META_KEY,
                                        this.sort_favorites_by_recent,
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
                                    this.date_group_window = DateGroupWindow::ThisMonth;
                                    this.date_group_overrides.clear();
                                    save_date_group_window(
                                        &this.state.read(cx).store,
                                        this.date_group_window,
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
                                    this.date_group_window = DateGroupWindow::Last30Days;
                                    this.date_group_overrides.clear();
                                    save_date_group_window(
                                        &this.state.read(cx).store,
                                        this.date_group_window,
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
                                    this.date_group_window = DateGroupWindow::Off;
                                    this.date_group_overrides.clear();
                                    save_date_group_window(
                                        &this.state.read(cx).store,
                                        this.date_group_window,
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


    /// "New section" sits here, next to New chat, as in Teams' New items menu.
    fn new_items_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let read_only = self.state.read(cx).mode.read_only;
        Button::new("chat-list-new-items")
            .icon(IconName::ChevronDown)
            .ghost()
            .w(px(NEW_ITEMS_BUTTON_WIDTH))
            .h(px(NEW_CHAT_BUTTON_SIZE))
            .rounded(px(8.))
            .accessibility_label(tr("sidebar.new_items"))
            .tooltip(tr("sidebar.new_items"))
            .dropdown_menu(move |menu, _, _| {
                menu.item(new_chat_item(&state))
                    .item(new_section_item(&state, read_only))
            })
    }

    pub fn shows_list(&self) -> bool {
        matches!(self.tab, SidebarTab::Chats | SidebarTab::Channels)
    }

    pub fn mark_list_read(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab;
        self.state.update(cx, |state, cx| {
            if state.mode.read_only {
                return;
            }
            if tab == SidebarTab::Chats {
                state.mark_all_chats_read(cx);
            }
            if lists_channels(tab, state) {
                state.mark_all_channels_read(cx);
            } else {
                state.mark_folder_channels_read(cx);
            }
        });
    }

    /// Collapses every section and team of the open list.
    pub fn collapse_list(&mut self, cx: &mut Context<Self>) {
        if self.tab == SidebarTab::Chats {
            self.collapsed_unified.extend(unified::SECTION_KEYS);
            cx.notify();
        }
        if lists_channels(self.tab, self.state.read(cx)) {
            self.collapse_all_teams(cx);
        }
    }

    pub fn collapsed_section_count(&self) -> usize {
        self.collapsed_unified.len()
    }

    fn collapse_all_teams(&mut self, cx: &mut Context<Self>) {
        let teams = &self.state.read(cx).sidebar.teams;
        self.collapsed_teams
            .extend(teams.iter().map(|entry| entry.team.id.clone()));
        save_collapsed_teams(&self.state.read(cx).store, &self.collapsed_teams);
        cx.notify();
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
                this.date_group_overrides.insert(toggle_key.clone(), !expanded);
                cx.notify();
            }))
    }

    fn toggle_done_chat(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        if !self.done_chats.remove(chat_id) {
            self.done_chats.insert(chat_id.to_owned());
        }
        save_done_chats(&self.state.read(cx).store, &self.done_chats);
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
                self.done_chats.insert(chat_id.clone());
            } else {
                self.done_chats.remove(chat_id);
            }
        }
        save_done_chats(&self.state.read(cx).store, &self.done_chats);
        cx.notify();
    }

    pub(super) fn toggle_hidden_channel(&mut self, channel_id: &str, cx: &mut Context<Self>) {
        if !self.hidden_channels.remove(channel_id) {
            self.hidden_channels.insert(channel_id.to_owned());
        }
        save_hidden_channels(&self.state.read(cx).store, &self.hidden_channels);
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
                self.hidden_channels.insert(channel_id.clone());
            } else {
                self.hidden_channels.remove(channel_id);
            }
        }
        save_hidden_channels(&self.state.read(cx).store, &self.hidden_channels);
        cx.notify();
    }

}

pub(crate) fn channel_menu(
    popup: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    state: Entity<AppState>,
    channel_id: &str,
    notifications: ChannelNotifications,
) -> PopupMenu {
    let menu_state = state.read(cx).channel_menu_state(channel_id);
    let mut popup = popup;
    for entry in channel_menu_entries(menu_state) {
        let item = match entry {
            MenuEntry::Separator => {
                popup = popup.separator();
                continue;
            }
            MenuEntry::Item(ChannelMenuItem::Notifications) => {
                popup = notifications_submenu(popup, window, cx, &state, channel_id, notifications);
                continue;
            }
            MenuEntry::Item(ChannelMenuItem::MoveTo) => {
                popup = move_to_submenu(popup, window, cx, &state, channel_id);
                continue;
            }
            MenuEntry::Item(item) => item,
        };
        let (action_state, action_id) = (state.clone(), channel_id.to_owned());
        popup = popup.item(
            PopupMenuItem::new(item.label())
                .icon(menu_icon(channel_menu_icon(item)))
                .disabled(menu_state.disables(item))
                .on_click(move |_, window, cx| {
                    match item {
                        ChannelMenuItem::EditChannel => {
                            open_edit_channel_dialog(action_state.clone(), &action_id, window, cx);
                            return;
                        }
                        ChannelMenuItem::DeleteChannel => {
                            confirm_delete_channel(action_state.clone(), &action_id, window, cx);
                            return;
                        }
                        _ => {}
                    }
                    action_state.update(cx, |state, cx| match item {
                        ChannelMenuItem::Pin => state.set_channel_pinned(&action_id, true, cx),
                        ChannelMenuItem::Unpin => state.set_channel_pinned(&action_id, false, cx),
                        ChannelMenuItem::RemoveFromSection => state.move_chat(&action_id, None, cx),
                        ChannelMenuItem::Show => state.set_channel_shown(&action_id, true, cx),
                        ChannelMenuItem::Hide => state.set_channel_shown(&action_id, false, cx),
                        ChannelMenuItem::ManageChannel => {
                            state.manage_channel_in_browser(&action_id, cx)
                        }
                        ChannelMenuItem::CopyLink => state.copy_channel_link(&action_id, cx),
                        ChannelMenuItem::Notifications
                        | ChannelMenuItem::MoveTo
                        | ChannelMenuItem::EditChannel
                        | ChannelMenuItem::DeleteChannel => {}
                    });
                }),
        );
    }
    popup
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
        ChannelMenuItem::CopyLink => IconName::Link,
        ChannelMenuItem::DeleteChannel => IconName::Trash,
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

fn load_collapsed_teams(store: &Store) -> HashSet<String> {
    store
        .meta(COLLAPSED_TEAMS_META_KEY)
        .ok()
        .flatten()
        .map(|value| parse_collapsed_teams(&value))
        .unwrap_or_default()
}

fn save_collapsed_teams(store: &Store, collapsed_teams: &HashSet<String>) {
    let _ = store.set_meta(
        COLLAPSED_TEAMS_META_KEY,
        &serialize_collapsed_teams(collapsed_teams),
    );
}

fn serialize_collapsed_teams(collapsed_teams: &HashSet<String>) -> String {
    let mut team_ids: Vec<&String> = collapsed_teams.iter().collect();
    team_ids.sort_unstable();
    serde_json::to_string(&team_ids).unwrap_or_default()
}

fn parse_collapsed_teams(value: &str) -> HashSet<String> {
    serde_json::from_str(value).unwrap_or_default()
}

const SIDEBAR_UNREAD_FIRST_META_KEY: &str = "sidebar_unread_first";
const SIDEBAR_SHOW_FAVORITES_META_KEY: &str = "sidebar_show_favorites";
const SIDEBAR_SHOW_CONVERSATIONS_META_KEY: &str = "sidebar_show_conversations";
const SIDEBAR_SORT_FAVORITES_RECENT_META_KEY: &str = "sidebar_sort_favorites_recent";
const SIDEBAR_DATE_GROUP_WINDOW_META_KEY: &str = "sidebar_date_group_window";

fn load_date_group_window(store: &Store) -> DateGroupWindow {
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

fn save_date_group_window(store: &Store, window: DateGroupWindow) {
    let value = match window {
        DateGroupWindow::ThisMonth => "this_month",
        DateGroupWindow::Last30Days => "last_30_days",
        DateGroupWindow::Off => "off",
    };
    let _ = store.set_meta(SIDEBAR_DATE_GROUP_WINDOW_META_KEY, value);
}

fn load_bool_meta(store: &Store, key: &str, default: bool) -> bool {
    match store.meta(key).ok().flatten().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default,
    }
}

fn save_bool_meta(store: &Store, key: &str, value: bool) {
    let _ = store.set_meta(key, if value { "1" } else { "0" });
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

const EXPERIMENTAL_DONE_CHATS_META_KEY: &str = "experimental_done_chats";

fn load_done_chats(store: &Store) -> HashSet<String> {
    let Some(raw) = store
        .meta(EXPERIMENTAL_DONE_CHATS_META_KEY)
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

fn save_done_chats(store: &Store, done: &HashSet<String>) {
    let list: Vec<&String> = done.iter().collect();
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = store.set_meta(EXPERIMENTAL_DONE_CHATS_META_KEY, &json);
    }
}

const EXPERIMENTAL_HIDDEN_CHANNELS_META_KEY: &str = "experimental_hidden_channels";

fn load_hidden_channels(store: &Store) -> HashSet<String> {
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

fn save_hidden_channels(store: &Store, hidden: &HashSet<String>) {
    let list: Vec<&String> = hidden.iter().collect();
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = store.set_meta(EXPERIMENTAL_HIDDEN_CHANNELS_META_KEY, &json);
    }
}

fn load_chat_filter(store: &Store) -> ChatFilter {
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

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tab == SidebarTab::Chats {
            self.ensure_filter_input(window, cx);
        }
        let body = match self.tab {
            SidebarTab::Activity => self.activity_panel.clone().into_any_element(),
            SidebarTab::Chats | SidebarTab::Channels => self.unified_body(cx),
            SidebarTab::Agents => match &self.agents_panel {
                Some(panel) => panel.clone().into_any_element(),
                None => div().into_any_element(),
            },
            SidebarTab::Calls | SidebarTab::Calendar => div().into_any_element(),
        };
        let header = match self.tab {
            SidebarTab::Chats | SidebarTab::Channels => Some(
                v_flex()
                    .flex_none()
                    .child(
                        page_header("Inbox")
                            .child(self.chat_list_menu_button(cx))
                            .child(self.filter_toggle_button(cx))
                            .child(
                                h_flex()
                                    .flex_none()
                                    .child(self.new_chat_button(cx))
                                    .child(self.new_items_button(cx)),
                            ),
                    )
                    .child(self.filter_bar(cx))
                    .children(self.new_chat_draft_row(cx)),
            ),
            SidebarTab::Agents => Some(page_header(&self.tab.title())),
            SidebarTab::Activity | SidebarTab::Calls | SidebarTab::Calendar => None,
        };
        v_flex()
            .debug_selector(|| "shell/islands/sidebar".into())
            .w_full()
            .h_full()
            .flex_none()
            .bg(theme::surface())
            .rounded(px(10.))
            .overflow_hidden()
            .children(header)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{parse_collapsed_teams, serialize_collapsed_teams};

    #[test]
    fn collapsed_teams_round_trip_as_json() {
        let collapsed = HashSet::from(["b".to_owned(), "a".to_owned()]);
        let json = serialize_collapsed_teams(&collapsed);
        assert_eq!(json, r#"["a","b"]"#);
        assert_eq!(parse_collapsed_teams(&json), collapsed);
        assert!(parse_collapsed_teams("garbage").is_empty());
    }
}
