## MODIFIED Requirements

### Requirement: The release notes name the FFmpeg licence and source

`cargo xtask release-notes OUT` MUST write to OUT a paragraph that says the program uses FFmpeg
under the LGPL 2.1, links the licence and the release page of the pinned FFmpeg build, and says
where the steps to build with a changed FFmpeg are. The release workflow MUST add that paragraph
once to the end of the notes of the release before it publishes it.

#### Scenario: The paragraph is written

- **WHEN** the pin names the release `v1.2.3-4` and the page `https://example.org/releases/{release}`
- **THEN** the paragraph MUST link `https://example.org/releases/v1.2.3-4` and
  `https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html`

#### Scenario: The publish job runs again

- **WHEN** the publish job runs again for a release that is published already
- **THEN** it MUST stop before it changes the notes or a file of the release
