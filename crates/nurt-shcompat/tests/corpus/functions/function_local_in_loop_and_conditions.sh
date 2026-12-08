f() {
  for i in 1 2; do local v=$i; done
  echo "$v $i"
}
f
echo "[${v-u}] [${i-u}]"
