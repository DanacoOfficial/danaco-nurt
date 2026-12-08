outer() { inner() { echo inner; }; }
type inner 2>&1 | head -1
outer
inner
