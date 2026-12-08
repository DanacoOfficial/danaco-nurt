set -C
echo one > clobbered.txt
echo two > clobbered.txt
echo "rc=$?"
echo three >| clobbered.txt
echo "rc=$?"
cat clobbered.txt
