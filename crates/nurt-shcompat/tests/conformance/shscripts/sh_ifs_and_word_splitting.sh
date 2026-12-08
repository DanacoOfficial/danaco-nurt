IFS=:; set -- a:b::c; echo $#
IFS=" 	
"; x="  a   b  "; set -- $x; echo $#
IFS=,; set -- "a,b" c; echo "$*"; echo "$@"
unset IFS; set -- 1 2 3; echo "$*"
