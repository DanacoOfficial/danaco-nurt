a=(1 3 5 7 9 11 13)
bs() { local lo=0 hi=$((${#a[@]}-1)) mid; while (( lo <= hi )); do mid=$(( (lo+hi)/2 )); if (( a[mid] == $1 )); then echo $mid; return 0; elif (( a[mid] < $1 )); then lo=$((mid+1)); else hi=$((mid-1)); fi; done; echo -1; return 1; }
bs 7; bs 1; bs 13; bs 4
