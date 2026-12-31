<div align="center">

<img src="crates/app/assets/icon/teams-fast-256.png" alt="Rusty Teams logo" width="112">

# Rusty Teams NJ

**An opinionated, native Microsoft Teams client in Rust — built to fix Teams' UX, not just wrap it.**

[![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-c4642d)](https://www.gpui.rs/)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-3b3b3b)](#platforms)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[Why NJ](#why-rusty-teams-nj) · [Features](#features) · [Changelog](CHANGELOG.md) · [Known bugs](#known-bugs) · [Install](#install) · [How it works](#how-it-works)

<a href="https://youtu.be/TbThfI_MqEI"><img src="site/assets/img/promo-youtube.jpg" alt="Rusty Teams product tour on YouTube" width="800"></a>

</div>

> [!NOTE]
> Unofficial, not affiliated with Microsoft. It uses the same web APIs as the Teams web app, which can change at any time.

## Why Rusty Teams NJ

| | Microsoft Teams | Upstream [Rusty Teams](https://github.com/danieldaeschle/rusty-teams) | **Rusty Teams NJ** |
|---|---|---|---|
| **Runtime** | Heavy web wrapper | Fast native Rust / GPUI | Fast native Rust / GPUI |
| **Navigation** | Split Chat vs Teams/Channels | Mirrors Teams' split navigation | **Unified Inbox** — one sidebar with toggleable scope pills, drag-and-drop section order, Recent/Favorites, and Archive/Hidden |
| **Channels** | Heavy framed post cards | Mirrors Teams' Posts layout | **Slack-style Threads** by default — flat feed + resizable right-hand Thread side pane (Posts mode still optional) |
| **Triage & polish** | Rigid UI, buried controls | Faithful to Teams conventions | Custom `theme.toml`, regional Date & Time formats, shorter `@mentions`, right-click 1:1 Call, on-demand guest-org sign-in |

Microsoft Teams' biggest problem isn't just resource usage — it's the UX. Upstream [danieldaeschle/rusty-teams](https://github.com/danieldaeschle/rusty-teams) solves the native-client problem while staying close to Teams' familiar layout. **Rusty Teams NJ** diverges intentionally on UX: it keeps the native Rust/GPUI engine and rethinks how you navigate, read, and triage Teams every day.

We merge upstream [danieldaeschle/rusty-teams](https://github.com/danieldaeschle/rusty-teams) nearly daily, so protocol fixes and improvements arrive quickly. But NJ has diverged significantly from upstream because of the Inbox concept: upstream keeps Teams' split Chat and Teams navigation, while NJ runs one Unified Inbox. NJ ships its own releases from [Releases](https://github.com/notjames/rusty-teams-nj/releases) (tags with `-` are pre-releases). For the full history of NJ-specific changes, see [CHANGELOG.md](CHANGELOG.md).

## The Unified Inbox

Teams splits your conversations across Chat and Teams and makes you hunt for them. Rusty Teams NJ puts them in one sidebar: direct messages, group chats, meetings, team channels, and a **Recent** section that keeps the conversations you're using at the top.

<p align="center"><img src="docs/screenshots/inbox-all-sections.png" alt="Unified Inbox sidebar with Recent, Teams Channels, Direct Messages, Group Messages and Meetings in one list" width="520"><br><i>Everything in one sidebar, in demo mode.</i></p>

Scope pills (DMs, Groups, Meetings, Teams, Unread) narrow the list without leaving the Inbox:

<table>
<tr>
<td align="center"><b>Unread only</b><br><img src="docs/screenshots/inbox-unread.png" alt="Unified Inbox with the Unread scope pill on" width="260"></td>
<td align="center"><b>Recent only</b><br><img src="docs/screenshots/inbox-recent.png" alt="Unified Inbox showing only the Recent section" width="260"></td>
</tr>
</table>

Which sections show, how long Recent keeps a conversation, and the Threads or Posts channel layout are under **Settings > Chats and channels**:

<p align="center"><img src="docs/screenshots/settings-chats-layout.png" alt="Settings, Chats and channels: Recent section toggles and Threads or Posts channel layout" width="560"></p>

## Known bugs

Open issues, as of 2026-12-30. Status is what's reported, not what's verified in every case.

- **Meeting screenshare freezes.** An incoming share in a meeting sometimes doesn't appear, or freezes mid-share, until you leave and rejoin.
- **Stale state after leaving a meeting.** Leaving a meeting, or a participant list update that arrives as you leave, can leave call or share state behind.
- **1:1 ring-in stuck on "Ringing".** The tile stays on "Ringing" after the person joins, then disappears while they're still in the meeting. Needs a call log from a repro.
- **Captions bot may keep transcribing after a failed start.** The call header now shows a clickable **Turn off live captions** pill while captions are on or starting, but the caption bot may still keep transcribing after a failed start.
- **Search jumps to newest.** Selecting a search hit scrolls to it, then the view snaps to the newest message in the thread.

## Install

Download the build for your platform from this fork's [Releases](https://github.com/notjames/rusty-teams-nj/releases) and sign in with your work account. Upstream releases stay on [danieldaeschle/rusty-teams](https://github.com/danieldaeschle/rusty-teams/releases).

- Works in company tenants: just sign in with your work account. Nothing to register, it uses the Teams web app your account may already use.
- Starts from a local cache, then syncs live over the Teams realtime socket.
- Never sees your password. The Microsoft session stays in the sign-in browser profile; Google Calendar refresh tokens go to the OS keyring.

## Features

**Chats and channels**

- Unified Inbox with toggleable scope pills (DMs, Groups, Meetings, Teams, Unread), custom Teams sections, channels menu with join, drag-and-drop section reordering, configurable Recent/Favorites, and Archive/Hidden sections
- Slack-style Threads channel layout with resizable Thread side pane (default, `Ctrl+\` to close), or classic Teams-style Posts cards
- Pin order, chat folders, hidden teams, Muted and Meeting chats sections, unread divider in channels
- Channel tabs, Shared tab, per-channel notifications
- Read receipts, typing indicator, presence, own status and status message
- Activity feed for messages, @mentions and reactions
- Offline full-text search, `Ctrl+K` switcher

**Messages and composer**

- Send, edit, delete, react, quote-reply, forward, save, pin, @mentions
- Images, files, link previews, GIFs, stickers, Adaptive Cards
- Rich text with Markdown shortcuts, emoji picker, `:thumbsup:`-style shortcodes
- Scheduled send (`Ctrl+Shift+Enter`), drafts survive a restart
- Teams keyboard shortcuts, `Ctrl+.` lists them all

**Calls and meetings**

- 1:1 and group calls (including right-click Call on 1:1 chats), incoming call toast, missed calls in Activity
- Join meetings from their chat or the **Live** pill: lobby, roster, speaking indicator, participant invites
- Video, screen sharing (with share border on Linux and macOS), background blur, live captions (with clickable call-header pill)
- Organizer and presenter controls: admit, mute / Mute all, pin, spotlight, remove
- Mini window while you read other chats

**Calendar**

- Outlook calendar, optionally merged with Google Calendar accounts

**Agents (MCP)**

- Local MCP server, off by default (Settings > MCP and CLI)
- Choose which chats and channels agents can read, with their pictures and attached files. With write access, they can also send messages, edit or delete your messages, and add or remove your reactions.
- You review each change by default. You can [skip review temporarily in one chat](docs/agent-actions.md#message-permissions).
- One-click setup for Claude Code, Codex CLI, Copilot CLI, VS Code and Cursor
- Hand a message to a coding-agent CLI from the message toolbar
- Read your chats in scripts with the [`teams` command](docs/command-line.md), under the same access rules
- Keep theme, colours and zoom in a [settings file](docs/settings-file.md) with your dotfiles

**App**

- Automatic updates on Windows; opt-in on Linux (including self-updating AppImage in a writable folder)
- Guest orgs and multiple accounts in one window: switch between your home and guest tenants, with unread counts and on-demand sign-in
- Custom theme file (`~/.config/rustyteamsnj/theme.toml`), regional Date & Time format customization
- Side-by-side coexistence with upstream Rusty Teams (separate data, config, browser profiles, desktop entries, and keyring IDs)
- Single instance, tray icon

After each call, a pseudonymized call report is saved to the app data folder `call-reports` (newest 30). Settings > Devices turns it off.

## Platforms

| | Windows | Linux | macOS |
|---|---|---|---|
| Supported | x64 and ARM64 | x86_64 and ARM64 on Wayland | macOS 14+ on Apple Silicon only (no Intel builds) |
| Download | `.exe` | `.tar.gz`, AppImage, deb, rpm, Arch package, Flatpak | `.app` |
| Sign-in | Embedded WebView2 | Your browser, headless | Your browser, headless |
| Tray | Yes | StatusNotifierItem | Menu bar |
| Updates | Download in the background, restart when idle | Asks, when installed under `~/.local` or run from a writable AppImage; other packages (including Flatpak) open the release page | Opens the release page |

<details>
<summary><b>Sign-in on Linux and macOS</b></summary>

- Uses your default browser if it is Chromium- or Firefox-based, else the first one installed: Chrome, Chromium, Edge, Brave, Brave Origin, Helium, Vivaldi, Firefox, Zen, LibreWolf, Floorp.
- Settings > General > Teams session browser picks another one.
- On macOS, "In the app (WebKit)" there signs in without a browser. This is new: if it does not work for your account, pick a browser. Without a usable browser the app takes it by itself.
- The browser runs headless with its own profile and only shows a window when Teams asks you to sign in.
- `--endpoint` connects to a Chrome you started yourself.
- On macOS, if clicking Chrome in the Dock opens no window after Rusty Teams starts, quit both apps and run `open --env TEAMS_CHROME_FIRST=1 -a "Rusty Teams NJ"`. For that run, Rusty Teams starts Google Chrome hidden before its own headless Chrome if Chrome is closed. This can restore personal tabs. The two profiles stay separate.
- On macOS, Rusty Teams starts Firefox, Zen, LibreWolf or Floorp in the background first when that app is closed, so the Dock icon still opens your own browser. This can restore personal tabs. The two profiles stay separate.
- `--chrome-approval` attaches to a Chrome you already have running. Turn on remote debugging in Chrome first: `chrome://inspect/#remote-debugging`. Keep a Teams tab open, start the app with `--chrome-approval`, then click Allow in Chrome's dialog. The app connects over 127.0.0.1 and does not close your browser. `--chrome-user-data <dir>` picks another profile. Experimental.

</details>

<details>
<summary><b>Linux details</b></summary>

- **X11:** best-effort fallback only, not a supported Linux session. Before working on an X11-only fix, check the [X11 contribution policy](CONTRIBUTING.md#linux-x11).
- **Install:** on first start the app offers to install itself to `~/.local/share/rusty-teams-nj/teams` and add a menu entry. Settings > General can install, replace or remove it. A deb, rpm, Flatpak, Nix or AppImage install brings its own menu entry, so the app neither offers nor shows the install there; a copy installed before can still be removed.
- **Tray:** any StatusNotifierItem host, also from the Flatpak: KDE Plasma natively, GNOME with the AppIndicator extension, a Quickshell bar on Hyprland.
- **Window id:** `rusty-teams-nj`, for window manager rules.
- **Screen sharing on Wayland:** uses the desktop ScreenCast portal (KDE, GNOME, Hyprland).
- **Runtime:** calls need glib.

</details>

<details>
<summary><b>Google Calendar</b></summary>

1. Settings > Calendar accounts > Connect Google.
2. Finish sign-in in the browser. If Google says the app is not verified, choose Advanced, then continue.
3. Pick the home calendar and optional extra calendars to write new meetings to.

Release builds include an OAuth client. To use your own, paste its client ID and secret on the same page. Local builds without a built-in client read `TEAMS_GOOGLE_CLIENT_ID` and `TEAMS_GOOGLE_CLIENT_SECRET`.

</details>

## How it works

Rusty Teams signs you in through a hidden Teams web page and borrows that page's tokens for its API calls.

```
+--------------------------- Rusty Teams (Rust) ---------------------------+
|  app        window: sidebar, conversation, composer, calls               |
|  app-state  session that window reads and writes                         |
|  core       sync engine and the draft model                              |
|  store      SQLite cache and search                                      |
|  calling    signaling and libwebrtc                                      |
|  graph      Microsoft Graph                                              |
|  chatsvc    realtime, pins, folders, receipts                            |
|  session    requests inside the Teams page                               |
|  mcp        local MCP server                                             |
+------------------------------------|-------------------------------------+
                                     | DevTools protocol (CDP)
+------------------------------------v-------------------------------------+
|  Hidden browser page on teams.cloud.microsoft, own profile               |
|  webview: WebView2 (Windows)   or   browser: Chrome with a debug port    |
+------------------------------------|-------------------------------------+
                                     | HTTPS with the page's own MSAL tokens
               Graph  |  chat service (ic3)  |  presence  |  Trouter socket
```

<details>
<summary><b>Sign-in and tokens</b></summary>

1. A hidden browser page loads Teams web with its own profile. On Windows this is WebView2, so single sign-on with the Windows account usually just works. On Linux, an identity broker on the session bus (Intune broker or Himmelblau) provides SSO, so device-based conditional access passes.
2. If Teams asks for a login, the login window shows itself. Afterwards the page stays parked in the background.
3. A small script (`crates/session/assets/fetch.js`) picks the matching token from the page's MSAL cache and refreshes it when needed.
4. Rust sends the requests itself and keeps access tokens in memory only, never logged. The Microsoft session persists in the sign-in browser profile: its MSAL cache is on disk and its cache-key cookie is kept for 90 days (`crates/session/src/msal_key.rs`). `TEAMS_PAGE_FETCH=1` sends everything through the page instead.
5. The Trouter socket is opened from Rust too, so the page can stay parked during a call.

Google Calendar refresh tokens use the OS keyring, keyed by account id; access tokens stay in memory. Existing plaintext Google tokens are removed from calendar metadata only after their keyring write succeeds. If the keyring is unavailable, the existing tokens remain in the private database and migration retries after restart. Inactive organizations keep their legacy plaintext tokens until that organization's calendar accounts are loaded. Connecting a Google account requires an available keyring.

</details>

<details>
<summary><b>Data flow</b></summary>

| Step | What happens |
|---|---|
| Start | The UI renders from the SQLite cache right away |
| Sync | `core` fetches chats and channels from Graph with delta queries, pins and folders from the chat service |
| Live | `chatsvc` keeps the Trouter socket open. An event only says "something changed", the content is then fetched fresh |
| Write | Sends, edits and reactions go out through Graph or the chat service, then the cache updates |
| Search | Local FTS5 index over cached messages |

The SQLite cache migrates forward only. A newer build can raise its schema version (for example schema 44 adds section icons) and an older build then refuses that database with a schema-too-new error. To go back to an older build, keep using the newer build for that data folder, or restore a copy of `cache.sqlite3` (with its `-wal` and `-shm` files, if present) taken before the newer build started; deleting the database also starts signed out and loses local-only cached state.

</details>

<details>
<summary><b>Crates</b></summary>

| Crate | Job |
|---|---|
| `app` | Binary `teams`: main window, sign-in, loaded orgs, quitting |
| `app-agents-state` | Agent runs, MCP server state, proposals, activity center |
| `app-state` | Session the window reads and writes: chats, rows, call actions |
| `app-call-model` | Call window state: tiles, roster, stage, captions |
| `app-conversation` | The open chat or channel: messages, posts, reactions, proposals |
| `app-composer` | Message composer, toolbars, attachments |
| `app-call` | Call and meeting windows, pre-join, calls page |
| `app-calendar` | Calendar views, event dialog, meeting proposals |
| `app-calendar-state` | Calendar grid, preferences, accounts, changes to events |
| `app-sidebar` | Rail, chat and channel list, activity panel, status menu |
| `app-notify` | Notification center, toasts and call cards |
| `app-settings` | Settings dialog |
| `app-agents` | Agents panel, start dialog and settings |
| `app-people` | Profile card, switcher, new chat, chat and channel menus |
| `app-viewers` | Image, video and text viewer, Mermaid diagrams |
| `app-cards` | Adaptive cards and task dialogs |
| `app-widgets` | Shared views that read the app state: avatar, title bar, shortcuts |
| `app-ui-kit` | Theme, emoji, message text, layout, plain widgets |
| `app-desktop` | Tray, badge, toasts, sounds, one running instance |
| `app-demo` | Sample content of the demo |
| `app-base` | Languages, formatting, diagnostics, downloads, updater |
| `agents` | Local coding-agent CLIs: profiles, actions, running a prompt |
| `core` | Sync engine, draft model, people ranking, cards |
| `store` | SQLite cache, migrations, search, image file cache |
| `calling` | Native calls: Teams signaling, SDP translation, libwebrtc audio and video |
| `mcp` | Local MCP server and the route of the `teams` command |
| `command-line` | The `teams` command |
| `graph` | Typed Microsoft Graph client with batching and paging |
| `chatsvc` | Teams chat service: Trouter realtime, pins, folders, receipts |
| `session` | `Transport` trait, CDP session, in-page fetch |
| `webview` | Hidden WebView2 host (Windows only) |
| `browser` | Chrome lifecycle and watchdog for the CDP transport |

</details>

## Build from source

```bash
cargo run --release -p app
```

`cargo run -p app -- --demo` starts with demo data and no account.

<details>
<summary><b>Build dependencies and scripts</b></summary>

Linux needs clang 21+ (from [apt.llvm.org](https://apt.llvm.org) if your distro ships an older one), mold and these libraries:

```bash
sudo apt install clang mold sccache pkg-config libclang-dev libglib2.0-dev libfontconfig-dev \
  libasound2-dev libpulse-dev libva-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-dev \
  libxcb1-dev libxext-dev libxfixes-dev libxdamage-dev libxrandr-dev libxcomposite-dev \
  libwayland-dev libpipewire-0.3-dev
```

| Task | Command |
|---|---|
| Tests | `cargo test` |
| Windows `.exe` from WSL or Linux | `scripts/build-windows.sh crates/app teams` |
| macOS `.app` for Apple Silicon (Xcode CLT only) | `scripts/build-macos.sh crates/app teams` |
| macOS `.app` for Intel Macs (unsupported source build) | `MACOS_TARGET=x86_64-apple-darwin scripts/build-macos.sh crates/app teams` |
| Linux packages in `dist/release` (deb and rpm need [nfpm](https://nfpm.goreleaser.com)) | `packaging/linux/package.sh` |
| Against Chrome on a debug port | `cargo run -p app -- --endpoint http://127.0.0.1:9222` |
| Attach to a running Chrome 144+ session (enable `chrome://inspect/#remote-debugging` first, click Allow once) | `cargo run -p app -- --chrome-approval` |

</details>

Contributing: see [CONTRIBUTING.md](CONTRIBUTING.md). [AGENTS.md](AGENTS.md) maps each area to its files.

## Roadmap

Fork work in progress and planned, in rough priority order:

- **Hold and resume on call jump.** Joining another call during a call puts the first one on hold, with Resume. Meetings park locally (mic, camera, and incoming audio off) since the protocol doesn't hold meetings.
- **"On hold..." tile for participants.** Show when someone in a meeting has moved to another call. Needs a Teams roster capture first.
- **Fix the 1:1 ring-in "Ringing" tile.** Needs a call log from a repro.
- **Keep the found message in view after search.** The parked snap-to-newest fix.
- **Captions: stop the bot after a failed start.** (The clickable call-header pill to turn captions off is already in.)
- **Partial-screen share ("specify rectangle portion of screen").** Source not yet found; it existed in an experimental build.
- **Non-English locales.** Back-burnered until a native reviewer is available.

Upstream's feature-parity roadmap is in [ROADMAP.md](ROADMAP.md), maintained by [danieldaeschle/rusty-teams](https://github.com/danieldaeschle/rusty-teams).

## License

[MIT](LICENSE)

## Star History

<a href="https://www.star-history.com/?repos=notjames%2Frusty-teams-nj&type=date&legend=bottom-right">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=notjames/rusty-teams-nj&type=date&theme=dark&legend=bottom-right" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=notjames/rusty-teams-nj&type=date&legend=bottom-right" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=notjames/rusty-teams-nj&type=date&legend=bottom-right" />
 </picture>
</a>
