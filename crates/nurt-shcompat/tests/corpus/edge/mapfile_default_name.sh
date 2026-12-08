printf 'a\nb\n' | { mapfile; echo "${#MAPFILE[@]}"; }
