{ sh -c 'kill -TERM $$'; } 2>/dev/null
echo "rc=$?"
{ sh -c 'kill -KILL $$'; } 2>/dev/null
echo "rc=$?"
