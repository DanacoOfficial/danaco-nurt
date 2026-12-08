printf 'echo "args: $@"; return 3\n' > s.sh; . ./s.sh a b; echo "rc=$?"
