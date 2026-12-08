f() { coproc cat; coproc NAME { sleep 1; }; function g { echo g; }; h() { echo h; }; }
declare -f f
