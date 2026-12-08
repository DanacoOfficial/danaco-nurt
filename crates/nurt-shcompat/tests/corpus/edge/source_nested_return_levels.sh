printf 'echo inner; return 2\n' > i.sh; printf '. ./i.sh; echo "after inner $?"\n' > o.sh; . ./o.sh
