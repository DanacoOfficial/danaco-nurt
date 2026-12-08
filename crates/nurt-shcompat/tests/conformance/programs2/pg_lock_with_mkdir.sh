lock=lockdir
acquire() { mkdir "$lock" 2>/dev/null; }
acquire && echo got1
acquire && echo got2 || echo busy
rmdir "$lock"
acquire && echo got3
