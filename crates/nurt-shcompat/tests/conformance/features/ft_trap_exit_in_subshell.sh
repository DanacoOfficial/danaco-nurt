trap 'echo parent_exit' EXIT
( trap 'echo sub_exit' EXIT; echo in_sub )
echo after
