for i in 1 2 3 10 100; do printf '%3d %5d %8.3f %s\n' $i $((i*i)) "$(echo "scale=3; $i/7" | bc 2>/dev/null || echo 0)" "$(printf '%x' $i)"; done
