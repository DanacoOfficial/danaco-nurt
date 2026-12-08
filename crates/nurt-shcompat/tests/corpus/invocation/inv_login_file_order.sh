printf 'echo profile-ran\n' > .profile
printf 'echo login-ran\n' > .bash_login
echo -- login_and_profile
bash --login -c 'echo main' < /dev/null
rm .bash_login
echo -- only_profile
bash --login -c 'echo main' < /dev/null
printf 'echo bash_profile-ran\n' > .bash_profile
echo -- bash_profile_first
bash --login -c 'echo main' < /dev/null
