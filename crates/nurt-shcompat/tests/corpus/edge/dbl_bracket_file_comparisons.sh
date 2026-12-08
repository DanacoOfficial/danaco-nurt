touch a; sleep 0.01; touch b; [[ b -nt a ]] && echo nt; [[ a -ot b ]] && echo ot; [[ a -ef a ]] && echo ef
