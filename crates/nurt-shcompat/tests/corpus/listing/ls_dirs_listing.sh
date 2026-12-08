mkdir -p d1 d2
pushd d1 >/dev/null
pushd ../d2 >/dev/null
dirs | sed "s#$PWD#PWD#g;s#$HOME#~#g" | wc -w
dirs -v | wc -l
dirs -c; dirs | wc -w
