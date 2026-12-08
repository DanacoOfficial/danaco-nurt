for i in 1 5 10 50 100; do printf '%3d%% [%-10s]\n' "$i" "$(printf '%*s' $((i/10)) '' | tr ' ' '#')"; done
printf '%-8s|%8s|\n' left right
printf '%08.3f|%+d|%x\n' 3.14159 5 255
