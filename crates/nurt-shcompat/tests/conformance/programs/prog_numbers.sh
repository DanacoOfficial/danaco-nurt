gcd() { local a=$1 b=$2 t; while (( b )); do t=$b; b=$((a % b)); a=$t; done; echo $a; }
fib() { local n=$1 a=0 b=1 i; for ((i=0;i<n;i++)); do printf '%d ' $a; ((b+=a, a=b-a)); done; echo; }
primes() { local n=$1 i j; for ((i=2;i<=n;i++)); do for ((j=2;j*j<=i;j++)); do ((i%j==0)) && continue 2; done; printf '%d ' $i; done; echo; }
fact() { local n=$1 r=1; while ((n>1)); do ((r*=n--)); done; echo $r; }
gcd 48 18; fib 12; primes 40; fact 10
printf '%d in hex is %x, octal %o, binary ' 255 255 255
n=10; bin=; while ((n)); do bin=$((n%2))$bin; n=$((n/2)); done; echo $bin
echo $(( 2**20 )) $(( (1<<10) - 1 ))
