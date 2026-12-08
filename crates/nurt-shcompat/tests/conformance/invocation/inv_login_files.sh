printf 'echo profile-ran\n' > .profile
printf 'echo bash_profile-ran\n' > .bash_profile
printf 'echo bashrc-ran\n' > .bashrc
echo -- login
bash --login -c 'echo main' < /dev/null
echo -- noprofile
bash --login --noprofile -c 'echo main' < /dev/null
echo -- bashrc-interactive
bash -i -c 'echo main' < /dev/null 2>/dev/null
echo -- norc
bash -i --norc -c 'echo main' < /dev/null 2>/dev/null
echo -- plain
bash -c 'echo main' < /dev/null
