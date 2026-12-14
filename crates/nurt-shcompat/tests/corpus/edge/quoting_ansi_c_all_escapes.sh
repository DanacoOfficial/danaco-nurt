echo $'\a\b\e\f\n\r\t\v\\\'\"' | od -An -v -tx1 | tr -d " \n"; echo
