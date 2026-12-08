break 2>&1; echo "rc=$?"
continue 2>&1; echo "rc=$?"
for i in 1; do break 0 2>&1; echo "rc=$?"; done
for i in 1; do break x 2>&1; echo "rc=$?"; done
for i in 1 2; do for j in 1; do break 5; done; echo "after inner $i"; done
echo end
