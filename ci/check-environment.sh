#!/usr/bin/env bash
# Check on the host too. ci/run passes only known recording variables into the container.
for name in "${!SEIZURECHECK_WRITE_@}"; do
  echo "Unset $name before running the checks. Record pinned files with a single test command." >&2
  exit 1
done
