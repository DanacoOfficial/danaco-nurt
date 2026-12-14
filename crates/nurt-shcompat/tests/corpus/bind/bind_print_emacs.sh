bind -p | head -12
bind -p | wc -l | tr -d ' '
bind -p | tail -4
bind -p | grep -c 'not bound'
