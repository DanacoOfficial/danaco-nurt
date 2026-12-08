stack=(); push() { stack+=("$1"); }; pop() { local n=${#stack[@]}; (( n )) || return 1; echo "${stack[n-1]}"; unset 'stack[n-1]'; }
push a; push b; push c; pop; pop; push d; echo "${stack[@]} (${#stack[@]})"
queue=(1 2 3); queue+=(4); head=${queue[0]}; queue=("${queue[@]:1}"); echo "$head | ${queue[*]}"
