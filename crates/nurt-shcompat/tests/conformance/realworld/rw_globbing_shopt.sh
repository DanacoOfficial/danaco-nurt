touch a.txt b.txt .hidden c.log 'sp ace.txt'
echo *.txt
shopt -s dotglob; echo * | tr ' ' '\n' | sort | tr '\n' ' '; echo
shopt -u dotglob
shopt -s nullglob; echo nomatch*; echo "[$(echo zzz*)]"
shopt -u nullglob; echo nomatch*
shopt -s failglob; echo zzz* 2>&1; echo "rc=$?"; shopt -u failglob
shopt -s nocaseglob; echo A.TXT; echo B.*
shopt -s extglob
echo @(a|b).txt; echo !(*.txt) | tr ' ' '\n' | sort | tr '\n' ' '; echo
mkdir -p d1/d2; touch d1/f1 d1/d2/f2
shopt -s globstar; echo d1/**/f* | tr ' ' '\n' | sort | tr '\n' ' '; echo
