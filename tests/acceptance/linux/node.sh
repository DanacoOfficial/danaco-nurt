#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/linux/node.sh
# Responsibility:   Clean-machine acceptance of the Node.js host on Linux (C1-C18).
# Dependencies:     bash, coreutils, curl, python3, network access to the npm registry
# Author:           Danaco Official
# Version:          0.1.7, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Runs the scenarios C1 to C18 of the clean-machine criteria of the Node.js
# host (design W16, section 6.2) on a Debian 13 machine prepared by
# prepare.sh: node, npm and npx are links to nurt and Node.js is not
# installed. C15 needs cmd and is skipped.
#
# Usage:
#
#   tests/acceptance/linux/node.sh <results-dir>
#
# Environment (optional):
#
#   NURT_BASELINE_SIZE   size in bytes of the nurt executable of 0.1.5; C18
#                        is skipped when it is not set
#
# Exit code 0 means that no scenario failed.

set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=tests/acceptance/linux/lib.sh
. "$here/lib.sh"
acceptance_begin node "${1:?usage: node.sh <results-dir>}"
work="$ACCEPTANCE_WORK"

# C1: a script file.
printf 'console.log(process.version, process.argv.length)\n' > "$work/hello.js"
run_captured 60 node "$work/hello.js"
if [ "$CODE" -eq 0 ] && printf '%s' "$OUT" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+ 2$'; then
  pass C1 "$OUT"
else
  fail C1 "exit $CODE, output: $OUT $ERR"
fi

# C2: -e and -p.
run_captured 60 node -e "console.log(1+1)"
first="$CODE:$OUT"
run_captured 60 node -p "[1,2,3].map(x=>x*2).join()"
expect C2 "0:2|0:2,4,6" "$first|$CODE:$OUT" "-e and -p"

# C3: an ES module with a relative import and top-level await.
printf 'export const x = 42;\n' > "$work/lib.mjs"
printf "import fs from 'node:fs';\nimport {x} from './lib.mjs';\nconsole.log(typeof fs.readFileSync, await Promise.resolve(x));\n" > "$work/m.mjs"
run_captured 60 node "$work/m.mjs"
expect C3 "0:function 42" "$CODE:$OUT" "ESM"

# C4: the conditions import and require of the exports of a package.
mkdir -p "$work/c4/node_modules/pkg"
printf '{"name":"pkg","version":"1.0.0","exports":{".":{"import":"./esm.mjs","require":"./cjs.cjs"}}}\n' > "$work/c4/node_modules/pkg/package.json"
printf "export default 'esm';\n" > "$work/c4/node_modules/pkg/esm.mjs"
printf "module.exports = 'cjs';\n" > "$work/c4/node_modules/pkg/cjs.cjs"
printf "console.log(require('pkg'));\n" > "$work/c4/r.cjs"
printf "import v from 'pkg';\nconsole.log(v);\n" > "$work/c4/i.mjs"
run_captured 60 node "$work/c4/r.cjs"
required="$CODE:$OUT"
run_captured 60 node "$work/c4/i.mjs"
expect C4 "0:cjs|0:esm" "$required|$CODE:$OUT" "exports conditions"

# C5: exit codes and the error on standard error.
run_captured 60 node -e "process.exit(7)"
first="$CODE"
run_captured 60 node -e "throw new Error('x')"
if [ "$first" -eq 7 ] && [ "$CODE" -eq 1 ] && printf '%s' "$ERR" | grep -q 'Error: x' && [ -z "$OUT" ]; then
  pass C5 "codes 7 and 1, error on standard error"
else
  fail C5 "codes $first and $CODE, stdout [$OUT], stderr [$ERR]"
fi

# C6: child_process.execSync through the shell.
run_captured 60 node -e "console.log(require('child_process').execSync('echo ok').toString().trim())"
expect C6 "0:ok" "$CODE:$OUT" "execSync"

# C7: an HTTP server answers curl.
port=18080
printf "require('http').createServer((q, s) => { s.end('hello from nurt'); setTimeout(() => process.exit(0), 50); }).listen(%s, '127.0.0.1');\n" "$port" > "$work/server.js"
node "$work/server.js" > "$work/server.log" 2>&1 &
server=$!
answer=""
for _ in $(seq 1 50); do
  answer="$(curl -fsS "http://127.0.0.1:$port/" 2> /dev/null)" && break
  sleep 0.2
done
wait "$server"
expect C7 "hello from nurt:0" "$answer:$?" "http.createServer and curl"

# C8: npm install of a package of the registry.
mkdir -p "$work/proj"
printf '{"name":"proj","version":"1.0.0","scripts":{"build":"echo a && echo b"}}\n' > "$work/proj/package.json"
run_captured 600 sh -c "cd '$work/proj' && npm install express && node -e \"require('express'); console.log('loaded')\""
if [ "$CODE" -eq 0 ] && [ -f "$work/proj/package-lock.json" ] && printf '%s' "$OUT" | grep -q loaded; then
  pass C8 "express installed, package-lock.json written"
else
  fail C8 "exit $CODE: $(printf '%s' "$OUT$ERR" | tail -c 300)"
fi

