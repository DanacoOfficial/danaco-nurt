walk() { local -a items=("$@"); [ ${#items[@]} -eq 0 ] && return; echo "${items[0]}"; walk "${items[@]:1}"; }; walk a b c
