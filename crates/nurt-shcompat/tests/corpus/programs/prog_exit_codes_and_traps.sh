(
  trap 'echo cleanup1' EXIT
  ( trap 'echo cleanup2' EXIT; exit 3 )
  echo "inner status $?"
  exit 4
)
echo "outer status $?"
