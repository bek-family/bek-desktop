# What each script has at hand, run inside its session.
STILL="2026-12-29 10:00:00"
# The hour stands still; what waits by the monotonic clock goes on.
still() { FAKETIME_DONT_FAKE_MONOTONIC=1 faketime -f "$STILL" "$@"; }

mkfifo "$BEK_WORK/hand"
hand "${BEK_SIZE:-1280x800}" < "$BEK_WORK/hand" & exec 7> "$BEK_WORK/hand"
does() { for one in "$@"; do echo "$one" >&7; done; }
click() { does "at $1 $2" "wait 60" "${3:-click}"; sleep 0.6; }
away() { does "at 2 2"; sleep 0.2; }
write() { wtype "$@"; sleep 0.4; }
act() { bek-shell do "$1"; sleep "${2:-0.7}"; }
shot() { grim "$BEK_WORK/shots/$1.png"; }

# A keyboard that stays, so that the seat has one between the words.
wtype -s 1000000 &
still bek-shell &
sleep 2.5
. "$BEK_SCRIPT"
# The compositor ends with this, and all that is in it.
