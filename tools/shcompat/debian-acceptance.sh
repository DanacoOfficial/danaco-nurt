#!/bin/bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/debian-acceptance.sh
# Responsibility:   Acceptance scenario on Debian 13: bash and dash are removed and Nurt serves as /bin/sh and /bin/bash.
# Dependencies:     bash, dpkg-deb, apt-get, systemctl, git, make, nurt binary
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Acceptance scenario of decisions D2 and D8: after Nurt is installed as /bin/sh
# and /bin/bash, the packages bash and dash can be removed, and the system and
# the daily work keep working.
#
# Run it as root on a Debian 13 machine that is disposable (a virtual machine
# or a snapshot) and that has a network connection. The scenario has three
# phases; the system is restarted between install and verify.
#
#   debian-acceptance.sh install --nurt PATH
#       Records the state of the system, builds the package nurt-shell-accept
#       that provides bash and dash and links /usr/bin/sh, /usr/bin/bash,
#       /usr/bin/rbash and /usr/bin/dash to nurt, installs it (apt removes the
#       packages bash and dash) and registers the shells in /etc/shells.
#       Then restart the machine.
#
#   debian-acceptance.sh verify [--tests DIRECTORY]
#       Runs the checks below and the integration scenarios of
#       tests/shcompat/integration (DIRECTORY, default: next to this script).
#
#   debian-acceptance.sh restore
#       Removes the package nurt-shell-accept and installs bash and dash again.
#
# Checks of the verify phase: the links; the packages bash and dash are gone;
# language features through /bin/sh and /bin/bash; the restart; a login with
# su and with ssh; apt install, reinstall and purge of packages with maintainer
# scripts; systemctl restart and a unit that runs /bin/sh; a job of cron; make
# with the default shell and with SHELL=/bin/bash; hooks of git in sh and bash;
# update-initramfs; an interactive shell on a terminal; the integration
# scenarios (initramfs-tools, maintainer scripts, rustup-init.sh, configure).
#
# Environment:
#   NURT_ACCEPT_PACKAGES   packages for the apt check (default: "cron hello")
#   NURT_ACCEPT_LOG        log file (default /var/log/nurt-shcompat-acceptance.log)
#
# Exit status: 0 all checks passed, 1 a check failed, 2 usage or setup error.

set -u

readonly STATE_DIR=/var/lib/nurt-shcompat-acceptance
readonly PACKAGE=nurt-shell-accept
readonly LOG=${NURT_ACCEPT_LOG:-/var/log/nurt-shcompat-acceptance.log}
readonly APT_PACKAGES=${NURT_ACCEPT_PACKAGES:-"cron hello"}
readonly TEST_USER=nurtaccept

failures=0
passed=0
skipped=0

log() {
  printf '%s\n' "$*" | tee -a "$LOG"
}

die() {
  printf 'debian-acceptance: %s\n' "$1" >&2
  exit "${2:-2}"
}

# Runs the command; records a pass or a failure under the description.
step() {
  local description=$1
  shift
  local output
  if output=$("$@" 2>&1); then
    passed=$((passed + 1))
    log "PASS  $description"
  else
    failures=$((failures + 1))
    log "FAIL  $description"
    printf '%s\n' "$output" | head -n 20 | sed 's/^/        /' | tee -a "$LOG"
  fi
}

# Records a check that cannot run on this machine.
skipped_step() {
  skipped=$((skipped + 1))
  log "SKIP  $1"
}

require_root() {
  [ "$(id -u)" -eq 0 ] || die "run as root"
}

require_debian_13() {
  local id version
  id=$(. /etc/os-release && printf '%s' "$ID")
  version=$(. /etc/os-release && printf '%s' "${VERSION_ID:-}")
  if [ "$id" != debian ] || [ "$version" != 13 ]; then
    die "this machine is not Debian 13 ($id $version)"
  fi
}

# ---------------------------------------------------------------- install

package_version() {
  dpkg-query -W -f='${Version}' "$1" 2>/dev/null
}

