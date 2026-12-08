a=(a b c d e)
i=1
echo ${a[i+1]} ${a[i*2]} ${a[(i+1)*2-1]}
s=abcdefgh
echo ${s:i+1:i*2} ${s: -i-1}
