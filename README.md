<div align="center">

<img src="assets/logo.webp" alt="Hina" width="128">

# Hina Desktop

</div>

---

> [!NOTE]
> Active development on `dev`. Keep a backup of local encrypted profiles before upgrading.

---

Hina Desktop is a native Linux client for the Hina task planner built with Rust and GPUI. Its list and window controls follow [Planlet](https://github.com/skyarse/Planlet). Hina stores tasks in an encrypted local database and synchronizes changes with [Hina Server](https://github.com/yrmuq/hina-server). Closing the window exits the app.

<table align="center"><tr><td align="center"><img src="assets/screenshot-dark.webp" alt="Dark Theme"><br>Dark Theme</td><td align="center"><img src="assets/screenshot-light.webp" alt="Light Theme"><br>Light Theme</td></tr></table>

---

## Features

- **Daily planning** — filter tasks by priority or label, pick a date for overdue tasks and undo a move. Browse upcoming work by date.
- **Projects** — browse a project and its subprojects in one list. Collapse sections or add a task directly to a specific subproject. Edit a task in the list or open it in a resizable side panel.
- **Full recurrence & reminders** — scheduled and after-completion rules (custom interval, weekdays, last day of month, end date, max count), missed occurrences on date hover, and Days/Hours/Minutes reminders.
- **Rich task details** — Markdown preview, subtasks, immutable comments, priorities (P1–P4), task & project colors, full Unicode Emoji picker tracked via Renovate, clickable web links, local/SMB/NFS links with configurable path prefix mappings, clipboard/file/HTTPS image attachments.
- **Offline-first & domain-change safe** — local AES-256-GCM encrypted SQLite, Secret Service token storage, cryptographic `serverId` verification before switching server domains, built-in integration token (n8n/MCP) and active session management.
- **Native desktop experience** — Light, Dark, and System themes; `English.ini` and `Russian.ini` catalogs with live switching and Auto locale detection; opt-in login autostart; `--quick-add` shortcut mode; ICS import; exits cleanly when the window closes.

---

<details>
<summary><h2>Controls & Shortcuts</h2></summary>

| Input | Action |
|---|---|
| Click a task | Edit its title, description and properties in place. Use the expand button for the side panel. |
| Right-click a task or project | Open actions for that item. |
| `Ctrl+N` | Add a task. Turn on Keep adding to enter several in a row. |
| `Ctrl+F` | Find a view, project, task or label. Use the arrow keys and Enter to open a result. |
| `Ctrl+Z` in the list | Undo the last supported change, even after the notification disappears. |
| Drag or double-click the header | Move the window or toggle maximization where supported. |
| Escape or switch tasks | Save and close the editor. If validation fails, the editor stays open. |
| Editor menu → Discard changes | Close without saving the current form. Previously saved subtask actions remain in effect. |
| Drag a pane boundary | Resize the sidebar or the task editor. Hina remembers both widths. |
| Drag a task or use the arrows on hover | Change task order in manual sorting mode. |
| Sidebar menu → Settings | Set the home view, task editor position, theme, row density, reminders and notification privacy. |

</details>

---

## Installation & Usage

### Architecture & Format Support

| Format | x86_64 | arm64 |
|---|---|---|
| AppImage | ❌ | ❌ |
| Flatpak | ❌ | ❌ |

| Format | Native Wayland | Native X11 |
|---|---|---|
| AppImage | Unverified | Unverified |
| Flatpak | Unverified | Unverified |

### Release Scheme

Manual releases will publish AppImage and Flatpak assets to GitHub [Latest](https://github.com/yrmuq/hina-desktop/releases/latest) ([all releases](https://github.com/yrmuq/hina-desktop/releases)) once Flatpak signing and release verification are enabled.

See [docs/errors.md](docs/errors.md) for error codes.

---

## License & Attribution

[GNU General Public License v3.0](LICENSE)

See [third-party notices](assets/NOTICE) for the font and icon licenses.

| Component | Upstream | License | Integration Details |
|---|---|---|---|
| Planlet | [skyarse/Planlet](https://github.com/skyarse/Planlet/tree/fecf9500d15b1498e30ea72f3cea72842fac39e2) | GPL-3.0 | Window and list design reference, adapted symbolic icons |
| Cantarell | [GNOME/cantarell-fonts](https://gitlab.gnome.org/GNOME/cantarell-fonts) | OFL-1.1 | Embedded interface font |
| Lucide and Feather | [lucide-icons/lucide](https://github.com/lucide-icons/lucide) | ISC and MIT | Interface icons |
