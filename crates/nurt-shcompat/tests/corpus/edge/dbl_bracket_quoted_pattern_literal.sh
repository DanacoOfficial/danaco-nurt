p='a*'; [[ 'a*' == "$p" ]] && echo lit; [[ abc == "$p" ]] || echo nolit; [[ abc == $p ]] && echo glob
