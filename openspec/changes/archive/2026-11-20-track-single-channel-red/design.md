## Design

Measure movement after the photometer's transfer lookup. Retain the origin of a monotone
leg, its first frame, and the most recent break in the sequence at each pixel. Compare the
unrounded endpoint chromaticities using the existing distance test. A held colour supplies
no new event.

Group coarse pixels by the origins and threshold-crossing dates of their successive
qualifying legs, up to the count cap. A change outside a group has no effect on its
measurement. Save the measured area and window until the oldest leg in the group leaves
the counting second. Report the largest count and area-qualified window from either
reading. Tied windows follow row order. When a synchronized area suffices, the failure
attribution excludes the uncertainty about adding asynchronous pixels.
