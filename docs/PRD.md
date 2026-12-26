# PRD: fast, desktop-integrated Linux file manager

Status: draft, 2026-12-08. Versions are the stable releases as of this date.

## Bottom line

Build it in **Rust with GTK 4 (gtk4-rs), as a resident GApplication service**. The service stays in memory, so opening a window is a D-Bus call into a warm process, not a cold start. GIO gives local and remote file access, file monitoring and trash for free. Go is ruled out for the UI. UI toolkit decided 2026-12-08: GTK 4 without libadwaita.

## Problem

Mainstream Linux file managers start slowly when cold, and they block on slow mounts. Fast ones (yazi, nnn) are terminal apps. Integrated ones belong to one desktop (Nautilus to GNOME, Dolphin to KDE, COSMIC Files to COSMIC). A tiling-compositor user, such as a Hyprland user, has no file manager that is fast, graphical, integrated through freedesktop standards, and configurable from text files.

## Goals and targets

| Goal | Target (measure on a mid-range laptop, SSD) |
|---|---|
| Warm window open (service running) | first frame < 50 ms after the launch command |
| Cold start (service not running) | first frame < 300 ms |
| Large folder | 10 000 entries: first rows < 100 ms; 100 000 entries: scroll at display refresh rate |
| Slow mount | UI never blocks; a stalled network mount shows a spinner, other tabs stay usable |
| Idle cost | service resident memory < 60 MB, 0 % CPU when idle |

## Non-goals (v1)

- Windows or macOS support.
- A plugin API. Custom actions (below) cover most needs. Add Lua (mlua, as yazi does) only when real users hit the limit.
- Own search index. Use plocate or GNOME localsearch if present.
- An on-disk database of folder listings. See "Cache".

## Prior art

| Project | Stack | Take from it |
|---|---|---|
| Dolphin | C++, Qt, KIO | `--daemon` autostart owns `org.freedesktop.FileManager1`, so other apps get an instant answer. |
| Nautilus | C, GTK 4, GIO | Single instance through GApplication; GtkColumnView with widget recycling for big folders. |
| PCManFM-Qt | C++, Qt | Long-standing `--daemon-mode`; proves the resident-process approach. |
| COSMIC Files 1.12 | Rust, iced (libcosmic fork) | Rust is viable for a full graphical file manager; freedesktop thumbnail cache; `notify` crate watches only visible folders. |
| yazi | Rust, Tokio, terminal | Every task async and cancellable; preload neighbours; drop work when the user navigates away. |
| lsr | Zig, io_uring | Batching `statx` through io_uring speeds up big listings. An optimisation for later, not v1. |

## Technology choices

| Area | Choice | Rejected and why |
|---|---|---|
| Language | Rust (stable) | Go: no mature GTK or Qt binding, cgo call cost on every widget call, garbage-collector pauses. C++: no gain over Rust for a new codebase. |
| UI toolkit | GTK 4.24 through gtk4-rs 0.11, **without** libadwaita | libadwaita 1.10 limits theming, which conflicts with "customisable". iced 0.14: pure Rust and themeable, but API still changes each release and Wayland drag-and-drop is less proven (COSMIC uses its own fork). Qt 6.12 + cxx-qt 0.10: mature, but the Rust side is a bridge to QML, and the best Qt file stack (KIO) is C++. Slint 1.19: weaker list and drag-and-drop story for this job. |
| File access | GIO (`gio` crate): enumerate, copy, move, trash, mount, monitor | Own code for remote protocols. GIO plus GVfs already gives SFTP, SMB, MTP, trash:// and recent://. |
| Big lists | GtkColumnView / GtkGridView on a GListModel that fills in batches | GtkTreeView: deprecated and slow. |
| Async | GLib main context for UI work; worker threads for directory reads, thumbnails and file operations | Tokio: a second event loop beside GLib adds bridging code with no gain. |
| D-Bus | GApplication's own D-Bus; `zbus` 5 only for interfaces GIO does not export | Custom socket protocol between client and service. |
| Thumbnails | freedesktop thumbnail spec cache (`~/.cache/thumbnails`), shared with every other app; system `.thumbnailer` files; glycin for sandboxed image decoding | A private thumbnail cache. |
| Config | TOML in `~/.config/<app>/config.toml` (serde), reloaded on change | GSettings: users of tiling compositors expect text config in a dotfiles repo. |
| Theming | user GTK CSS file loaded at user priority | Own theme engine. |

