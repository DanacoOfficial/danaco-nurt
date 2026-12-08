set -e
f() { return 2; }
f && echo "not printed"
echo "continues: $?"
f
echo "not reached"
