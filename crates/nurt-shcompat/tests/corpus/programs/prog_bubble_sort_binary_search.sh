arr=(34 7 23 32 5 62 32 7)
n=${#arr[@]}
for ((i=0;i<n;i++)); do for ((j=0;j<n-i-1;j++)); do
  if (( arr[j] > arr[j+1] )); then t=${arr[j]}; arr[j]=${arr[j+1]}; arr[j+1]=$t; fi
done; done
echo "${arr[*]}"
search() { local lo=0 hi=$((n-1)) mid; while ((lo<=hi)); do mid=$(((lo+hi)/2)); if ((arr[mid]==$1)); then echo "found $1 at $mid"; return 0; elif ((arr[mid]<$1)); then lo=$((mid+1)); else hi=$((mid-1)); fi; done; echo "$1 not found"; return 1; }
search 23; search 24