## Architecture

```
launcher / other app ──D-Bus──▶ resident service (one process)
                                 ├─ GtkApplication, held open after the last window closes
                                 ├─ windows (opened on demand; one pre-built hidden window kept ready)
                                 ├─ folder model cache (RAM, least-recently-used, watched by GFileMonitor)
                                 ├─ worker pool: listing, thumbnails, file operations
                                 └─ exported interfaces: org.freedesktop.FileManager1, portal FileChooser (M3)
```

- **Resident service.** Start with `gapplication-service` style flags through a systemd user unit and a D-Bus activation file. The service calls `hold()`, so it does not exit when the last window closes. The launch command is a thin call to `Activate` or `Open`.
- **Pre-built window.** After it shows a window, the service builds the next one in the background and keeps it hidden. The next open only calls `present()`.
- **Cache.** Keep recent folder models in RAM, keyed by path, and keep them current with GFileMonitor (inotify). Re-check a folder's mtime on revisit. The kernel already caches directory entries, so an on-disk listing database adds invalidation bugs for little gain on local disks. Persist only small state: open tabs, window size, per-folder view settings, in one TOML or JSON state file.
- **File operations** (copy, move, delete, extract) run in the service, so they finish when the window closes. They show progress, can be paused, cancelled and undone.

## Desktop integration (freedesktop, works on any desktop)

- `org.freedesktop.FileManager1` (`ShowItems`, `ShowFolders`): "Show in folder" from browsers and other apps.
- MIME and default apps: shared-mime-info, `mimeapps.list`, "Open with".
- Trash spec, bookmarks (`~/.config/gtk-3.0/bookmarks`), recent files, `.desktop` file launch.
- Drag and drop and clipboard (`text/uri-list`, `x-special/gnome-copied-files`) with other apps.
- Removable drives and network places through GIO volume monitor (udisks2, GVfs).
- **M3: xdg-desktop-portal FileChooser backend.** The service implements `org.freedesktop.impl.portal.FileChooser`. Every portal-aware app (Firefox, Flatpaks) then gets this file manager as its file picker, and it opens instantly because the service is warm. On Hyprland, select it in `hyprland-portals.conf`.

## Customisation

- Keybindings, columns, sort order, default view, hidden-file rules: config file.
- Custom actions: a context-menu entry that runs a shell command with placeholders (`%f` file, `%d` folder, `%F` selection), filtered by MIME type. Thunar has this, and it covers most plugin needs.
- Look: user CSS file; system GTK theme by default.

## Milestones

1. **M1, browse fast.** Service, one window, list and grid views, tabs, keyboard navigation, open with default app, FileManager1. Exit check: meets the warm-open and 10 000-entry targets.
2. **M2, manage files.** Copy, move, rename, trash, undo, progress, drag and drop, thumbnails, remote mounts, config and CSS reload, custom actions.
3. **M3, be the system picker.** Portal FileChooser backend, split panes, batch rename.

## Risks

- GTK 4 cold start is slower than a minimal toolkit. The resident service hides this; the cold-start target is the check.
- GVfs mounts can hang inside GIO calls. Never call GIO synchronously on the UI thread; give every remote listing a timeout and a cancel button.
- The portal backend must handle sandboxed apps correctly (document portal paths). Treat it as its own milestone.

## Decisions

- 2026-12-08: UI toolkit is GTK 4 through gtk4-rs, without libadwaita. Rejected: iced, Qt with cxx-qt (see Technology choices).
