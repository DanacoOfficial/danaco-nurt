exec 3>&1; echo to3 >&3; exec 3>&-
exec 4>&1 5>&2; echo e >&5 2>&1; exec 4>&- 5>&-
