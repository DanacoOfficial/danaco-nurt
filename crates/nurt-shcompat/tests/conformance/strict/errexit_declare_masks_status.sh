set -e
f() { declare x=$(false); echo masked; }
f
echo end
