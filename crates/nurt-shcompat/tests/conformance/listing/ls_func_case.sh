f() { case $1 in a|b) echo ab;; c) echo c;& d) echo d;;& *) echo other;; esac; }
declare -f f
