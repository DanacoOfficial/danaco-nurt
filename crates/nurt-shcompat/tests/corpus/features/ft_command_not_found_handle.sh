command_not_found_handle() { echo "cnf: $1 ($#)"; return 42; }
nonexistent_cmd_q a b; echo "rc=$?"
