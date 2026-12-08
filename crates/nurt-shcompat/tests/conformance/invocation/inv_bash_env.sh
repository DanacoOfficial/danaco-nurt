printf 'echo env-file-ran $0\n' > envf
BASH_ENV=$PWD/envf bash -c 'echo main'
BASH_ENV=$PWD/nosuch bash -c 'echo main' 2>&1
BASH_ENV='$PWD/envf' bash -c 'echo main'
BASH_ENV=$PWD/envf bash -i -c 'echo main' < /dev/null 2>/dev/null
BASH_ENV=$PWD/envf sh -c 'echo main'
BASH_ENV=$PWD/envf bash --posix -c 'echo main'
