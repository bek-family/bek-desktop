#!/bin/bash
# A session without a screen for one of the scripts beside this one: a home
# and a bus of its own, one moment that never passes, one plain wallpaper.
# session.sh <script>; xtask names the folders.
set -u
export HOME="$BEK_WORK/home" XDG_RUNTIME_DIR="$BEK_WORK/run" LANG=C.UTF-8 TZ=UTC
export BEK_SCRIPT="$1" BEK_NESTED=1 XDG_CURRENT_DESKTOP=Bek RUST_LOG="${RUST_LOG:-warn}"
export PATH="$BEK_ROOT/target/debug:$BEK_ROOT/target/debug/examples:$PATH"
export XDG_DATA_DIRS="$BEK_WORK/share:$BEK_APPS_AT:$BEK_ROOT/session"
export BEK_SYSTEM_APPS="$BEK_APPS_AT/bek/apps" BEK_DEFAULTS="$BEK_ROOT/session"
unset WAYLAND_DISPLAY DISPLAY XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME XDG_STATE_HOME
# What the apps' compiler made is kept from one run to the next.
mkdir -p "$HOME"/{Pictures,Music,Videos,Documents,Downloads,.config/bek-desktop} \
	"$XDG_RUNTIME_DIR" "$BEK_ROOT/target/test/cache"
ln -s "$BEK_ROOT/target/test/cache" "$HOME/.cache"
chmod 700 "$XDG_RUNTIME_DIR"
# The one icon theme there is: the computer's own ones are of its day.
OWN="$BEK_WORK/share/icons/hicolor/256x256/apps"
mkdir -p "$OWN"
for name in settings store; do cp "$BEK_ROOT/assets/icons/$name.png" "$OWN/dev.bek.$name.png"; done
printf '[Icon Theme]\nName=Hicolor\nDirectories=256x256/apps\n[256x256/apps]\nSize=256\n' \
	> "$BEK_WORK/share/icons/hicolor/index.theme"
cat > "$HOME/.config/bek-desktop/preferences.json" <<J
{"language": "uz-UZ", "motion": false, "wallpaper": "$BEK_ROOT/tests/desktop/ground.png",
 "pinned": ["dev.bek.files", "dev.bek.notes"], "meters": false}
J
cat > "$HOME/sway.conf" <<C
output HEADLESS-1 resolution ${BEK_SIZE:-1280x800} scale 1
default_border none
for_window [app_id=".*"] floating enable
exec 'bash "$BEK_ROOT/tests/desktop/inside.bash" > "$BEK_WORK/log" 2>&1; swaymsg exit'
C
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
exec dbus-run-session -- sway -c "$HOME/sway.conf" > "$BEK_WORK/sway.log" 2>&1
