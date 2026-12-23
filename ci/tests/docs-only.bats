#!/usr/bin/env bats
# Tests of ci/docs-only.sh against a stand-in for `gh api` that answers the comparison with the
# JSON the test names and applies `--jq` with jq, as gh does.

bats_require_minimum_version 1.5.0

gh() {
  if [ "$1 $2 $3" != "api repos/example/repository/compare/base...head --jq" ]; then
    echo "unexpected gh call: gh $*" >&2
    return 1
  fi
  if [ -z "$COMPARED" ]; then
    echo "gh: Not Found (HTTP 404)" >&2
    return 1
  fi
  jq -r "$4" <<<"$COMPARED"
}

setup() {
  script="$BATS_TEST_DIRNAME/../docs-only.sh"
  export -f gh
  export GITHUB_REPOSITORY=example/repository COMPARED=''
}

# changed <file>...: what the comparison lists.
changed() {
  COMPARED="$(jq -n '{files: [$ARGS.positional[] | {filename: .}]}' --args "$@")"
}

@test "a change of Markdown files alone needs Linux only" {
  changed README.md docs/adr/0001-a-record.md openspec/specs/report/spec.md
  run --separate-stderr bash "$script" base head
  [ "$status" -eq 0 ]
}

@test "one other file among the Markdown files runs every platform and is named" {
  for other in crates/seizurecheck-core/src/lib.rs .github/workflows/ci.yml Cargo.lock \
    docs/reference-set/real-footage-results.toml docs/a.md.png md; do
    changed README.md "$other"
    run --separate-stderr bash "$script" base head
    [ "$status" -ne 0 ]
    [[ $stderr == *"$other"* ]]
  done
}

@test "a Markdown file whose name Windows may refuse runs every platform" {
  for other in docs/a:b.md docs/aux.md docs/Com1.notes.md nul/a.md 'docs/a?.md' docs/dir./a.md; do
    changed README.md "$other"
    run --separate-stderr bash "$script" base head
    [ "$status" -ne 0 ]
    [[ $stderr == *"$other"* ]]
  done
}

@test "a source file renamed to a Markdown file runs every platform" {
  COMPARED='{"files": [{"filename": "docs/lib.md", "previous_filename": "xtask/src/lib.rs"}]}'
  run --separate-stderr bash "$script" base head
  [ "$status" -ne 0 ]
  [[ $stderr == *"xtask/src/lib.rs"* ]]
}

@test "a comparison that may leave files out runs every platform" {
  COMPARED="$(jq -n '{files: [range(300) | {filename: "docs/\(.).md"}]}')"
  run --separate-stderr bash "$script" base head
  [ "$status" -ne 0 ]
}

@test "a change of no file runs every platform" {
  COMPARED='{"files": []}'
  run --separate-stderr bash "$script" base head
  [ "$status" -ne 0 ]
}

@test "a failing call to GitHub runs every platform" {
  run --separate-stderr bash "$script" base head
  [ "$status" -ne 0 ]
  [[ $stderr == *"Not Found"* ]]
}
