printf 'trap "echo src_trap" EXIT\nf() { echo f_from_src; }\n' > t.sh
. ./t.sh
f
echo end