# C9: npm ci from the lockfile.
rm -rf "$work/proj/node_modules"
run_captured 600 sh -c "cd '$work/proj' && npm ci"
if [ "$CODE" -eq 0 ] && [ -f "$work/proj/node_modules/express/package.json" ]; then
  pass C9 "node_modules restored from package-lock.json"
else
  fail C9 "exit $CODE: $(printf '%s' "$OUT$ERR" | tail -c 300)"
fi

# C10: npm run of a script with &&.
run_captured 120 sh -c "cd '$work/proj' && npm run --silent build"
expect C10 "0|a|b" "$CODE|$(printf '%s' "$OUT" | paste -sd '|')" "npm run build"

# C11: npx of a package written in JavaScript.
run_captured 600 sh -c "cd '$work' && npx --yes cowsay hello"
if [ "$CODE" -eq 0 ] && printf '%s' "$OUT" | grep -q '< hello >'; then
  pass C11 "cowsay printed the message"
else
  fail C11 "exit $CODE: $(printf '%s' "$OUT$ERR" | tail -c 300)"
fi

# C12: tools of a model project.
mkdir -p "$work/tools/src"
printf '{"name":"tools","version":"1.0.0","type":"module"}\n' > "$work/tools/package.json"
printf 'const a = 1;\nexport default a;\n' > "$work/tools/x.js"
printf 'export default [{ files: ["**/*.js"], rules: { "no-unused-vars": "error" } }];\n' > "$work/tools/eslint.config.js"
printf '<!doctype html><script type="module" src="/src/main.js"></script>\n' > "$work/tools/index.html"
printf 'document.body.textContent = "built";\n' > "$work/tools/src/main.js"
run_captured 900 sh -c "cd '$work/tools' && npm install --no-audit --no-fund prettier eslint typescript vite"
if [ "$CODE" -ne 0 ]; then
  fail C12 "npm install of the tools failed, exit $CODE: $(printf '%s' "$OUT$ERR" | tail -c 300)"
else
  report=""
  status=PASS
  for tool in "prettier --check x.js" "eslint x.js" "tsc --version" "vite build"; do
    start="$(date +%s%N)"
    run_captured 900 sh -c "cd '$work/tools' && npx --no-install $tool"
    elapsed=$((($(date +%s%N) - start) / 1000000))
    report="$report ${tool%% *}=$CODE/${elapsed}ms"
    [ "$CODE" -eq 0 ] || status=FAIL
  done
  if [ -f "$work/tools/dist/index.html" ]; then
    report="$report dist=yes"
  else
    report="$report dist=no"
    status=FAIL
  fi
  record C12 "$status" "exit/time:$report; the time of Node is not measured on a machine without Node"
fi

# C13: no Node.js on the machine.
node_target="$(readlink -f "$(command -v node)")"
nurt_target="$(readlink -f "$(command -v nurt)")"
if ldd "$node_target" 2> /dev/null | grep -Eq 'libnode|libv8'; then
  linked=linked
else
  linked=absent
fi
expect C13 "$nurt_target absent" "$node_target $linked" "node is nurt, no libnode or libv8"

# C14: callers of node.
printf '#!/usr/bin/env node\nconsole.log("shebang", process.argv.length)\nprocess.exit(3)\n' > "$work/tool.js"
chmod +x "$work/tool.js"
run_captured 60 "$work/tool.js" a
shebang="$CODE:$OUT"
run_captured 60 python3 -c "import subprocess,sys; sys.exit(subprocess.run(['node','-e','process.exit(6)']).returncode)"
expect C14 "3:shebang 3|6" "$shebang|$CODE" "shebang and Python subprocess; husky and lint-staged are not run"

# C15: npm.cmd through cmd.
skip C15 "cmd /c npm runs on Windows only"

# C16: undo of npm install.
cp "$work/proj/package.json" "$work/package.json.before"
run_captured 600 sh -c "cd '$work/proj' && npm install lodash"
installed="$CODE"
run_captured 120 sh -c "cd '$work/proj' && nurt undo"
undo="$CODE"
if [ -e "$work/proj/node_modules/lodash" ]; then
  lodash=present
else
  lodash=removed
fi
if cmp -s "$work/proj/package.json" "$work/package.json.before"; then
  manifest=restored
else
  manifest=changed
fi
expect C16 "0 0 removed restored" "$installed $undo $lodash $manifest" "npm install lodash then nurt undo; undo output: $(printf '%s' "$OUT$ERR" | tail -c 200)"

# C17: start time.
median="$(median_ms 50 node -e 1)"
if [ "$median" -le 15 ]; then
  pass C17 "median ${median} ms of 50 runs (limit 15 ms)"
else
  fail C17 "median ${median} ms of 50 runs (limit 15 ms)"
fi

# C18: size of the executable.
size="$(stat -c %s "$nurt_target")"
if [ -z "${NURT_BASELINE_SIZE:-}" ]; then
  skip C18 "nurt is $size bytes; NURT_BASELINE_SIZE (0.1.5) is not set"
else
  growth=$((size - NURT_BASELINE_SIZE))
  if [ "$growth" -le $((12 * 1024 * 1024)) ]; then
    pass C18 "nurt is $size bytes, $growth bytes more than 0.1.5 (limit 12 MiB)"
  else
    fail C18 "nurt is $size bytes, $growth bytes more than 0.1.5 (limit 12 MiB)"
  fi
fi

acceptance_end

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
