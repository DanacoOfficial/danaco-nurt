bash -c 'exec bash -c "echo replaced \$0 \$1" x y'
bash -c 'exec -a custom bash -c "echo \$0"' 2>&1
bash -c 'exec -c env | wc -l | tr -d " "'
bash -c 'exec -l bash -c "shopt -q login_shell; echo \$?"' 2>&1
