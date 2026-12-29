# The panel, the launcher and what opens over it.
away; shot panel
act launcher 1.5; shot launcher
write "not"; shot launcher-found
write -k Escape
act quick; shot quick; write -k Escape
act notifications; shot centre; write -k Escape
act power; shot power; write -k Escape
click 663 772 right; away; shot program-menu; click 300 300
away; act volume-up 0.4; shot level
