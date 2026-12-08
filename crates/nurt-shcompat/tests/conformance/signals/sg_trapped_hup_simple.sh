trap : HUP
sh -c 'kill -HUP $$'
echo "rc=$?"