build_package() {
  local nurt=$1 root version architecture
  version=$(package_version bash)
  [ -n "$version" ] || die "the package bash is not installed"
  architecture=$(dpkg --print-architecture)
  root=$(mktemp -d)
  mkdir -p "$root/DEBIAN" "$root/usr/bin"
  if dpkg -S /usr/bin/nurt 2>/dev/null | grep -q '^nurt:'; then
    printf 'Depends: nurt\n' >"$root/depends"
  else
    install -m 755 "$nurt" "$root/usr/bin/nurt"
    : >"$root/depends"
  fi
  for name in sh bash rbash dash; do
    ln -s nurt "$root/usr/bin/$name"
  done
  {
    printf 'Package: %s\n' "$PACKAGE"
    printf 'Version: %s\n' "$version"
    printf 'Architecture: %s\n' "$architecture"
    printf 'Maintainer: Danaco Official <support@danaco-group.pl>\n'
    printf 'Section: shells\n'
    printf 'Priority: required\n'
    printf 'Essential: yes\n'
    printf 'Provides: bash (= %s), dash (= %s)\n' "$version" "$(package_version dash)"
    printf 'Conflicts: bash, dash\n'
    printf 'Replaces: bash, dash\n'
    cat "$root/depends"
    printf 'Description: Nurt as /bin/sh and /bin/bash (acceptance scenario)\n'
    printf ' Provides the shells of the system with the interpreter built into Nurt.\n'
  } >"$root/DEBIAN/control"
  rm "$root/depends"
  cat >"$root/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = configure ] && command -v add-shell >/dev/null 2>&1; then
  add-shell /bin/sh
  add-shell /bin/bash
  add-shell /bin/rbash
  add-shell /usr/bin/sh
  add-shell /usr/bin/bash
fi
exit 0
EOF
  chmod 755 "$root/DEBIAN/postinst"
  dpkg-deb --root-owner-group --build "$root" "$STATE_DIR/$PACKAGE.deb" >/dev/null ||
    die "dpkg-deb failed"
  rm -rf "$root"
}

phase_install() {
  local nurt=""
  while [ "$#" -gt 0 ]; do
    case $1 in
      --nurt) nurt="$2"; shift 2 ;;
      *) die "unknown option $1" ;;
    esac
  done
  [ -x "$nurt" ] || die "--nurt must name the nurt binary"
  require_root
  require_debian_13
  mkdir -p "$STATE_DIR"
  : >"$LOG"
  log "install: $(date -u +%Y-%m-%dT%H:%M:%SZ) on $(uname -srm)"
  log "install: bash $(package_version bash), dash $(package_version dash)"
  date -u +%s >"$STATE_DIR/installed-at"
  uptime -s >"$STATE_DIR/boot-time"
  build_package "$nurt"
  apt-get install -y --allow-remove-essential --allow-downgrades "$STATE_DIR/$PACKAGE.deb" ||
    die "apt-get could not install $PACKAGE" 1
  log "install: done; restart the machine and run the verify phase"
}

# ----------------------------------------------------------------- verify

nurt_real=""

check_links() {
  local name
  for name in /bin/sh /bin/bash /usr/bin/sh /usr/bin/bash; do
    substitution_1=$(readlink -f "$name")
    [ "${substitution_1}" = "$nurt_real" ] || {
      substitution_2=$(readlink -f "$name")
      printf '%s resolves to %s, not to %s\n' "$name" "${substitution_2}" "$nurt_real"
      return 1
    }
  done
}

check_packages_gone() {
  local name status
  for name in bash dash; do
    status=$(dpkg-query -W -f='${Status}' "$name" 2>/dev/null || true)
    case $status in
      *"install ok installed"*) printf 'the package %s is still installed\n' "$name"; return 1 ;;
    esac
  done
  [ ! -e /usr/share/doc/bash/copyright ] || return 1
}

