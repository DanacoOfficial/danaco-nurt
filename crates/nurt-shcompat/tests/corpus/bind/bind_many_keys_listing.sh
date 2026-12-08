bind -m emacs '"a": abort'
bind -m emacs '"b": abort'
bind -m emacs '"c": abort'
bind -q abort
bind -P | grep '^abort'
