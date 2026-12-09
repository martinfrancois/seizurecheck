#!/bin/sh
# Installs seizurecheck {version} on Linux or macOS for the user who runs it, with no
# administrator rights:
#
#   curl --proto '=https' --tlsv1.2 -LsSf https://github.com/{repository}/releases/latest/download/install.sh | sh
#
# It downloads the release archive of this machine and checksums.txt, refuses the archive unless
# its SHA-256 matches, checks the build provenance attestation with the GitHub CLI when `gh` is
# installed, unpacks the archive into ~/.local/share/seizurecheck, with the licence files the
# program needs beside it, and links the program into ~/.local/bin. When ~/.local/bin is not on
# PATH, it adds one line to the start file of zsh or bash, unless SEIZURECHECK_NO_MODIFY_PATH is
# set to a value; for another shell it says what to add. Running it again installs the release it
# belongs to over the one that is there.
#
# `cargo xtask installers` fills in the version, the repository and the download address, and
# the release workflow publishes the result with each release. The reasons are in
# docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md
set -eu

VERSION='{version}'
DOWNLOAD='{download}'
REPOSITORY='{repository}'

say() {
  printf 'seizurecheck installer: %s\n' "$*"
}

fail() {
  printf 'seizurecheck installer: %s\n' "$*" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || fail "it needs $1, which is not installed"
}

# The Rust target of the release archive that runs on this machine.
target() {
  os=$(uname -s)
  machine=$(uname -m)
  case "$os" in
    Linux) system=unknown-linux-musl ;;
    Darwin)
      system=apple-darwin
      # A shell that runs under Rosetta sees x86_64 on Apple silicon; the ARM64 program is the
      # one to install there.
      if [ "$machine" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
        machine=arm64
      fi
      ;;
    *) fail "the release has programs for Linux, macOS and Windows, not for $os. On Windows, use install.ps1" ;;
  esac
  case "$machine" in
    x86_64 | amd64) architecture=x86_64 ;;
    aarch64 | arm64) architecture=aarch64 ;;
    *) fail "the release has programs for x86-64 and ARM64, not for $machine" ;;
  esac
  printf '%s-%s\n' "$architecture" "$system"
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "it needs sha256sum or shasum to check the download, and neither is installed"
  fi
}

download() {
  curl --fail --silent --show-error --location --proto-redir '=https' --tlsv1.2 \
    --output "$2" "$DOWNLOAD/$1" || fail "could not download $DOWNLOAD/$1"
}

# The start file of the user's shell that sets PATH, or nothing for a shell other than zsh and
# bash.
start_file() {
  case "${SHELL:-}" in
    */zsh) printf '%s\n' "${ZDOTDIR:-$HOME}/.zshrc" ;;
    */bash)
      if [ "$(uname -s)" = Darwin ]; then
        # macOS opens every terminal window as a login shell, which reads the first of these
        # that exists. A new .bash_profile would hide an existing .profile.
        for file in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
          if [ -f "$file" ]; then
            printf '%s\n' "$file"
            return
          fi
        done
        printf '%s\n' "$HOME/.bash_profile"
      else
        printf '%s\n' "$HOME/.bashrc"
      fi
      ;;
    *) ;;
  esac
}

# The SHA-256 that checksums.txt in $1 gives for the file named $2, compared as text so that a
# dot in the name matches only a dot.
listed_sha256() {
  prefix="SHA256 ($2) = "
  while IFS= read -r line; do
    case "$line" in
      "$prefix"*)
        digest=${line#"$prefix"}
        case "$digest" in
          *[!0-9a-f]*) ;;
          *) [ "${#digest}" -eq 64 ] && printf '%s\n' "$digest" && return ;;
        esac
        ;;
      *) ;;
    esac
  done <"$1"
  return 0
}

