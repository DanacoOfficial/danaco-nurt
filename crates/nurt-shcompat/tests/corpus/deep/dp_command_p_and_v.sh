command -p ls / > /dev/null; echo "rc=$?"
PATH=/nonexistent; command -v ls; echo "rc=$?"
command -p echo viap
command -v echo
unset PATH; command -v echo
