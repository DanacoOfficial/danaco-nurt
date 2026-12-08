permute() { local prefix=$1 rest=$2 i; if [ -z "$rest" ]; then echo "$prefix"; return; fi; for ((i=0;i<${#rest};i++)); do permute "$prefix${rest:i:1}" "${rest:0:i}${rest:i+1}"; done; }
permute "" abc | tr '\n' ' '; echo
