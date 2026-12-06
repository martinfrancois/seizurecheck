# Design

## Where the number lives

`crates/seizurecheck-core/tests/rule_set.rs` writes each rule set's analysis version out as a
literal and pins the result digests with it. Every other test compares a result's version with
the rule set's constant. The specs now do what those tests do: each states the rule of ADR 0032
and points to the one test that pins the number, so a raise changes the code and that test and
no spec.

## What stays

What the earlier versions covered does not change when a later version comes, so the scenarios
that describe versions 1 to 4 of ITU-R and Ofcom, 1 and 2 of NHK/JBA, and the earlier versions of
ISO, WCAG and the Trace proposal stay, and the requirement text says which versions they cover.
No code and no result changes.
