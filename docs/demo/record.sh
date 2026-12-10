#!/usr/bin/env bash
# Records the README's demo again, or checks that its text is still what seizurecheck prints.
#
#   ci/run docs/demo/record.sh         record one session per clip, write its text, draw its GIF
#                                      images and check that each animation passes every rule set
#   ci/run docs/demo/record.sh check   run the sessions without recording and compare their text
#                                      with pass.txt and fail.txt
#
# asciinema records the terminal and agg draws it, both pinned in mise.toml. Why these tools:
# docs/adr/0350-the-readme-serves-six-goals-for-the-person-with-a-video.md. Why two recordings
# that play once: docs/adr/0363-the-demo-is-two-recordings-that-play-once.md. How the images are
# checked: docs/agents/readme.md.
set -euo pipefail

demo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repo="$(cd "$demo/../.." && pwd -P)"
cd "$repo"

if [ -n "${SEIZURECHECK_PROGRAM:-}" ] && [ -x "$SEIZURECHECK_PROGRAM" ]; then
  program_dir="$(cd "$(dirname "$SEIZURECHECK_PROGRAM")" && pwd -P)"
else
  cargo xtask fetch-ffmpeg
  cargo build --locked --package seizurecheck-cli
  program_dir="${CARGO_TARGET_DIR:-$repo/target}/debug"
fi

# The sessions run in a scratch directory, so the HTML reports they write stay out of the
# repository and their paths in the output are short.
scratch="$(mktemp -d)"
trap 'rm -rf "${scratch:?}"' EXIT
cp "$demo/intro.mp4" "$demo/teaser.mp4" "$scratch/"
export PATH="$program_dir:$PATH"

# Each recording: its name, which names its files, the clip it checks and the exit code that
# check ends with. intro.mp4 passes every rule set and teaser.mp4 fails them.
recordings=(pass:intro.mp4:0 fail:teaser.mp4:1)

# Writes the text of the session of clip $2, which ends with exit code $3, to file $1, or prints
# it and stops when the session fails.
session_text() {
  # The text has no colour, whatever the environment asks for.
  if ! NO_COLOR=1 DEMO_TYPING=0 bash "$demo/session.sh" "$scratch" "$2" "$3" >"$1" 2>&1; then
    cat "$1" >&2
    exit 1
  fi
}

case "${1:-record}" in
  check)
    for recording in "${recordings[@]}"; do
      IFS=: read -r name clip code <<<"$recording"
      session_text "$scratch/$name.txt" "$clip" "$code"
      if ! diff -u "$demo/$name.txt" "$scratch/$name.txt"; then
        echo "docs/demo/$name.txt is not what seizurecheck prints now: run ci/run docs/demo/record.sh" >&2
        exit 1
      fi
      echo "docs/demo/$name.txt is what seizurecheck prints now"
    done
    ;;
  record)
    # The texts, the recordings and the images are made in out and copied into docs/demo together
    # once every check has passed, so a failed check leaves docs/demo unchanged.
    out="$scratch/out"
    mkdir "$out"
    columns=110
    for recording in "${recordings[@]}"; do
      IFS=: read -r name clip code <<<"$recording"
      session_text "$out/$name.txt" "$clip" "$code"
      # The window is as tall as the command and its output, a line longer than the window wide
      # taking more than one row, plus the row of the cursor. The last frame, which is also the
      # still for readers who ask for less motion, then shows the whole result.
      rows="$(awk -v columns="$columns" '
        { rows += length($0) ? int((length($0) + columns - 1) / columns) : 1 }
        END { print rows + 1 }' "$out/$name.txt")"
      # 26 rows drew a GIF 605 pixels tall and 1,079 wide, and each row adds about 22 pixels, so
      # 48 rows are about 1,100 pixels, about 890 once GitHub scales the image to its README
      # column: about a laptop screen.
      if [ "$rows" -gt 48 ]; then
        echo "the $name recording needs $rows rows; shorten its output or agree a taller image" >&2
        exit 1
      fi
      # asciinema runs the command through a shell; the paths reach it in the environment, so
      # none of their characters needs quoting, and the header then names no path. The recording
      # shows the colours of a terminal, whatever the environment asks for.
      DEMO_SESSION="$demo/session.sh" DEMO_DIRECTORY="$scratch" \
        env -u NO_COLOR -u CLICOLOR -u CLICOLOR_FORCE TERM=xterm-256color \
        asciinema rec --headless --overwrite --return --window-size "${columns}x$rows" \
        --command "bash \"\$DEMO_SESSION\" \"\$DEMO_DIRECTORY\" $clip $code" "$out/$name.cast"
      # The header gives the command as run; give it with the paths the README reader knows.
      # shellcheck disable=SC2016 # the dollar signs are the header's text, not variables
      sed -i '1s|bash \\"\$DEMO_SESSION\\" \\"\$DEMO_DIRECTORY\\"|bash docs/demo/session.sh DIR|' "$out/$name.cast"
      # Light and dark, each animated and as a still of the last frame. The theme is the
      # background, the text and the 16 terminal colours: red for ✘ and green for ✔, the text
      # colour for every other one, and the bright ones the same, so bold text keeps its colour.
      # Each keeps a contrast of at least 7:1 with the background, see
      # docs/adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md. The
      # animation plays once and stops on its last frame, so the reader has as long as they need
      # to read the result.
      for theme in light dark; do
        case "$theme" in
          light) text=1f2328 red=a40e26 green=116329 background=ffffff ;;
          dark) text=e6edf3 red=ff7b72 green=3fb950 background=0d1117 ;;
        esac
        eight="$text,$red,$green,$text,$text,$text,$text,$text"
        colours="$background,$text,$eight,$eight"
        agg --quiet --theme "$colours" --font-size 16 --idle-time-limit 3 --no-loop \
          --last-frame-duration 1 "$out/$name.cast" "$out/$name-$theme.gif"
        # A GIF loops when it has the NETSCAPE2.0 or ANIMEXTS1.0 extension, so the animation must
        # have neither. The same bytes inside the picture data would refuse a GIF that plays once,
        # never pass one that loops.
        if grep -qaE 'NETSCAPE2\.0|ANIMEXTS1\.0' "$out/$name-$theme.gif"; then
          echo "the new $name-$theme.gif loops; docs/demo is unchanged" >&2
          exit 1
        fi
        agg --quiet --theme "$colours" --font-size 16 --select 100% \
          "$out/$name.cast" "$out/$name-$theme-still.gif"
        # Nothing in the README may itself be a seizure risk: each animation must pass every
        # rule set. A still has nothing to flash, and seizurecheck gives it no verdict.
        if ! seizurecheck --no-html "$out/$name-$theme.gif" >"$scratch/verdict.txt"; then
          cat "$scratch/verdict.txt" >&2
          echo "the new $name-$theme.gif does not pass every rule set; docs/demo is unchanged" >&2
          exit 1
        fi
      done
    done
    cp "$out"/*.txt "$out"/*.cast "$out"/*.gif "$demo/"
    ;;
  *)
    echo "usage: docs/demo/record.sh [record|check]" >&2
    exit 64
    ;;
esac
