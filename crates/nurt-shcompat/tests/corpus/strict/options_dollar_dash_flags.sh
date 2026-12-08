set -e; set -u; set -f
echo "$-" | tr -d 'hBHim' | grep -o '[a-z]' | sort | tr -d '\n'; echo
