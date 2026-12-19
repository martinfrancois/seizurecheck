## Approach

Check the four upstream masks against their Git objects. Reproduce the old frame and
video digests independently before generating the new ones. Compare the verdicts with
the original lists, remove each stale exception and check the CLI sample without the skip.

## Verification

The four passing controls must still pass. The four listed failures must now fail.
Check the complete disagreement ledger and compare the per-video results before and
after recording them. No result outside those four WCAG cases should change.
