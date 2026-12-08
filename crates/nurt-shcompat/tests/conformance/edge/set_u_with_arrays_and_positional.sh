set -u; a=(1); echo "${a[0]}"; set --; echo "${1-d}"; echo "$#"
