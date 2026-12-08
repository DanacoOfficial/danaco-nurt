echo $LINENO
echo $LINENO $LINENO
f() {
  echo in f $LINENO
}
f
echo $(echo $LINENO)
cat <<EOF
$LINENO
EOF
echo $LINENO
