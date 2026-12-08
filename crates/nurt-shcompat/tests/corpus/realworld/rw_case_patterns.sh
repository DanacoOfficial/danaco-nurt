for v in apple 42 "" x.tar.gz Hello; do
  case $v in
    [0-9]*) echo "$v: number";;
    *.tar.gz|*.tgz) echo "$v: archive";;
    [A-Z]*) echo "$v: capitalized";;
    "") echo "empty";;
    a*e) echo "$v: a..e";;
    *) echo "$v: other";;
  esac
done
case a in a) echo fall;;& *) echo through;; esac
case b in a) echo no;; b) echo b;;& *) echo star;; esac
