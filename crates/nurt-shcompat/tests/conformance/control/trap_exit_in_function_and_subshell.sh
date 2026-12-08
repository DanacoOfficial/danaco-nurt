f() { trap 'echo f_exit' EXIT; echo in f; }
f
echo main
( trap 'echo sub_exit' EXIT; echo in sub )
echo end
