f() {
  # comment
  echo a # trailing
  : "not a comment"
}
declare -f f
