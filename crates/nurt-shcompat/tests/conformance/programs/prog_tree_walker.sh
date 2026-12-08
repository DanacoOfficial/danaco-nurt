mkdir -p t/a/b t/c; touch t/a/f1 t/a/b/f2 t/c/f3 t/f4
walk() { local dir=$1 indent=$2 e; for e in "$dir"/*; do [ -e "$e" ] || continue; echo "${indent}${e##*/}"; [ -d "$e" ] && walk "$e" "  $indent"; done; }
walk t ""
