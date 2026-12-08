{ sh -c 'kill -KILL $$'; } 2>/dev/null
echo "rc=$?"
{ sh -c 'kill -USR1 $$'; } 2>/dev/null
echo "rc=$?"
{ sh -c 'kill -HUP $$'; } 2>/dev/null
echo "rc=$?"
