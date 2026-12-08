unset v
( : "${v:?no v}" ) 2>&1
( : "${v?}" ) 2>&1
v=
( : "${v:?empty v}" ) 2>&1
( : "${v?not triggered}" ) 2>&1; echo "rc=$?"
