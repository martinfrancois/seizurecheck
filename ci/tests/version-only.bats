#!/usr/bin/env bats
# Tests of ci/version-only.sh on small repositories, with a stand-in for ci/passed-run.sh, which has
# tests of its own.

bats_require_minimum_version 1.5.0

setup() {
  repository="$BATS_TEST_TMPDIR/repository"
  mkdir -p "$repository/ci" "$repository/crates/core"
  cp "$BATS_TEST_DIRNAME/../version-only.sh" "$repository/ci/"
  cd "$repository" || return
  passed_run 0
  git init -q -b main
  git config user.name test
  git config user.email test@example.com
  git config commit.gpgsign false
  echo '{".":"0.4.0"}' >.release-please-manifest.json
  echo '# Changelog' >CHANGELOG.md
  echo 'fn main() {}' >main.rs
  printf '[workspace.package]\nversion = "0.4.0" # x-release-please-version\n' >Cargo.toml
  printf '[dependencies]\ncore = { version = "=0.4.0", path = "../core" } # x-release-please-version\nother = "0.4.0"\n' \
    >crates/core/Cargo.toml
  printf '[[package]]\nname = "core"\nversion = "0.4.0"\n\n[[package]]\nname = "other"\nversion = "0.4.0"\nsource = "registry"\n' \
    >Cargo.lock
  git add .
  git commit -q -m base
  base="$(git rev-parse HEAD)"
}

# passed_run <status>: whether a run passed the tree below the release.
passed_run() {
  # shellcheck disable=SC2016 # The stand-in expands its own arguments.
  printf '#!/usr/bin/env bash\n[ "$1" = "$2" ] || exit 64\nexit %s\n' "$1" >ci/passed-run.sh
  chmod +x ci/passed-run.sh
}

# What release-please changes.
release() {
  echo '{".":"0.5.0"}' >.release-please-manifest.json
  printf '# Changelog\n\n## 0.5.0\n' >CHANGELOG.md
  sed -i '/x-release-please-version/s/0\.4\.0/0.5.0/' Cargo.toml crates/core/Cargo.toml
  sed -i '3s/0\.4\.0/0.5.0/' Cargo.lock
}

check() {
  git add -A
  git commit -q --allow-empty -m head
  run --separate-stderr bash ci/version-only.sh "$base" HEAD
}

@test "a release that changes only versions and the changelog needs no part" {
  release
  check
  [ "$status" -eq 0 ]
  [[ $output == *"0.4.0 to 0.5.0"* ]]
}

@test "a release on a tree that no run passed runs every part" {
  release
  check
  passed_run 1
  run --separate-stderr bash ci/version-only.sh "$base" HEAD
  [ "$status" -ne 0 ]
  [[ $stderr == *"No run passed"* ]]
}

@test "a release with a change of code runs every part and names the file" {
  release
  echo '// changed' >>main.rs
  check
  [ "$status" -ne 0 ]
  [[ $stderr == *"main.rs"* ]]
}

@test "a release that adds a file runs every part" {
  release
  mkdir crates/new
  touch crates/new/Cargo.toml
  check
  [ "$status" -ne 0 ]
  [[ $stderr == *"crates/new/Cargo.toml"* ]]
}

@test "a release that makes a file executable runs every part" {
  release
  chmod +x Cargo.toml
  check
  [ "$status" -ne 0 ]
}

@test "a new version of another package in the lockfile runs every part" {
  release
  sed -i '7s/0\.4\.0/0.5.0/' Cargo.lock
  check
  [ "$status" -ne 0 ]
  [[ $stderr == *"Cargo.lock:7"* ]]
}

@test "a new version of a dependency without the release marker runs every part" {
  release
  sed -i '3s/0\.4\.0/0.5.0/' crates/core/Cargo.toml
  check
  [ "$status" -ne 0 ]
  [[ $stderr == *"crates/core/Cargo.toml:3"* ]]
}

@test "another change on a line that holds the release marker runs every part" {
  release
  sed -i 's/path = "..\/core"/path = "..\/evil"/' crates/core/Cargo.toml
  check
  [ "$status" -ne 0 ]
}

@test "a line added to a manifest runs every part" {
  release
  echo 'extra = "1"' >>crates/core/Cargo.toml
  check
  [ "$status" -ne 0 ]
}

@test "a lockfile that keeps the old version runs every part" {
  release
  git checkout -q -- Cargo.lock
  check
  [ "$status" -ne 0 ]
  [[ $stderr == *"Cargo.lock:3"* ]]
}

@test "a package that keeps the old version runs every part" {
  release
  git checkout -q -- crates/core/Cargo.toml
  check
  [ "$status" -ne 0 ]
  [[ $stderr == *"crates/core/Cargo.toml:2"* ]]
}

@test "a changelog without a new version runs every part" {
  echo more >>CHANGELOG.md
  check
  [ "$status" -ne 0 ]
}

@test "a base that is missing runs every part" {
  release
  check
  run --separate-stderr bash ci/version-only.sh 0000000000000000000000000000000000000000 HEAD
  [ "$status" -ne 0 ]
}
