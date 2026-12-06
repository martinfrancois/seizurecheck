# Design

Keep the existing one-sample trim for stripes at least three samples wide. At width two, use
the mean when the difference between the samples does not reach the rule set's critical
difference. A soft edge can change one of the samples as it drifts. A critically different
pair gives no level and clears the pulse track. The one-sample case stays open because using
the lone sample as a level made some slow drifts with soft edges fail.
[Issue 241](https://github.com/martinfrancois/seizurecheck/issues/241)

Apply the existing local match first. Check the two positions at offsets of two samples in the
previous frame when the local match fails. Require a unique match of polarity, direction and
both edge distances. The shift must be under half the measured period. Each band reads from the
previous track plane and writes its own part of the next plane. Swap the planes at each frame.
