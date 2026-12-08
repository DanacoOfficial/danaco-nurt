export FOO=bar
exec -c env | grep -c FOO || echo "no env"
