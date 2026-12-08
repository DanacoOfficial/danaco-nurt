declare -u U; U=abc; echo $U; U+=def; echo $U
declare -l L=ABC; echo $L
declare -c C; C='hello world'; echo $C
x=hello; echo "${x^} ${x^^} ${x^^[l]} ${x,,} ${x~} ${x~~}"
y=HELLO; echo "${y,} ${y,,} ${y,,[LO]} ${y~~}"
