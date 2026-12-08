foo_a=1 foo_b=2 bar=3
echo ${!foo_*}
echo ${!foo_@}
for n in "${!foo_@}"; do echo "n=$n"; done
