a='it'"'"'s'; echo "$a"
b="say \"hi\""; echo "$b"
c=$'tab\there'; echo "$c"
d='$HOME `x` \n'; echo "$d"
printf '%s\n' "a b" 'c d' e\ f
set -- "one two" three; for x in "$@"; do echo "<$x>"; done; for x in $@; do echo "<$x>"; done
