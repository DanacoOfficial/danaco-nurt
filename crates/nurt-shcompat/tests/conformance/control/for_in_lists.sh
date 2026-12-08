for i in a b c; do printf '[%s]' "$i"; done; echo
for i in "a b" c; do printf '[%s]' "$i"; done; echo
for i in; do echo never; done
for i in $(echo 1 2 3); do printf '[%s]' "$i"; done; echo
for i in {1..3}; do printf '[%s]' "$i"; done; echo
for i in *.nomatch; do printf '[%s]' "$i"; done; echo
touch f1 f2
for i in f*; do printf '[%s]' "$i"; done; echo
