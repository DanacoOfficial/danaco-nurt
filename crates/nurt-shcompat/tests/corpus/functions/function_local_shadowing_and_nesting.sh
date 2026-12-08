x=0
outer() { local x=1; inner; echo "outer: $x"; }
inner() { echo "inner sees: $x"; x=2; local x=3; echo "inner local: $x"; }
outer
echo "global: $x"
