exec /nonexistent_cmd_q 2>&1; echo "rc=$?"
( exec /nonexistent_cmd_q ) 2>&1; echo "rc=$?"
touch noexec; ( exec ./noexec ) 2>&1; echo "rc=$?"
shopt -s execfail; exec /nonexistent_cmd_q 2>&1; echo "rc=$?"
