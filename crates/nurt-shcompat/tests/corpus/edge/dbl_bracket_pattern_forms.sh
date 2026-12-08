[[ abc == a?c ]] && echo 1; [[ abc == a[b-d]c ]] && echo 2; [[ abc == *c ]] && echo 3; [[ abc != a* ]] || echo 4
