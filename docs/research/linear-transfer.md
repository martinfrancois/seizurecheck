# Linear transfer still needs a display model

Audit at `9793475efd27832fda03798a78c8ce8615b9c2cd`, 2026-11-19, for
[issue 15](https://github.com/martinfrancois/seizurecheck/issues/15).

[ITU-T H.273 V4, July 2024](https://www.itu.int/rec/T-REC-H.273-202407-I), section 8.2 and
Table 3, defines transfer code 8 in normalized source-linear light. It does not specify
proportional display light at 200 cd/m2. Section 8.3 keeps matrix conversion, range and primaries
independent; linear transfer does not imply RGB storage or full range.

[ITU-R BT.1702-3](https://www.itu.int/rec/R-REC-BT.1702-3-202311-I), Annexes 1 and 2,
provides the SDR television reference, not a linear-input rendering. The sRGB evidence of
[ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md) therefore does not
validate a linear-input model.

[ADR 0075](../adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) continues to
require refusal. Enabling verdicts needs a justified scene-to-display interpretation, its
applicability across rule sets, and behavior outside nominal range. A proposed rendering needs
its own specification, decision record, report disclosure and regression evidence. This source
audit establishes neither player output nor reference-video agreement.
