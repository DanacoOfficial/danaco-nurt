for w in abc a1 "" Z; do
  case $w in
    a*c) echo "$w ac";;
    [a-z][0-9]) echo "$w letter-digit";;
    "") echo empty;;
    *) echo "$w other";;
  esac
done
case x in x|y) echo xy;; esac
case "a b" in "a b") echo spaced;; esac
