set -u; [[ -v nothing_xyz ]] || echo not_set; [[ -z ${nothing_xyz-} ]] && echo empty
