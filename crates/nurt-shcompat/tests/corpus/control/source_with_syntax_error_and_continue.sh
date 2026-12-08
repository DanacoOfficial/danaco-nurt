printf 'echo ok\nif then\n' > bad.sh
. ./bad.sh
echo "rc=$?"
echo continues
