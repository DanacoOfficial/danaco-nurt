A=(1 2 3 4); B=(5 6 7 8); C=()
n=2
for ((i=0;i<n;i++)); do for ((j=0;j<n;j++)); do s=0; for ((k=0;k<n;k++)); do s=$((s + A[i*n+k]*B[k*n+j])); done; C[i*n+j]=$s; done; done
echo "${C[@]}"
