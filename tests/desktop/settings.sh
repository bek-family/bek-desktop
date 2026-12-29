# The settings' pages, one after another in one window.
bek-settings look & sleep 1.8; away; shot settings-look
for page in keyboard pointer shortcuts language; do
	bek-settings "$page"; sleep 0.7; shot "settings-$page"
done
bek-settings look; sleep 0.5; click 556 174; away; shot settings-dark
