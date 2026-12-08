( ( echo nested ) )
( echo a; ( echo b ); echo c )
{ echo g1; { echo g2; }; }
x=$( ( echo sub1; echo sub2 ) | wc -l )
echo $x
