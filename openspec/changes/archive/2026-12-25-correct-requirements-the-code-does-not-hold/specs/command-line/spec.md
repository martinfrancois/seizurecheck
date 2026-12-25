## MODIFIED Requirements

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen <size>` together with
`--distance <length>` or `--distance <nearest>..<farthest>`. A size SHALL be a diagonal, one
number, or the picture's width and height, two numbers joined by `x`. Under "Screen" the summary
SHALL give the stated condition, or what a rule set with a window or a pattern rule assumed and an
example of both options. Refer to ADRs 0021, 0070, 0339, 0369, 0431 and 0590.

#### Scenario: A stated screen

- **WHEN** a user runs `seizurecheck --screen 23in --distance 71cm video.mp4` on a 16:9 video
- **THEN** the reports record the screen `23in`, a diagonal of 584.2 mm, a picture of 509.175 by
  286.411 mm and the distance `71cm`, 710 mm
- **AND** the value labelled "Screen" is "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm),
  as you stated"

#### Scenario: A screen in millimetres

- **WHEN** a user runs `seizurecheck --screen 509x286mm --distance 711mm video.mp4`
- **THEN** the value labelled "Screen" is "509x286mm, seen from 711mm, as you stated"

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen or a size shown at
- **THEN** the value labelled "Screen" starts with "assumed 1920×1080 full screen" and its next
  line is "set yours (example): --screen 23in --distance 71cm"

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen or a size
  shown at
- **THEN** the value labelled "Screen" says "patterns seen from 3–9 screen heights away"

#### Scenario: A screen without a distance

- **WHEN** a user runs `seizurecheck --screen 27in video.mp4`
- **THEN** the exit code is 3 and the message is "seizurecheck: --screen needs --distance, the
  distance from the viewer's eyes to the screen, such as --distance 70cm. Run seizurecheck
  --help for the options."

#### Scenario: A range of distances

- **WHEN** a user runs `seizurecheck --screen 509x286mm --distance 50cm..1.5m video.mp4`
- **THEN** the value labelled "Screen" is "509x286mm, seen from 50cm..1.5m (500–1500 mm), as you
  stated"
