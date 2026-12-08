bind 'set editing-mode vi'
bind -v | grep -E 'editing-mode|keymap'
bind 'set editing-mode emacs'
bind -v | grep -E 'editing-mode|keymap'
bind 'set bell-style none'
bind -V | grep bell
bind 'set editing-mode foo'
bind 'set bell-style loud'
bind 'set completion-query-items 5x'
bind -V | grep query
bind 'set show-all-if-ambiguous on'
bind -v | grep ambiguous
bind 'set show-all-if-ambiguous'
bind -v | grep ambiguous
bind 'set mark-directories 1'
bind 'set mark-directories 0'
bind -v | grep mark-directories
bind 'set comment-begin ;;'
bind -v | grep comment
bind 'set keymap vi-command'
bind -v | grep keymap
