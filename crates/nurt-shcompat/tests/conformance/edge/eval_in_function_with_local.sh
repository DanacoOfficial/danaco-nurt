f() { local v=1; eval 'v=2'; echo $v; }; f; echo "${v-unset}"
