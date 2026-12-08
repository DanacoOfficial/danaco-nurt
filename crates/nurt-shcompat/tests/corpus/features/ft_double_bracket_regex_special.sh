[[ "a.b" =~ a\.b ]] && echo 1
[[ "axb" =~ a\.b ]] || echo 2
re='a.b'; [[ axb =~ $re ]] && echo 3
[[ axb =~ "a.b" ]] || echo 4
[[ "foo bar" =~ ^(foo)\ (bar)$ ]] && echo "${BASH_REMATCH[2]}"
[[ aaa =~ ^a{2,3}$ ]] && echo 5
[[ 'ab' =~ (a)(x)?(b) ]]; echo "${#BASH_REMATCH[@]} [${BASH_REMATCH[2]}]"
