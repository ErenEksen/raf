# Raf

Raf is a file manager for Linux, written in Rust with GTK 4 (no libadwaita).
It runs as a resident service: the first start stays in memory, and every later
`raf` call only asks that process for a window over D-Bus. The design and the
milestones are in [docs/PRD.md](docs/PRD.md).

Status: milestone M1, "browse fast". It lists folders in a list or grid view,
has tabs and keyboard navigation, opens files with their default application and
answers `org.freedesktop.FileManager1`. It does not copy, move, rename or delete
anything yet.

## Build

The toolchain comes from the Nix flake.

```sh
nix develop -c cargo build --release
nix develop -c cargo test
nix develop -c cargo clippy --all-targets -- -D warnings
nix build
```

`nix build` produces `result/bin/raf` and installs:

- `share/applications/dev.erencan.Raf.desktop`
- `share/dbus-1/services/dev.erencan.Raf.service`
- `share/dbus-1/services/org.freedesktop.FileManager1.service`
- `lib/systemd/user/raf.service`

## Run

```sh
raf                          # open a window on the home folder
raf ~/Music /tmp             # open one window with a tab per folder
raf --gapplication-service   # start the service without a window
raf --quit                   # stop the service
```

The first `raf` process becomes the service and keeps running after its last
window closes. To have it ready from login, enable the user unit:

```sh
systemctl --user enable --now raf.service
```

With the D-Bus service files installed, the session bus also starts the service
on demand, for example when a browser calls "Show in folder".

GTK picks the renderer. Its GPU renderers cost memory: see "Memory" below.

## Keys

| Key | Action |
|---|---|
| Enter | Open the folder, or the file with its default application |
| Backspace, Alt+Up | Parent folder |
| Alt+Left, Alt+Right | Back, forward |
| Alt+Home | Home folder |
| Type letters | Jump to the first entry that starts with them |
| Ctrl+L | Edit the location (`~`, absolute, relative paths and URIs) |
| F5, Ctrl+R | Reload |
| Ctrl+H | Show or hide hidden files |
| Ctrl+1, Ctrl+2 | List view, grid view |
| Ctrl+T, Ctrl+W | New tab, close tab |
| Ctrl+Tab, Ctrl+Shift+Tab, Alt+1…9 | Switch tabs |
| Ctrl+N, Ctrl+Q | New window, close window |

## Configuration

`~/.config/raf/config.toml` is read when the service starts. Every key is
optional; the values below are the defaults.

```toml
[view]
default = "list"        # "list" or "grid"
show_hidden = false
folders_first = true
list_icon_size = 16
grid_icon_size = 48

[sort]
by = "name"             # "name", "size", "modified" or "type"
order = "ascending"     # "ascending" or "descending"

[cache]
max_folders = 24        # folder listings kept in memory
max_entries = 120000    # total entries kept in memory across those folders

[window]
width = 960
height = 640
```

`~/.config/raf/style.css` is loaded as GTK CSS at user priority. Raf adds these
classes: `raf-toolbar`, `raf-location`, `raf-tabs`, `raf-list`, `raf-grid`,
`raf-grid-item`, `raf-statusbar`, `raf-message`.

## Memory

The service keeps one hidden window ready so that the next open is fast. That
window already holds a GTK renderer. With GTK's default GPU renderer the
service uses roughly 150 to 210 MB of resident memory; with the software
renderer it stays near 55 MB. To choose the software renderer, set
`GSK_RENDERER=cairo` in the environment of the service.

## Measuring

Set `RAF_TIMING_LOG=/some/file` in the environment of the service. It then
appends lines such as `window-first-frame <unix time in ns>` to that file.
