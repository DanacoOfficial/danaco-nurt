trap 'echo ERR' ERR
if false; then :; fi
false || true
! false
echo end
