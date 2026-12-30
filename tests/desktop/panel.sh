# The panel, the launcher and what opens over it.
away; shot panel
act launcher 1.5; shot launcher
write "not"; shot launcher-found
write -k Escape
act quick; shot quick; write -k Escape
act notifications; shot centre; write -k Escape
act power; shot power; write -k Escape
click 555 760 right; away; shot program-menu; click 300 300
away; act volume-up 0.4; shot level; sleep 1.5
# What was copied, a password left out, and chosen by the arrows.
for words in "Birinchi" "https://bek.uz" $'Uch\nqator\nmatn'; do wl-copy "$words" > /dev/null 2>&1; sleep 0.3; done
wl-copy --sensitive "maxfiy" > /dev/null 2>&1; sleep 0.3
act clipboard; write -k Down; away; shot clips; write -k Escape
# Everything on one panel at the screen's foot.
sed -i 's/"panel": "dock"/"panel": "bar"/' "$HOME/.config/bek-desktop/preferences.json"
pkill -x bek-shell; sleep 0.4; still bek-shell & sleep 1.8
away; shot bar
click 663 772 right; away; shot bar-menu; click 300 300
act quick; shot bar-quick; write -k Escape
