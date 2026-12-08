mkdir -p t/a/b t/c; touch t/a/f1 t/a/b/f2 t/c/f3 t/top
walk() { local d=$1 ind=$2 e; for e in "$d"/*; do echo "$ind${e##*/}"; [[ -d $e ]] && walk "$e" "$ind  "; done; }
walk t ""
