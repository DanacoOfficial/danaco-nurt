set -e
(( 0 )) && echo no
echo "still running"
(( 0 )) || echo alt
x=0
(( x++ )) || echo "post-increment gave zero"
echo $x
