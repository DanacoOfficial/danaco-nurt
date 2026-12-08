trap 'echo x' NOSUCHSIG
echo "rc=$?"
trap -p NOSUCHSIG
echo "rc=$?"
