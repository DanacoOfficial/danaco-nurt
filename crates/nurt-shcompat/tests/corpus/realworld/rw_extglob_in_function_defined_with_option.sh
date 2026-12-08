shopt -s extglob
f() { case x in @(x|y)) echo in_f;; esac; }
f
shopt -u extglob
echo end
