# Design

## Context

The existing motion stage retains aggregate marks for half a second. An instantaneous turn also
has an observed date and direction, but a direction-wide matched fragment does not establish
that the original stripe support survived. The scanner-generated replacement control reproduces
that attribution loss. The original diagonal witness exposes expiry before sampled boundaries
have registered enough concurrent changing area.

## Goals / Non-Goals

Goals are to detect the retained diagonal witness, preserve ordinary boundary crossings, prevent
replacement support from inheriting extra lifetime, and keep the cost bounded. The four pattern
rule sets keep their current area limits, admission geometry and pulse/flow behavior.

This change does not settle every residual of issue137, codec-jitter interpretation or clinical
risk. It does not infer source identity from identical pixels or promise universal pattern
range equivalence. The proposal remains subject to the negative-control and performance gates.

## Decisions

Record each instantaneous observation by direction, edge kind, time, sign and selected own-tile
or neighbourhood scope. An eligible reversal joins opposite observations of the same kind and
scope only after continuous support checks. Retain its original date for at most one second.
Keep aggregate and pulse marks on their existing half-second path.

For each relevant admitted sample, compare complete stripe endpoints and polarity with the other
frame. Require a unique counterpart and inverse. Reuse the existing endpoint tolerance and
unique two-sample carry bound, including its half-period guard. Counterpart lookup crosses a vote
boundary without expanding the vote region. Check old and new support; a matching fragment
cannot excuse loss elsewhere. Clear affected observations and events before processing new votes.

Correspondence is needed only where existing observations or retained events consume it. Build
a per-tile/direction mask from their actual scopes; first observations begin after the current
transition. This optimization MUST preserve the full correspondence predicate for active support.
Persistent state stays per tile, without per-pixel identity arrays.

Separate the finite motion lookback used by range margins from the half-second counter window.
Retain the API's documented pattern boundary limitation because the preceding opposing
observation has no fixed age bound.

ADR 0269 records the one-second interpretation, source context, rejected aggregate-only and
fixed-footprint alternatives, measured trade-offs and remaining limits. The
one-second value is not a normative duration from a standard. The prior half-second expiry
scenario must be explicitly superseded for eligible observations, not silently relabelled.

## Risks / Trade-offs

Longer retention extends the reported span after a genuine reversal stops. A strict correspondence
check loses extra eligibility at support changes; the legacy path still applies. Identical admitted
geometry does not reveal whether the scene was replaced. Additional work costs runtime even with
per-tile masks. Acceptance requires retained negative controls, measured cost, range regressions,
analysis-version reconciliation and native review. A passing focused witness alone is insufficient.
