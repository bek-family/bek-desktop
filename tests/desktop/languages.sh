# The desktop in its other two languages: the launcher, the quick settings
# and the settings.
for language in ru-RU en-US; do
	sed -i "s/\"language\": \"[^\"]*\"/\"language\": \"$language\"/" "$HOME/.config/bek-desktop/preferences.json"
	pkill -x bek-shell; sleep 0.4; still bek-shell & sleep 1.8
	act launcher 1; away; shot "launcher-$language"; write -k Escape
	act quick; away; shot "quick-$language"; write -k Escape
	bek-settings look & sleep 1.5; away; shot "settings-$language"; pkill -x bek-settings; sleep 0.4
done
