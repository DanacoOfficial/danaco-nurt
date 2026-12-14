for m in emacs emacs-standard emacs-meta emacs-ctlx vi vi-move vi-command vi-insert; do echo "$m $(bind -m $m -p | grep -vc '^#') $(bind -m $m -P | wc -l | tr -d ' ')"; done
bind -m emacs-meta -p | head -6
bind -m emacs-ctlx -p | head -6
bind -m vi-insert -p | head -6
bind -m vi-command -p | grep -v '^#' | head -6
