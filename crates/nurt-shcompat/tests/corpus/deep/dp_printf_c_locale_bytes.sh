printf '%s|' é ü; echo
printf '%3s|%-3s|' é é; echo
printf '%.1s|' é | od -c | head -1
printf '%c' é | od -c | head -1
echo -n é | wc -c
x=é; echo "${#x}"
