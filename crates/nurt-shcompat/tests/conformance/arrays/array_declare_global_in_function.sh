f() { declare -g -a G=(1 2); declare L=(3 4); }
f
echo "${G[@]}"
echo "${L[@]}"
