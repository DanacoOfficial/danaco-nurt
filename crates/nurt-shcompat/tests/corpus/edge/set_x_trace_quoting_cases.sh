exec 2>&1; set -x; echo "a b" 'c d' e\ f $'g\th' ''; x=$'y\nz'; set +x
