printf 'set bell-style visible\n' > inc
printf '$include %s/inc\n' "$PWD" > rc
bind -f rc
bind -V | grep bell
