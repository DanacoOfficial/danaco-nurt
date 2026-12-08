shopt -s expand_aliases; alias a1='echo one' a2='echo two'; alias -p | sort | head -2; unalias a1; alias | wc -l | tr -d ' '
