## Approach

Change the `edition` string of the WCAG rule set. The summary does not print editions, so the demo
recordings stay as they are. `--help` and both reports take the string from the rule set.

## Wording

WCAG 2.2 and the WCAG 2.1 editions of 21 September 2023 and 6 May 2025 measure a red flash by a
red share and a distance on the CIE 1976 u'v' diagram. WCAG 2.0 and the WCAG 2.1 edition of 5 June
2018 use a change in (R - G - B) x 320. Naming WCAG 2.2 gives the definition seizurecheck uses, and
naming the WCAG 2.0 formula tells a reader who knows the older text that it is not this one. The
string does not try to list the WCAG 2.1 editions; the WCAG digest and ADR 0010 do that.
