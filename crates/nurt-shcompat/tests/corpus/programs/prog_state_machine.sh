state=start
for ev in go go pause go stop; do
  case "$state:$ev" in
    start:go) state=running;;
    running:pause) state=paused;;
    paused:go) state=running;;
    running:stop|paused:stop) state=stopped;;
    *) echo "ignored $ev in $state";;
  esac
  echo "$ev -> $state"
done
