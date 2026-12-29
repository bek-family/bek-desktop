# The lock: covering the screen, and still covering it once it is killed.
still bek-lock --screen & sleep 1.8; away; shot lock
write "sir"; shot lock-written
pkill -9 -f "bek-lock --screen"; sleep 0.6; shot lock-killed
