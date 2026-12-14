bind -P | head -8
bind -P | wc -l | tr -d ' '
bind -P | grep -E 'self-insert|backward-char|not bound' | head -6
