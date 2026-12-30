# Notifications: as they come, their buttons, urgent ones, quiet.
notify-send -a Sinov "Salom" "Bu <b>birinchi</b> xabar" -A ha=Ha -A yoq=Yoʻq > "$BEK_WORK/pressed" &
# The second is the newer one, each time.
sleep 0.4
notify-send -a Sinov -u critical "Muhim" "Batareya kam"
sleep 0.8; away; shot notices
click 1150 267; echo "pressed: $(cat "$BEK_WORK/pressed")"
act notifications; away; shot notices-kept; write -k Escape
