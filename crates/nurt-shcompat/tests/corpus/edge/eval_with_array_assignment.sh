eval 'a=(1 2 3)'; echo "${#a[@]}"; name=b; eval "$name=(x y)"; echo "${b[1]}"
