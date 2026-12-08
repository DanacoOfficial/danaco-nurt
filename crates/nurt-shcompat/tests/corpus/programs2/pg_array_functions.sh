push() { local -n arr=$1; shift; arr+=("$@"); }
pop() { local -n arr=$1; local last=${arr[-1]}; unset 'arr[-1]'; echo "$last"; }
stack=(); push stack a b c
echo "${stack[@]}"; pop stack; echo "${stack[@]}"
contains() { local e m=$1; shift; for e; do [[ $e == "$m" ]] && return 0; done; return 1; }
contains b "${stack[@]}" && echo has_b
contains z "${stack[@]}" || echo no_z
