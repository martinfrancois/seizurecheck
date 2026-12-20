## Approach

`StatedViewingCondition::coarse_end_screen` gives, for a diagonal, the sides of a 16:9 screen of
that diagonal turned the other way from the frame, each rounded down to a micrometre in integer
arithmetic. `Band::new` works out the pixels per degree on that screen as it does on a stated
picture, with the video fitted as far as its shape allows, and takes the coarse end from it, as
it takes the coarse end of the default viewing condition from the farthest distance. The band is
worked out once per video, so nothing changes per frame.

The second figure of a stripe period, which held the farthest default distance, now holds
whichever viewing gives the coarse end. The core field becomes
`millicycles_per_degree_at_coarse_end` and the JSON field `cycles_per_degree_at_coarse_end`. The
report checks that it is present exactly when the viewing condition has a second viewing: by
default, at a size shown at and for a diagonal.

## Risks

A landscape video on a television stated by its diagonal now counts coarse stripes as if the
television stood upright, which can fail stripes the real screen shows outside the band. ADR 0442
weighs this against the missed hazard of the issue.
