set -- a
shift 5
echo "after shift rc=$?"
. /nonexistent_file_xyz
echo not_reached
