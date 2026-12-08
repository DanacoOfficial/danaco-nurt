declare -n r=t; t=1; unset r; echo "[${r-unset}] [$t]"
declare -n q=t2; unset -n q; echo "[${q-unset}]"
