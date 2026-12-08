set -e
for i in 1 2 3; do
  echo $i
  [ $i -eq 2 ] && false
  echo after $i
done
echo end
