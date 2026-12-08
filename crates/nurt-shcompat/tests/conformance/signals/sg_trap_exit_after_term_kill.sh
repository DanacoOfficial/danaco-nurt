trap 'echo exit_trap' EXIT
sh -c 'kill -TERM $$'
echo main_continues