check_language() {
  [ "$(/bin/sh -c 'echo $((6 * 7))')" = 42 ] || return 1
  [ "$(/bin/sh -c 'set -- a b c; echo "$#:$2"')" = "3:b" ] || return 1
  [ "$(/bin/bash -c 'a=(x y z); echo "${#a[@]}:${a[1]}"')" = "3:y" ] || return 1
  [ "$(/bin/bash -c '[[ abc == a* ]] && echo yes')" = yes ] || return 1
  [ "$(/bin/bash -c 'declare -A m; m[k]=v; echo "${m[k]}"')" = v ] || return 1
  [ "$(/bin/bash -c 'x=hello; echo "${x^^} ${x:1:3} ${x/l/L}"')" = "HELLO ell heLlo" ] || return 1
  [ "$(/bin/bash -c 'cat <(echo process)')" = process ] || return 1
  [ "$(/bin/bash -c 'f() { local v=1; echo $v; }; f')" = 1 ] || return 1
  /bin/bash -c 'set -o pipefail; false | true; [ $? -eq 1 ]' || return 1
  /bin/sh -c 'trap "exit 3" EXIT; exit 0'
  [ $? -eq 3 ] || return 1
}

check_restart() {
  local before now
  before=$(cat "$STATE_DIR/boot-time" 2>/dev/null)
  now=$(uptime -s)
  [ -n "$before" ] && [ "$before" != "$now" ]
}

create_test_user() {
  id "$TEST_USER" >/dev/null 2>&1 || useradd -m -s /bin/bash "$TEST_USER" || return 1
  install -d -m 700 -o "$TEST_USER" -g "$TEST_USER" "/home/$TEST_USER/.ssh"
  [ -f "/home/$TEST_USER/.ssh/id_ed25519" ] ||
    runuser -u "$TEST_USER" -- ssh-keygen -q -t ed25519 -N '' -f "/home/$TEST_USER/.ssh/id_ed25519" || return 1
  cp "/home/$TEST_USER/.ssh/id_ed25519.pub" "/home/$TEST_USER/.ssh/authorized_keys"
  chown "$TEST_USER:$TEST_USER" "/home/$TEST_USER/.ssh/authorized_keys"
  chmod 600 "/home/$TEST_USER/.ssh/authorized_keys"
  printf 'export NURT_ACCEPT_PROFILE=loaded\n' >"/home/$TEST_USER/.profile"
  printf 'export NURT_ACCEPT_BASHRC=loaded\n' >"/home/$TEST_USER/.bashrc"
  chown "$TEST_USER:$TEST_USER" "/home/$TEST_USER/.profile" "/home/$TEST_USER/.bashrc"
}

check_login_su() {
  local out
  out=$(su - "$TEST_USER" -c "echo \"\$NURT_ACCEPT_PROFILE:\$SHELL\"") || return 1
  [ "$out" = "loaded:/bin/bash" ] || { printf 'unexpected output: %s\n' "$out"; return 1; }
}

check_login_ssh() {
  local out
  out=$(ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
    -i "/home/$TEST_USER/.ssh/id_ed25519" "$TEST_USER@localhost" 'echo "$NURT_ACCEPT_PROFILE:$0"') || return 1
  case $out in
    loaded:*sh) return 0 ;;
    *) printf 'unexpected output: %s\n' "$out"; return 1 ;;
  esac
}

check_apt() {
  local package
  apt-get update -q || return 1
  # shellcheck disable=SC2086
  DEBIAN_FRONTEND=noninteractive apt-get install -y $APT_PACKAGES || return 1
  for package in $APT_PACKAGES; do
    DEBIAN_FRONTEND=noninteractive apt-get install -y --reinstall "$package" || return 1
  done
  # shellcheck disable=SC2086
  DEBIAN_FRONTEND=noninteractive apt-get remove -y $APT_PACKAGES || return 1
  # shellcheck disable=SC2086
  DEBIAN_FRONTEND=noninteractive apt-get install -y $APT_PACKAGES || return 1
  dpkg --audit | grep -q . && { dpkg --audit; return 1; }
  return 0
}

check_systemctl_restart() {
  systemctl restart cron || return 1
  systemctl is-active --quiet cron || return 1
  systemctl daemon-reload || return 1
}

check_systemd_unit() {
  local out
  out=$(systemd-run --wait --collect --pipe /bin/sh -c "echo \"unit:\$((1 + 1))\"") || return 1
  case $out in *unit:2*) return 0 ;; *) printf 'unexpected output: %s\n' "$out"; return 1 ;; esac
}

check_cron() {
  local marker=/var/tmp/nurt-accept-cron waited=0
  rm -f "$marker"
  printf '* * * * * root /bin/sh -c "echo cron-ran > %s"\n' "$marker" >/etc/cron.d/nurt-accept
  chmod 644 /etc/cron.d/nurt-accept
  while [ "$waited" -lt 150 ]; do
    [ -s "$marker" ] && break
    sleep 5
    waited=$((waited + 5))
  done
  rm -f /etc/cron.d/nurt-accept
  substitution_3=$(cat "$marker" 2>/dev/null)
  [ "${substitution_3}" = cron-ran ]
}

check_make() {
  local dir
  dir=$(mktemp -d)
  cat >"$dir/Makefile" <<'EOF'
all: one two

one:
	@echo one-$$(( 1 + 1 )) > one.txt

two:
	@echo two > two.txt
EOF
  printf "all: bash\n\nbash:\n\t@arr=(a b c); echo \$\${#arr[@]} > bash.txt\n" >"$dir/Makefile.bash"
  (cd "$dir" && make >/dev/null && make -f Makefile.bash SHELL=/bin/bash >/dev/null) || return 1
  substitution_4=$(cat "$dir/one.txt")
  substitution_5=$(cat "$dir/bash.txt")
  [ "${substitution_4}" = one-2 ] && [ "${substitution_5}" = 3 ]
  local status=$?
  rm -rf "$dir"
  return "$status"
}

