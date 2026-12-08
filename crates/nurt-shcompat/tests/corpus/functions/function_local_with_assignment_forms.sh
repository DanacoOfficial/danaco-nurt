f() {
  local a=1 b=$a c
  echo "[$a] [$b] [${c-unset}]"
  local d=$(echo sub)
  echo "$d"
  local e="x y"
  echo "$e"
}
f
