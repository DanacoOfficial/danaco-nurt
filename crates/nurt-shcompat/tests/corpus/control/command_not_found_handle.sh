command_not_found_handle() { echo "handler: $1"; return 42; }
nonexistent_cmd_xyz arg
echo "rc=$?"
unset -f command_not_found_handle
nonexistent_cmd_xyz 2>&1
echo "rc=$?"
