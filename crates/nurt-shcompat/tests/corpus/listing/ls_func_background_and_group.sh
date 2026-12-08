f() { sleep 1 & { a; b; }; ( c; d ); }
declare -f f