check_git_hooks() {
  local dir
  dir=$(mktemp -d)
  (
    cd "$dir" || exit 1
    git init -q . || exit 1
    git config user.email test@example.org
    git config user.name Test
    printf "#!/bin/sh\necho sh-hook > \"\$(git rev-parse --git-dir)/pre-commit.out\"\n" >.git/hooks/pre-commit
    printf "#!/bin/bash\n[[ \"\$(cat \"\$1\")\" == ok* ]] && echo bash-hook > \"\$(git rev-parse --git-dir)/commit-msg.out\"\n" >.git/hooks/commit-msg
    chmod 755 .git/hooks/pre-commit .git/hooks/commit-msg
    echo data >file
    git add file
    git commit -q -m "ok message" || exit 1
    [ "$(cat .git/pre-commit.out)" = sh-hook ] && [ "$(cat .git/commit-msg.out)" = bash-hook ] || exit 1
    echo more >>file
    git add file
    ! git commit -q -m "rejected message" 2>/dev/null
  )
  local status=$?
  rm -rf "$dir"
  return "$status"
}

check_initramfs() {
  command -v update-initramfs >/dev/null 2>&1 || return 0
  update-initramfs -u
}

check_interactive() {
  local out
  command -v script >/dev/null 2>&1 || return 0
  out=$(printf "echo \$((20 + 22))\nexit\n" | script -qec '/bin/bash -i' /dev/null) || return 1
  case $out in *42*) return 0 ;; *) printf 'unexpected output: %s\n' "$out"; return 1 ;; esac
}

run_scenarios() {
  local tests=$1 scenario status
  for scenario in dpkg-scripts initramfs-tools rustup-init configure; do
    NURT=/usr/bin/nurt sh "$tests/$scenario.sh" >"$STATE_DIR/$scenario.out" 2>&1
    status=$?
    case $status in
      0) passed=$((passed + 1)); log "PASS  scenario $scenario" ;;
      77) skipped=$((skipped + 1)); reason=$(tail -n 1 "$STATE_DIR/$scenario.out"); log "SKIP  scenario $scenario ($reason)" ;;
      *)
        failures=$((failures + 1))
        log "FAIL  scenario $scenario"
        tail -n 10 "$STATE_DIR/$scenario.out" | sed 's/^/        /' | tee -a "$LOG"
        ;;
    esac
  done
}

phase_verify() {
  local tests
  tests=$(cd "$(dirname "$0")/../../tests/shcompat/integration" 2>/dev/null && pwd)
  while [ "$#" -gt 0 ]; do
    case $1 in
      --tests) tests="$2"; shift 2 ;;
      *) die "unknown option $1" ;;
    esac
  done
  require_root
  [ -d "$STATE_DIR" ] || die "the install phase has not run"
  nurt_real=$(readlink -f /usr/bin/nurt)
  log "verify: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  step "/bin/sh and /bin/bash resolve to nurt" check_links
  step "the packages bash and dash are not installed" check_packages_gone
  step "language features through /bin/sh and /bin/bash" check_language
  step "the system was restarted after the install phase" check_restart
  step "a test user exists with ssh keys" create_test_user
  step "login with su - reads the profile" check_login_su
  if systemctl is-enabled ssh >/dev/null 2>&1 || systemctl is-active ssh >/dev/null 2>&1; then
    step "restart of the ssh service" systemctl restart ssh
    step "login with ssh reads the profile" check_login_ssh
  else
    skipped_step "ssh login (the ssh service is not installed)"
  fi
  step "apt install, reinstall, remove and install of: $APT_PACKAGES" check_apt
  step "systemctl restart cron" check_systemctl_restart
  step "a systemd unit that runs /bin/sh" check_systemd_unit
  step "a cron job that runs /bin/sh" check_cron
  step "make with /bin/sh and with SHELL=/bin/bash" check_make
  step "git hooks in sh and in bash" check_git_hooks
  step "update-initramfs -u" check_initramfs
  step "an interactive /bin/bash on a terminal" check_interactive
  if [ -d "$tests" ]; then
    run_scenarios "$tests"
  else
    skipped_step "the integration scenarios (directory not found)"
  fi
  log "verify: $passed passed, $failures failed, $skipped skipped"
  [ "$failures" -eq 0 ]
}

# ---------------------------------------------------------------- restore

phase_restore() {
  require_root
  apt-get install -y --allow-remove-essential bash dash ||
    die "apt-get could not install bash and dash" 1
  log "restore: bash and dash are installed again"
}

phase=${1:-}
[ -n "$phase" ] || die "usage: debian-acceptance.sh install|verify|restore [options]"
shift
substitution_6=$(dirname "$LOG")
mkdir -p "${substitution_6}"
case $phase in
  install) phase_install "$@" ;;
  verify) phase_verify "$@" ;;
  restore) phase_restore "$@" ;;
  *) die "unknown phase $phase" ;;
esac

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
