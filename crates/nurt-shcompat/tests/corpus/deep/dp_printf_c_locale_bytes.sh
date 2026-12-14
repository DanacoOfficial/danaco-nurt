printf '%s|' é ü; echo
printf '%3s|%-3s|' é é; echo
printf '%.1s|' é | od -An -v -tx1 | tr -d " \n"; echo
printf '%c' é | od -An -v -tx1 | tr -d " \n"; echo
echo -n é | wc -c | tr -d ' '
x=é; echo "${#x}"
