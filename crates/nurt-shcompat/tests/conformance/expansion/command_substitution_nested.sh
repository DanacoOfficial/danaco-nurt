echo $(echo $(echo deep))
echo "$(echo "$(echo "x y")")"
echo `echo \`echo inner\``
echo $(echo ")")
echo $(case x in x) echo case;; esac)
