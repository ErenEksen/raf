#!/usr/bin/env bash
set -eu
windows="${SOAK_WINDOWS:-300}"
warmup="${SOAK_WARMUP:-50}"
limit="${SOAK_LIMIT_BYTES:-2048}"
work="$(mktemp -d)"
export HOME="$work/home" XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/home/.config"
export XDG_CACHE_HOME="$work/home/.cache" XDG_DATA_HOME="$work/home/.local/share"
export GDK_BACKEND=wayland GTK_A11Y=none GDK_DEBUG=no-portals
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK DBUS_SESSION_BUS_ADDRESS
mkdir -p "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME/raf" "$HOME/folders"
chmod 700 "$XDG_RUNTIME_DIR"
for n in 0 1 2 3 4 5 6 7 8 9; do mkdir -p "$HOME/folders/f$n"; touch "$HOME/folders/f$n/file$n.txt"; done
: > "$XDG_CONFIG_HOME/raf/config.toml"
printf 'output HEADLESS-1 resolution 1280x800\ndefault_border none\n' > "$work/sway.conf"

inner() {
  WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c "$work/sway.conf" > "$work/sway.log" 2>&1 &
  sway_pid=$!
  for _ in $(seq 200); do [ -S "$XDG_RUNTIME_DIR/wayland-1" ] && break; sleep 0.05; done
  [ -S "$XDG_RUNTIME_DIR/wayland-1" ] || { echo "soak: sway did not start"; tail -5 "$work/sway.log"; exit 1; }
  export WAYLAND_DISPLAY=wayland-1
  SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock | head -1)
  export SWAYSOCK
  RAF_CENSUS=1 raf daemon > "$work/raf.log" 2>&1 &
  raf_pid=$!
  for _ in $(seq 100); do raf ping > /dev/null 2>&1 && break; sleep 0.1; done
  raf ping > /dev/null || { echo "soak: the service did not start"; cat "$work/raf.log"; exit 1; }
  rss() { awk '/^VmRSS/ { print $2 }' "/proc/$raf_pid/status"; }
  start=0
  for i in $(seq 1 "$windows"); do
    raf "$HOME/folders/f$((i % 10))"
    sleep 0.2
    swaymsg -q kill
    sleep 0.08
    if [ "$i" -eq "$warmup" ]; then sleep 1.5; start=$(rss); fi
  done
  sleep 1.5
  end=$(rss)
  gdbus call --session -d dev.erencan.Raf -o /dev/erencan/Raf -m org.gtk.Actions.Activate census '[]' '{}' > /dev/null
  sleep 0.5
  census=$(grep 'domain=census' "$work/raf.log" | tail -1 | sed -n 's/.*counts="\([^"]*\)".*/\1/p')
  raf quit > /dev/null || kill "$raf_pid"
  kill "$sway_pid" 2> /dev/null || true
  growth=$(( (end - start) * 1024 / (windows - warmup) ))
  echo "soak: $windows windows, rss ${start} kB after $warmup and ${end} kB after $windows, ${growth} bytes per window, census: $census"
  status=0
  if [ "$growth" -gt "$limit" ]; then
    echo "soak: each window leaves more than $limit bytes behind"
    status=1
  fi
  open=$(printf '%s\n' "$census" | tr ' ' '\n' | awk -F= '$1 == "windows" { print $2 }')
  if [ -z "$open" ] || [ "$open" -gt 1 ]; then
    echo "soak: closed windows are still alive ($census)"
    status=1
  fi
  if grep -q 'CRITICAL' "$work/raf.log"; then
    echo "soak: GTK reported criticals"
    grep 'CRITICAL' "$work/raf.log" | head -5
    status=1
  fi
  exit "$status"
}

export -f inner
export windows warmup limit work
dbus-run-session ${DBUS_SESSION_CONFIG:+--config-file="$DBUS_SESSION_CONFIG"} -- bash -c inner
