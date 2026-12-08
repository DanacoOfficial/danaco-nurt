set -u
a=(1 2)
echo "${a[1]}"
echo "${a[5]-none}"
echo "${a[5]}"
echo after
