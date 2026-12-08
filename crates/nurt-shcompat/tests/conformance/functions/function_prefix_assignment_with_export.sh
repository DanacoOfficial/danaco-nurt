f() { sh -c 'echo "child: $PV"'; }
PV=prefix f
echo "[${PV-unset}]"
