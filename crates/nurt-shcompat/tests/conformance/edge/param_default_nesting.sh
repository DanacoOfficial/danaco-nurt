unset a b; echo "${a:-${b:-deep}}"; b=B; echo "${a:-${b:-deep}}"
