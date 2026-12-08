printf 'x=from_source\necho "in source: $1 $#"\nfunc() { echo func; }\n' > lib.sh
source lib.sh a b
echo "$x"
func
. ./lib.sh
echo "$#"
