## 1. Reproduce the change of tags

- [x] 1.1 Reproduce the refusal with sRGB, cICP and iCCP alongside gAMA.
- [x] 1.2 Check which colour fields FFmpeg resets before each frame.

## 2. Keep one description per animation

- [x] 2.1 Preserve the first frame's tags and correct ADR 0196.
- [x] 2.2 Test the three combinations and the wording for a real change of tags.
- [x] 2.3 Run the affected tests and validate the specification.

## 3. Read the embedded ICC profile

- [x] 3.1 Check the profile source and licence and reproduce the incorrect report.
- [x] 3.2 Test still and animated PNGs, precedence and refusal by name.
- [x] 3.3 Recognise the two profiles before the decoder saves the first frame's tags.
- [x] 3.4 Refuse duplicate profiles and explain when cICP keeps FFmpeg from supplying a profile.
- [x] 3.5 Verify the tests and the updated specification.

## 4. Check the effect of Display P3 on verdicts

- [x] 4.1 Compare the same green flashes with the embedded P3 profile and the earlier default.
- [x] 4.2 Raise the analysis versions for the affected standards and check the reference results.
