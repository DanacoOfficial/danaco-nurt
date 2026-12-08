f() { declare -g G=1; declare L=2; }; f; echo "${G-unset} ${L-unset}"
