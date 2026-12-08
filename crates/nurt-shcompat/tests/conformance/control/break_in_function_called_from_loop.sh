f() { break; }
for i in 1 2 3; do echo $i; f; echo after_f; done 2>&1
echo end
