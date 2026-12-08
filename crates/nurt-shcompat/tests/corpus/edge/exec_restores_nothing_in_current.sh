exec 3>keep.txt; echo a >&3; exec 3>&-; cat keep.txt
