d=out_dir
mkdir $d
n=file
echo x > $d/$n.txt
echo y > "$d/${n}2.txt"
cat $d/*.txt | sort
echo z > $(echo cmd_sub.txt)
cat cmd_sub.txt
