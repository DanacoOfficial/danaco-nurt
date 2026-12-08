n=50
declare -a sieve
for ((i=2; i<=n; i++)); do sieve[i]=1; done
for ((i=2; i*i<=n; i++)); do
  if [[ ${sieve[i]} == 1 ]]; then
    for ((j=i*i; j<=n; j+=i)); do sieve[j]=0; done
  fi
done
out=()
for ((i=2; i<=n; i++)); do [[ ${sieve[i]} == 1 ]] && out+=($i); done
echo "${out[*]}"
