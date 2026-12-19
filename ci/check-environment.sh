#!/usr/bin/env bash
# Check on the host too. ci/run passes only known recording variables into the container.
# Native Windows tests ignore case when they look up environment variables.
# The prefix is ASCII. For example, Turkish case folding treats i and I as different letters.
LC_ALL=C
case "$OSTYPE" in
  msys*|mingw*|cygwin*|win32*) shopt -s nocasematch ;;
esac
while IFS= read -r name; do
  if [[ "$name" == SEIZURECHECK_WRITE_* ]]; then
    echo "Unset $name before running the checks. Record pinned files with a single test command." >&2
    exit 1
  fi
done < <(compgen -e)
