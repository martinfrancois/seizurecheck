#!/usr/bin/env bash
# Records the README's demo again, or checks that its text is still what seizurecheck prints.
#
#   ci/run docs/demo/record.sh         record demo.cast, write demo.txt, draw the GIF images and
#                                      check that each animation passes every rule set
#   ci/run docs/demo/record.sh check   run the session without recording and compare with demo.txt
#
# asciinema records the terminal and agg draws it, both pinned in mise.toml. Why these tools:
# docs/adr/0350-the-readme-serves-six-goals-for-the-person-with-a-video.md. How the images are
# checked: docs/agents/readme.md.
set -euo pipefail

demo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repo="$(cd "$demo/../.." && pwd -P)"
cd "$repo"

cargo xtask fetch-ffmpeg
cargo build --locked --package seizurecheck-cli
program_dir="${CARGO_TARGET_DIR:-$repo/target}/debug"

# The session runs in a scratch directory, so the HTML reports it writes stay out of the
# repository and their paths in the output are short.
scratch="$(mktemp -d)"
trap 'rm -rf "${scratch:?}"' EXIT
cp "$demo/intro.mp4" "$demo/teaser.mp4" "$scratch/"
export PATH="$program_dir:$PATH"

case "${1:-record}" in
  check)
    if ! DEMO_TYPING=0 DEMO_PAUSE=0 bash "$demo/session.sh" "$scratch" >"$scratch/session.txt" 2>&1; then
      cat "$scratch/session.txt" >&2
      exit 1
    fi
    if ! diff -u "$demo/demo.txt" "$scratch/session.txt"; then
      echo "docs/demo/demo.txt is not what seizurecheck prints now: run ci/run docs/demo/record.sh" >&2
      exit 1
    fi
    echo "docs/demo/demo.txt is what seizurecheck prints now"
    ;;
  record)
    # The text, the recording and the images are made in out and copied into docs/demo together
    # once every check has passed, so a failed check leaves docs/demo unchanged.
    out="$scratch/out"
    mkdir "$out"
    if ! DEMO_TYPING=0 DEMO_PAUSE=0 bash "$demo/session.sh" "$scratch" >"$out/demo.txt" 2>&1; then
      cat "$out/demo.txt" >&2
      exit 1
    fi
    # The window is as tall as the last command and its output, a line longer than the window
    # wide taking more than one row, plus the row of the cursor. The last frame, which is also
    # the still for readers who ask for less motion, then shows that command's whole result.
    columns=110
    rows="$(awk -v columns="$columns" '
      /^\$ / { rows = 0 }
      { rows += length($0) ? int((length($0) + columns - 1) / columns) : 1 }
      END { print rows + 1 }' "$out/demo.txt")"
    # 26 rows drew a GIF 605 pixels tall and 1,079 wide, and each row adds about 22 pixels, so
    # 48 rows are about 1,100 pixels, about 890 once GitHub scales the image to its README
    # column: about a laptop screen.
    if [ "$rows" -gt 48 ]; then
      echo "the demo's last command needs $rows rows; shorten its output or agree a taller image" >&2
      exit 1
    fi
    TERM=xterm-256color asciinema rec --headless --overwrite --window-size "${columns}x$rows" \
      --command "bash $demo/session.sh $scratch" "$out/demo.cast"
    # The header names the command with this run's directories; keep them out of the file.
    sed -i '1s|"command":"[^"]*"|"command":"bash docs/demo/session.sh DIR"|' "$out/demo.cast"
    # Light and dark, each animated and as a still of the last frame. The colours keep a
    # contrast of at least 7:1 between text and background.
    for theme in light dark; do
      case "$theme" in
        light) colours=ffffff,1f2328,1f2328,1f2328,1f2328,1f2328,1f2328,1f2328,1f2328,1f2328 ;;
        dark) colours=0d1117,e6edf3,e6edf3,e6edf3,e6edf3,e6edf3,e6edf3,e6edf3,e6edf3,e6edf3 ;;
      esac
      agg --quiet --theme "$colours" --font-size 16 --idle-time-limit 3 --last-frame-duration 6 \
        "$out/demo.cast" "$out/demo-$theme.gif"
      agg --quiet --theme "$colours" --font-size 16 --select 100% \
        "$out/demo.cast" "$out/demo-$theme-still.gif"
      # Nothing in the README may itself be a seizure risk: each animation must pass every rule
      # set. A still has nothing to flash, and seizurecheck gives it no verdict.
      if ! seizurecheck --no-html "$out/demo-$theme.gif" >"$scratch/verdict.txt"; then
        cat "$scratch/verdict.txt" >&2
        echo "the new demo-$theme.gif does not pass every rule set; docs/demo is unchanged" >&2
        exit 1
      fi
    done
    cp "$out/demo.txt" "$out/demo.cast" "$out"/demo-*.gif "$demo/"
    ;;
  *)
    echo "usage: docs/demo/record.sh [record|check]" >&2
    exit 64
    ;;
esac
