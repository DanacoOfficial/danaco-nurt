[[ ab == @(ab|cd) ]] && echo bracket_ok
shopt -s extglob
shopt -u extglob
[[ cd == @(ab|cd) ]] && echo still_ok
