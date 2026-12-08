IFS=:; s="a:b::c"; set -- $s; echo $#
IFS=' '; s="  lead trail  "; set -- $s; echo $# 
IFS=; set -- $s; echo $#
unset IFS; set -- $s; echo $#
IFS=,; a=(x y z); echo "${a[*]}" "${a[@]}"
