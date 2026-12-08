printf 'echo sh-env-ran\n' > envf
ENV=$PWD/envf sh -c 'echo main'
ENV=$PWD/envf sh -i -c 'echo main' < /dev/null 2>/dev/null
