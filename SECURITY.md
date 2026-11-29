# Security policy

If you believe you've found a security issue in seizurecheck, report it privately first.

## Supported versions

| Version | Supported |
| --- | --- |
| `main` | Yes, until the first release |
| The latest release | Yes, once releases exist |
| Any older release | No |

## Reporting a vulnerability

Use GitHub's private vulnerability reporting:
[Report a vulnerability](https://github.com/martinfrancois/seizurecheck/security/advisories/new).
Don't open a public issue or pull request for a suspected vulnerability, and don't post an
exploit or a proof of concept in public. I may hide or close a public report that does, and point
it to the private form.

Include:

- the commit or release, and the platform;
- what an attacker gains, in a sentence or two;
- the steps to reproduce it. If a video file triggers it, attach the smallest file that does, or
  say how to make one. Never attach broadcast footage or any file you may not share; describe it
  instead;
- any fix you have in mind.

I answer within 7 days. If I accept the report, I fix it privately, publish an advisory and credit
you if you want to be named. If I decline it, I say why.

## What counts

- A video or image file that makes seizurecheck run code, read or write memory it shouldn't, or write
  outside the report paths it was given.
- A file whose content ends up as active content in the HTML report, such as a script.
- A way to make a release archive, its `checksums.txt` or its build provenance attestation
  contain something other than what the workflow built from the tagged commit.
- A workflow, repository setting or Renovate rule that lets untrusted code run with this
  repository's write access.

## What usually doesn't

- A wrong verdict, including a pass on a video that a standard fails. That is a serious bug, and
  it belongs in a public issue so the fix can be discussed in the open. Check
  [what a pass does not cover](docs/what-a-pass-does-not-cover.md) first.
- A crash or a refusal without memory corruption, such as seizurecheck stopping with an error on a
  damaged file. Open a normal issue.
- A crash inside FFmpeg that seizurecheck's own code doesn't cause. Report it to FFmpeg as
  [its security page](https://ffmpeg.org/security.html) asks, and tell me privately if seizurecheck's
  pinned build is affected.
- Scanner output without a working reproduction through seizurecheck.
