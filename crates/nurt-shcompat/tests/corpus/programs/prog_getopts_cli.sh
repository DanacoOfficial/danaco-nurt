#!/bin/bash
set -eu
usage() { printf 'usage: %s [-v] [-n count] [-o file] files...\n' "${0##*/}" >&2; exit 2; }
verbose=0 count=1 out=
while getopts ":vn:o:h" opt; do
  case $opt in
    v) verbose=1;;
    n) count=$OPTARG;;
    o) out=$OPTARG;;
    h) usage;;
    :) echo "missing argument for -$OPTARG" >&2; usage;;
    \?) echo "bad option -$OPTARG" >&2; usage;;
  esac
done
shift $((OPTIND - 1))
[ $# -gt 0 ] || usage
echo "verbose=$verbose count=$count out=${out:-none} files=$#"
for f in "$@"; do
  for ((i = 1; i <= count; i++)); do echo "$f #$i"; done
done
