trap 'echo x' SIGINT 2 int
trap -p | sort
trap - 2
trap -p | sort
