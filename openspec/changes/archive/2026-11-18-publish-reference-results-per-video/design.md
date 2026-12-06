# Design

The flash digest test and the recording command use the same ordered results, including the
NHK/JBA results for the scene-change videos. The checked-in TSV holds the rule set, the set and
test name, the verdict, and the broken limits. The release task refuses rows it cannot read.

The JSON adds a map for each source. Trace and real-footage results use each source's existing
video key and the rule-set identifier. Real-footage observations keep their recorded versions.
Pattern and documented rebuild expectations come from `seizurecheck-testgen`, which the tests
already use to read those expectations.

Format 2 keeps the format 1 rule-set comparison. The per-video comparison matches pass and fail
by source, video key and rule set. An older file without per-video outcomes still permits the
rule-set comparison.
