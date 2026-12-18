#!/usr/bin/env bats
# Tests of ci/passed-run.sh against a stand-in for `gh api` that answers each endpoint from a JSON
# file the test writes and applies `--jq` with jq, as gh does.

bats_require_minimum_version 1.5.0

gh() {
  local endpoint='' program='.'
  [ "$1" = api ] || return 1
  shift
  while [ $# -gt 0 ]; do
    case $1 in
      --jq)
        program=$2
        shift 2
        ;;
      --paginate) shift ;;
      *)
        endpoint=$1
        shift
        ;;
    esac
  done
  local file="$GH_FAKE_API/${endpoint//[\/?&=.]/_}.json"
  if [ ! -f "$file" ]; then
    echo "gh: Not Found (HTTP 404): $endpoint" >&2
    return 1
  fi
  jq -r "$program" "$file"
}

setup() {
  script="$BATS_TEST_DIRNAME/../passed-run.sh"
  export -f gh
  export GITHUB_REPOSITORY=example/repository
  export GH_FAKE_API="$BATS_TEST_TMPDIR/api"
  mkdir -p "$GH_FAKE_API"
  answer compare/before...pushed '{"files": [{"filename": "crates/seizurecheck-core/src/lib.rs"}]}'
  commit pushed tree-a
  commit head-a tree-a
  commit head-b tree-b
}

# answer <endpoint below repos/example/repository/> <JSON>
answer() {
  local endpoint="repos/$GITHUB_REPOSITORY/$1"
  printf '%s\n' "$2" >"$GH_FAKE_API/${endpoint//[\/?&=.]/_}.json"
}

# commit <sha> <tree>
commit() {
  answer "git/commits/$1" "{\"tree\": {\"sha\": \"$2\"}}"
}

# recorded <os> <tree> <run>...: the runs that hold the artifact passed-<os>-<tree>.
recorded() {
  local os=$1 tree=$2 artifacts='' run
  shift 2
  for run in "$@"; do
    artifacts+="${artifacts:+,}{\"expired\": false, \"workflow_run\": {\"id\": $run}}"
  done
  answer "actions/artifacts?name=passed-$os-$tree&per_page=100" "{\"artifacts\": [$artifacts]}"
}

# a_run <run> <head> <workflow path> <conclusion of Check on ubuntu, macOS, Windows>
a_run() {
  answer "actions/runs/$1" "{\"path\": \"$3\", \"head_sha\": \"$2\"}"
  answer "actions/runs/$1/jobs?filter=latest&per_page=100" "{\"jobs\": [
    {\"name\": \"Part 0 on macos-15\", \"conclusion\": \"success\"},
    {\"name\": \"Check on ubuntu-24.04\", \"conclusion\": \"$4\"},
    {\"name\": \"Check on macos-15\", \"conclusion\": \"$5\"},
    {\"name\": \"Check on windows-2025\", \"conclusion\": \"$6\"}]}"
}

every_platform_recorded() {
  local os
  for os in ubuntu-24.04 macos-15 windows-2025; do
    recorded "$os" tree-a "$@"
  done
}

@test "a push reuses the run that passed every platform on its tree" {
  every_platform_recorded 7
  a_run 7 head-a .github/workflows/ci.yml success success success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -eq 0 ]
  [ "$output" = 7 ]
}

@test "a push that changes what the dependency cache depends on runs every check" {
  every_platform_recorded 7
  a_run 7 head-a .github/workflows/ci.yml success success success
  for changed in Cargo.lock crates/seizurecheck-decode/fuzz/Cargo.lock \
    crates/seizurecheck-cli/Cargo.toml rust-toolchain.toml \
    crates/seizurecheck-decode/fuzz/rust-toolchain.toml .cargo/config.toml \
    crates/seizurecheck-decode/ffmpeg-pin.toml xtask/src/ffmpeg.rs xtask/src/main.rs \
    .github/workflows/ci.yml; do
    answer compare/before...pushed "{\"files\": [{\"filename\": \"README.md\"}, {\"filename\": \"$changed\"}]}"
    run --separate-stderr bash "$script" pushed before
    [ "$status" -ne 0 ]
    [ "$output" = "" ]
    [[ $stderr == *"dependency cache"*"$changed"* ]]
  done
}

@test "a push that renames a file the dependency cache depends on runs every check" {
  every_platform_recorded 7
  a_run 7 head-a .github/workflows/ci.yml success success success
  answer compare/before...pushed \
    '{"files": [{"filename": "xtask/src/download.rs", "previous_filename": "xtask/src/ffmpeg.rs"}]}'
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
  [[ $stderr == *"xtask/src/ffmpeg.rs"* ]]
}

@test "a push that changes 300 files or more runs every check" {
  every_platform_recorded 7
  a_run 7 head-a .github/workflows/ci.yml success success success
  answer compare/before...pushed "$(jq -n '{files: [range(300) | {filename: "docs/\(.).md"}]}')"
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
}

@test "a run that recorded the tree under another head commit does not count" {
  every_platform_recorded 7
  a_run 7 head-b .github/workflows/ci.yml success success success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
  [[ $stderr == *"Run 7 has head head-b, whose tree differs."* ]]
}

@test "a run whose latest check of one platform failed does not count, a later one does" {
  every_platform_recorded 7 9
  a_run 7 head-a .github/workflows/ci.yml success success success
  a_run 9 head-a .github/workflows/ci.yml success failure success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -eq 0 ]
  [ "$output" = 7 ]
  [[ $stderr == *"Run 9: Check on macos-15 is failure."* ]]
}

@test "a tree that one platform did not record runs every check" {
  recorded ubuntu-24.04 tree-a 7
  recorded macos-15 tree-a 7
  recorded windows-2025 tree-a
  a_run 7 head-a .github/workflows/ci.yml success success success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
  [[ $stderr == *"No run recorded a pass of this tree on windows-2025."* ]]
}

@test "the three platforms must have passed in the same run" {
  recorded ubuntu-24.04 tree-a 7
  recorded macos-15 tree-a 8
  recorded windows-2025 tree-a 7 8
  a_run 7 head-a .github/workflows/ci.yml success failure success
  a_run 8 head-a .github/workflows/ci.yml failure success success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
}

@test "a run of another workflow does not count" {
  every_platform_recorded 7
  a_run 7 head-a .github/workflows/benchmark.yml success success success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
}

@test "a failing call to GitHub runs every check" {
  every_platform_recorded 7
  rm "$GH_FAKE_API"/*compare*
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
  [[ $stderr == *"Not Found"* ]]
}

@test "a failing call about one run runs every check, though another run would count" {
  every_platform_recorded 7 9
  a_run 7 head-a .github/workflows/ci.yml success success success
  a_run 9 head-c .github/workflows/ci.yml success success success
  run --separate-stderr bash "$script" pushed before
  [ "$status" -ne 0 ]
  [ "$output" = "" ]
  [[ $stderr == *"Not Found"*"git/commits/head-c"* ]]
}
