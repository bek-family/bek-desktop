# A Bek app: opened from the launcher, written in, and the theme changed
# under it.
act launcher 1; write "eslat"; write -k Return; sleep 3; away; shot notes
click 640 690; write "Oʻzbekiston gʻoyasi"; away; shot notes-written
write -k Escape; sleep 0.6
pkill -9 -x bek-shell; sleep 0.5; shot shell-killed
still bek-shell & sleep 2; shot shell-again
