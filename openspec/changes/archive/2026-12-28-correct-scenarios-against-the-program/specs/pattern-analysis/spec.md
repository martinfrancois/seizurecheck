## MODIFIED Requirements

### Requirement: Extra turn memory retains the observed stripe support

Eligible reversals MUST use matching direction, edge kind and vote scope, with continuous
bidirectional support correspondence. A break MUST end eligibility; returning support or
aggregate refresh MUST NOT renew it. Turns MUST be read and expire from their observation
frame under ADR 0274. ADR 0269 records the geometric interpretation, not semantic scene identity.

#### Scenario: A surviving fragment beside replacement stripes

- **WHEN** the scanner admits new row-primary stripe intervals after part of a tile's original
  support disappears, while another row-primary fragment stays unchanged
- **THEN** the new intervals MUST NOT inherit extra lifetime from the old reversal
- **AND** the legacy half-second path retains its duration and support rules, with same-frame
  consumption and observation-time expiry as specified by ADR 0274

#### Scenario: A stripe crosses the vote-region boundary

- **WHEN** corresponding complete stripe intervals cross the fixed vote-region edge within the
  existing correspondence tolerance and remain uniquely matched in both directions
- **THEN** that boundary crossing alone MUST NOT break extra eligibility
- **AND** the vote region MUST NOT expand

#### Scenario: Different kinds or scopes supply opposite votes

- **WHEN** opposite observations use different edge kinds or different selected scopes
- **THEN** those observations MUST NOT combine into a reversal with extra lifetime

#### Scenario: A neighbourhood observation interrupts an own-tile pair

- **WHEN** an own-tile observation is followed by a neighbourhood observation and then an
  opposite own-tile observation of the original edge kind and direction
- **AND** the own-tile support corresponds continuously throughout
- **THEN** the own-tile observations MUST form an eligible reversal with extra lifetime

#### Scenario: A neighbourhood event follows an own-tile event

- **WHEN** a continuously supported own-tile reversal is followed by a neighbourhood reversal
  along the same direction, then correspondence breaks only in a neighbour
- **THEN** the neighbourhood event MUST lose extra eligibility
- **AND** the own-tile event MUST remain readable until its original expiry while its own
  support still corresponds

#### Scenario: A pulse aggregate refreshes without a new observed reversal

- **WHEN** an old pulse refreshes an aggregate mark after its original stripes are replaced
- **THEN** the refresh MUST NOT create or renew extra observed-turn lifetime

#### Scenario: Duplicate frames in a held-picture interval

- **WHEN** period-10 stripes occupy columns 50 through 349 of a 960 by 540 frame on grey 128
- **AND** their left half shifts one sample during 100..300 ms and their right half during
  200..1600 ms, ending at 2700 ms
- **AND** sparse frames occur at 0, 100, 200, 300, 1500, 1600, 1700, 2000, 2500 and 2600 ms
- **THEN** all four pattern rule sets MUST pass
- **AND** adding pixel-identical frames every 100 ms MUST preserve those verdicts

#### Scenario: A current reversal needs no following duplicate frame

- **WHEN** current-frame edge observations establish a supported reversal
- **THEN** the current frame's endpoint readings MUST include that completed reversal
- **AND** current-window agreement MUST be read from the completed current window
- **AND** current-frame motion counts and marks MUST be complete before endpoint readings
  determine classification
- **AND** history updates MUST occur once per frame; reading completed marks MUST NOT update
  movement or pulse history

#### Scenario: Observations reach their retention boundary

- **WHEN** an instantaneous reversal reaches an age of exactly 1 s, or an aggregate or pulse
  mark reaches an age of exactly 0.5 s
- **THEN** that observation MUST no longer be readable
- **AND** it MUST remain readable before that age while its required support persists
- **AND** adding a later duplicate frame MUST NOT extend that observation's lifetime

#### Scenario: Previously qualified slow oscillations

- **WHEN** half-pixel diagonal period-120 stripes cover rect(96,96,1008,720) in a 1920 by 1080
  frame at 30 fps, with a 60-frame or 90-frame cycle
- **THEN** the qualified 150-frame and 225-frame fixtures respectively MUST fail all four
  pattern rule sets
