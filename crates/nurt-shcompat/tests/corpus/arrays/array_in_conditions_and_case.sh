a=(foo bar)
case "${a[0]}" in foo) echo matched;; esac
[[ "${a[*]}" == "foo bar" ]] && echo star_match
