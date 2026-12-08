exec 3>f; exec 3>&-; echo x >&3 2>&1; echo "rc=$?"
