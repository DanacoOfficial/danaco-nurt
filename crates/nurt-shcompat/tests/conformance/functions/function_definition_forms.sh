f() { echo f; }
function g { echo g; }
function h() { echo h; }
i() ( echo i_subshell )
j() if true; then echo j; fi
k() for x in 1 2; do echo k$x; done
f; g; h; i; j; k
