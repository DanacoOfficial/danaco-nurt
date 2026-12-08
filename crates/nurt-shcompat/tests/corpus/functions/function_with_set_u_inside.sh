f() { set -u; echo "$undefined_xyz"; echo not_reached; }
( f ) 2>&1
echo "rc=$?"
