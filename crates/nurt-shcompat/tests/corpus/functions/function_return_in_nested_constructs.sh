f() {
  for i in 1 2 3; do
    if [ $i = 2 ]; then return 7; fi
    echo $i
  done
  echo never
}
f; echo "rc=$?"
g() { while true; do return 5; done; }
g; echo "rc=$?"
h() { { return 6; }; echo no; }
h; echo "rc=$?"
