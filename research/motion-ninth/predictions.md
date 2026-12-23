# Ninth attempt, form D: written before any run (2026-12-23)

Form D is form C of the eighth attempt with one change, in its third condition only. The count that
follows the light along the motion leaves out a change that is fine and balanced:

- fine: no block of m by m pixels around the pixel changes in the same direction in all its pixels at
  that frame, m = ceil(3.41 k), WCAG's 0.1 degree as ADR 0055 uses it, and
- balanced: in the box of b by b pixels around the pixel, b = max(2, floor(6.82 k)), the code values,
  followed along the motion, add up to almost what they were: |sum of changes| < 1/4 of the sum of
  absolute changes. 1/4 is the balance limit of ADR 0140.

Why: a stroke that lands between two pixels moves light by less than a pixel. A flicker adds or takes
away light. WCAG 2.3.1 leaves out fine balanced patterns, and ITU-R BT.1702-3 Annex 3 has a step
against spurious detection from noise and fine patterns.

Predictions
1. The credits crawl clears under all five rule sets it fails.
2. The eighth attempt's flicker scenes A to F, G5, and the acceptance scenes keep every failure.
3. The laser grid keeps every failure (its reason is condition 1, which does not change).
4. Street pan and the other failing harmless clips stay failed (conditions 1 and 2 keep them).
5. ATTACK T1, T3: dots of 2 px that pan while half brighten as the other half darken clear, wrongly by
   today's count. T2, T4: the same with dots of 4 px and 8 px are kept, because a dot is a uniform block.

Ruled out if: any scene or clip that flashes clears, T1 and T3 included, or the credits crawl does not.
This is the one prototype of this round. No threshold is changed after a run.

## Added after T1 was seen, before T6 to T8 ran. The method is not changed.

T1 was kept: along the motion it still covers 32.3% of the frame. Its halves are drawn at random, so a box of 6
pixels is rarely balanced. T6 and T7 pair each dot that brightens with the dot beside it that darkens:
T6 dots of 2 px between 240 and 224, T7 the same in steps of 14 from 255 to 213, T8 dots of 3 px between 240 and 224.
Prediction: T6 and T7 clear, wrongly by today's count. T8 clears too, as 3 px is under the block of 4.

## Result (credits clip, first run of form D)

Prediction 1 is wrong. The clip is kept by condition 3: along the motion the count covers up to 25.5% of a WCAG field
(limit 25%) and 10.8% of the frame, against 31.8% and 15% for form C. Form D is ruled out by the rule above. No threshold is
changed. The scenes already queued run on, to know what the form does with flicker.
