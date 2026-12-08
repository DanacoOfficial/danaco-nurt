printf 'echo $0 $1 $# ${BASH_SOURCE[0]}\n' > s
bash s a b
bash ./s
bash -- s x
bash -x s 2>&1
cd /; bash "$OLDPWD/s" z
