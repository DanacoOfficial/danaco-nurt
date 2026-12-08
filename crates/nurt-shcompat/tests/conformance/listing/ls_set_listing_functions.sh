f() { echo in_f; }
set | sed -n '/^f ()/,/^}/p'
