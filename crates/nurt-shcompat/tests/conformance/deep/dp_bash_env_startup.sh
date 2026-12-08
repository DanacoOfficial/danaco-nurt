echo 'echo from_bash_env' > env.sh
BASH_ENV=$PWD/env.sh bash -c 'echo main' 2>&1
echo 'echo from_bash_env_file' > env2.sh
cat > top.sh <<'EOF'
echo top
EOF
BASH_ENV=$PWD/env2.sh bash top.sh