main() {
  need curl
  need tar
  need uname
  need mktemp

  target=$(target)
  top="seizurecheck-$VERSION-$target"
  archive="$top.tar.gz"
  data="${XDG_DATA_HOME:-$HOME/.local/share}/seizurecheck"
  bin="$HOME/.local/bin"
  link="$bin/seizurecheck"
  mark=.seizurecheck-installer
  temporary=$(mktemp -d)
  stage=
  linkdir=
  cleanup() {
    rm -rf "${temporary:?}"
    if [ -n "$linkdir" ]; then rm -rf "$linkdir"; fi
    if [ -n "$stage" ] && [ "$(readlink "$link" 2>/dev/null || true)" != "$stage/seizurecheck" ]; then
      rm -rf "$stage"
    fi
  }
  trap cleanup EXIT

  say "downloading $archive"
  download "$archive" "$temporary/$archive"
  download checksums.txt "$temporary/checksums.txt"

  expected=$(listed_sha256 "$temporary/checksums.txt" "$archive")
  [ -n "$expected" ] || fail "checksums.txt has no SHA-256 line for $archive. Nothing was installed"
  actual=$(sha256 "$temporary/$archive")
  [ "$actual" = "$expected" ] ||
    fail "the SHA-256 of $archive is $actual, but checksums.txt gives $expected. Nothing was installed"
  say "the SHA-256 matches checksums.txt"

  # An older gh has no attestation command. With the release's own attestation file, gh needs no
  # account; it fetches Sigstore's keys.
  if command -v gh >/dev/null 2>&1 && gh attestation verify --help >/dev/null 2>&1; then
    download provenance.sigstore.json "$temporary/provenance.sigstore.json"
    gh attestation verify "$temporary/$archive" --repo "$REPOSITORY" \
      --bundle "$temporary/provenance.sigstore.json" >/dev/null ||
      fail "gh attestation verify did not confirm that $archive was built by $REPOSITORY. Nothing was installed"
    say "gh confirmed that $REPOSITORY built the archive"
  else
    say "the build provenance was not checked: that needs the GitHub CLI (gh) with its attestation command"
  fi

  # The link itself identifies the previous installation. A name alone never identifies a
  # program or directory as ours. In particular, a broken link may belong to the user.
  earlier=
  if [ -e "$link" ] || [ -L "$link" ]; then
    { [ -L "$link" ] && [ ! -d "$link" ]; } || fail "$link is already in use. Move it before installing"
    destination=$(readlink "$link")
    earlier=${destination%/seizurecheck}
    case "$earlier" in
      "$data"/seizurecheck-*) ;;
      *) fail "$link points outside an installation made by this script. Move it before installing" ;;
    esac
    leaf=${earlier#"$data"/}
    case "$leaf" in
      */*) fail "$link points outside an installation made by this script. Move it before installing" ;;
    esac
    if [ "$earlier/seizurecheck" != "$destination" ] || [ -L "$earlier" ] ||
      [ ! -f "$earlier/$mark" ] || [ -L "$earlier/$mark" ] ||
      ! IFS= read -r installer <"$earlier/$mark" || [ "$installer" != 'seizurecheck install.sh' ]; then
      fail "$link points outside an installation made by this script. Move it before installing"
    fi
  fi

  mkdir -p "$data" "$bin"
  # A fresh directory for each install leaves the old program in place even if extraction or
  # publication fails. The single rename below changes which complete release the command runs.
  stage=$(mktemp -d "$data/$top.XXXXXXXX")
  tar -xzf "$temporary/$archive" -C "$stage" --strip-components 1 "$top"
  [ -x "$stage/seizurecheck" ] || fail "$archive holds no program at $top/seizurecheck"
  (cd "$stage" && find . -print) >"$temporary/files"
  { printf '%s\n' 'seizurecheck install.sh'; LC_ALL=C sort "$temporary/files"; } >"$stage/$mark"

  if [ -n "$earlier" ]; then
    linkdir=$(mktemp -d "$bin/.seizurecheck.XXXXXXXX")
    ln -s "$stage/seizurecheck" "$linkdir/seizurecheck"
    mv -f "$linkdir/seizurecheck" "$link" || fail "could not move the program into $bin"
  else
    ln -s "$stage/seizurecheck" "$link" || fail "could not create $link"
  fi
  stage=
  # If the user added files beside the old program, keep that directory intact.
  if [ -n "$earlier" ] && [ -d "$earlier" ]; then
    if (cd "$earlier" && find . ! -path "./$mark" -print) >"$temporary/files" &&
      { printf '%s\n' 'seizurecheck install.sh'; LC_ALL=C sort "$temporary/files"; } >"$temporary/inventory" &&
      cmp -s "$temporary/inventory" "$earlier/$mark"; then
      rm -rf "${earlier:?}"
    else
      say "kept $earlier because its files have changed"
    fi
  fi
  say "installed seizurecheck $VERSION as $bin/seizurecheck"

  case ":$PATH:" in
    *":$bin:"*)
      say "run it with: seizurecheck my-video.mp4"
      return
      ;;
    *) ;;
  esac
  file=$(start_file)
  if [ -n "${SEIZURECHECK_NO_MODIFY_PATH:-}" ] || [ -z "$file" ]; then
    say "$bin is not on PATH. Add it, or run the program as: \"$bin/seizurecheck\" my-video.mp4"
    return
  fi
  # The line goes into the file as written, for the shell to expand when it starts.
  # shellcheck disable=SC2016
  line='export PATH="$HOME/.local/bin:$PATH"'
  if ! grep -qxF "$line" "$file" 2>/dev/null; then
    printf '\n# Added by the seizurecheck installer\n%s\n' "$line" >>"$file"
    say "added $bin to PATH in $file"
  fi
  say "open a new terminal window, then run: seizurecheck my-video.mp4"
  say "or, in this window: \"$bin/seizurecheck\" my-video.mp4"
}

main "$@"
