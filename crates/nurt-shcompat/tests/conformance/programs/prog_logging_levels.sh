declare -A LEVELS=([debug]=0 [info]=1 [warn]=2 [error]=3)
LOG_LEVEL=info
log() {
  local level=$1; shift
  (( ${LEVELS[$level]} >= ${LEVELS[$LOG_LEVEL]} )) || return 0
  printf '[%-5s] %s\n' "${level^^}" "$*"
}
log debug "hidden"; log info "started"; log warn "careful: $((1+1)) things"; log error "boom"
LOG_LEVEL=debug; log debug "now visible"
