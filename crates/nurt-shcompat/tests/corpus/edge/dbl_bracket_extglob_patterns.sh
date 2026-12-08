shopt -s extglob; [[ abc == @(abc|def) ]] && echo 1; [[ abc == !(x*) ]] && echo 2; [[ aaa == +(a) ]] && echo 3
