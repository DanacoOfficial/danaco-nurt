[[ abc == abc ]] && echo eq
[[ abc == a* ]] && echo glob
[[ abc == "a*" ]] || echo quoted_glob_literal
[[ abc != abd ]] && echo ne
[[ abc < abd ]] && echo lt
[[ b > a ]] && echo gt
[[ -z "" ]] && echo z
[[ -n x ]] && echo n
[[ abc ]] && echo nonempty
[[ "" ]] || echo empty
