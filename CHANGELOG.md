# Changelog

## [0.3.0](https://github.com/martinfrancois/seizurecheck/compare/v0.2.1...v0.3.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* **cli:** The decoder library now reports a failure while reading stream details, reading codec settings or starting a decoder as `DecodeError::OpenStep` instead of `DecodeError::Open`. Library callers that handle these failures should match `DecodeError::OpenStep` as well. Its message field keeps the original FFmpeg diagnostic.
* **decode:** PNG files with an unsupported or contradictory colour profile now exit 2. Export the intended colours with verified sRGB or Display P3 tags and check that file. Recheck earlier results for PNG files with embedded profiles.
* **decode:** Bare HEVC with Dolby Vision profile 5 metadata now exits 2 without a verdict. Check a rendering that includes the Dolby Vision colour adjustments in a supported format.
* **decode:** Two PNGs written one after the other now give exit code 2. Split at the reported byte to recover the pictures. To check an animation, export an APNG with the intended frame times.
* **cli:** A --to past the end of the video now checks through the last frame. Scripts that relied on exit code 2 for this case should compare the requested end with time_range.to in the JSON report.

### Features

* **cli:** check to the end of the file when --to is after it ([4dc94c4](https://github.com/martinfrancois/seizurecheck/commit/4dc94c4a76a06671fe1366c413cd942f7cb2f266))
* **cli:** guide users from argument errors to help and the output guide ([#757](https://github.com/martinfrancois/seizurecheck/issues/757)) ([0713d4a](https://github.com/martinfrancois/seizurecheck/commit/0713d4aa97c3abc1ee5d429eb7dd079d4f340aa7)), closes [#579](https://github.com/martinfrancois/seizurecheck/issues/579) [#416](https://github.com/martinfrancois/seizurecheck/issues/416)
* **decode:** read raw DV files ([#739](https://github.com/martinfrancois/seizurecheck/issues/739)) ([2f9025b](https://github.com/martinfrancois/seizurecheck/commit/2f9025bdeb7c9869be68f62f837428e9eb70863d))
* **report:** say how to change a video so each kind of failure passes ([#712](https://github.com/martinfrancois/seizurecheck/issues/712)) ([a2fdf25](https://github.com/martinfrancois/seizurecheck/commit/a2fdf258743a29397a108969321dade0b676ecab))
* **report:** say that a WCAG 2.3.1 pass is Level A only and that 2.3.2 and 2.2.2 are not checked ([#708](https://github.com/martinfrancois/seizurecheck/issues/708)) ([4b0e1d6](https://github.com/martinfrancois/seizurecheck/commit/4b0e1d6cf2e1ac0ea7eaf81bbaa88a94c7037a33))


### Bug Fixes

* **ci:** require all selected footage and reject recording during complete checks ([#782](https://github.com/martinfrancois/seizurecheck/issues/782)) ([d85abd0](https://github.com/martinfrancois/seizurecheck/commit/d85abd0d55b57fab32b9752afe4f9d6c5d32b9a4)), closes [#449](https://github.com/martinfrancois/seizurecheck/issues/449) [#450](https://github.com/martinfrancois/seizurecheck/issues/450) [#451](https://github.com/martinfrancois/seizurecheck/issues/451)
* **ci:** retry incomplete job lists before failing a platform check ([#765](https://github.com/martinfrancois/seizurecheck/issues/765)) ([8de19ec](https://github.com/martinfrancois/seizurecheck/commit/8de19ec0af4f1b60435ec7a42219d85b89d59313)), closes [#661](https://github.com/martinfrancois/seizurecheck/issues/661)
* **cli:** check available memory before hashing the video ([#777](https://github.com/martinfrancois/seizurecheck/issues/777)) ([9ee2eb3](https://github.com/martinfrancois/seizurecheck/commit/9ee2eb3dfac343c0b28a2a293e3b95ffa0dc4660)), closes [#541](https://github.com/martinfrancois/seizurecheck/issues/541)
* **cli:** explain pipe refusals and how to check a cut with repeated frame times ([#764](https://github.com/martinfrancois/seizurecheck/issues/764)) ([467bc40](https://github.com/martinfrancois/seizurecheck/commit/467bc40a47dc5280211c7209d9a6310879332914)), closes [#476](https://github.com/martinfrancois/seizurecheck/issues/476) [#616](https://github.com/martinfrancois/seizurecheck/issues/616)
* **cli:** explain video refusals before the decoder diagnostic ([#779](https://github.com/martinfrancois/seizurecheck/issues/779)) ([fe7ddfc](https://github.com/martinfrancois/seizurecheck/commit/fe7ddfc49d435c1cc3ac73b63934ea7f855fe648)), closes [#368](https://github.com/martinfrancois/seizurecheck/issues/368) [#370](https://github.com/martinfrancois/seizurecheck/issues/370)
* **cli:** refuse a report path that takes no file before reading the video ([#710](https://github.com/martinfrancois/seizurecheck/issues/710)) ([2142135](https://github.com/martinfrancois/seizurecheck/commit/21421359b6dcf93679c7edd78f04e921876b12d8))
* **cli:** say how to get the stills when the motion note has no HTML report to point at ([#725](https://github.com/martinfrancois/seizurecheck/issues/725)) ([ea2cda7](https://github.com/martinfrancois/seizurecheck/commit/ea2cda7aa907a7bce57f2f00d07e6a2f847edb25))
* **cli:** show overall progress through replay and report writing ([#754](https://github.com/martinfrancois/seizurecheck/issues/754)) ([82337e6](https://github.com/martinfrancois/seizurecheck/commit/82337e69d8cc7f860a058c9a0bd3be6fb0e86e73)), closes [#704](https://github.com/martinfrancois/seizurecheck/issues/704)
* **cli:** write a report whose path is over 260 characters on Windows ([#737](https://github.com/martinfrancois/seizurecheck/issues/737)) ([291d60f](https://github.com/martinfrancois/seizurecheck/commit/291d60f3fe21a35caa8999ce8c652e4437da52e5))
* **core:** check replay end times and release the picture window on handoff ([31f3709](https://github.com/martinfrancois/seizurecheck/commit/31f3709cf95c54d9793ba8b5109009d69a83e02e))
* **core:** count vivid red in the NHK/JBA luminance flash area ([#768](https://github.com/martinfrancois/seizurecheck/issues/768)) ([f2aab52](https://github.com/martinfrancois/seizurecheck/commit/f2aab5267a8f3ac7843a61f6b129602d97b682a6)), closes [#453](https://github.com/martinfrancois/seizurecheck/issues/453)
* **core:** keep WCAG flash counts and verdicts consistent across thread counts ([#763](https://github.com/martinfrancois/seizurecheck/issues/763)) ([0a52d0a](https://github.com/martinfrancois/seizurecheck/commit/0a52d0a677b06339990fc626c50569bb2462f48f)), closes [#758](https://github.com/martinfrancois/seizurecheck/issues/758)
* **core:** preserve time base errors and active external replay ([a97a46e](https://github.com/martinfrancois/seizurecheck/commit/a97a46edff1ac2515e58b14780e12a60c18239c9))
* **core:** verify replay samples and honor retention across feed calls ([311c577](https://github.com/martinfrancois/seizurecheck/commit/311c577496433be77c1291f83967303dac23a512))
* **decode:** check integer overflow in release builds ([#783](https://github.com/martinfrancois/seizurecheck/issues/783)) ([012b1ee](https://github.com/martinfrancois/seizurecheck/commit/012b1eee6bffce999813a1d2f75a15982a028aed)), closes [#479](https://github.com/martinfrancois/seizurecheck/issues/479)
* **decode:** keep missing H.264 frames classified as damage ([d1d8408](https://github.com/martinfrancois/seizurecheck/commit/d1d8408064fb6b8fae942da2de390cc32451ef4d))
* **decode:** refuse a PNG file that holds a second PNG after the first ([033bf5b](https://github.com/martinfrancois/seizurecheck/commit/033bf5b0fab47b9da48c5d57216eb48f63bc2ce8))
* **decode:** refuse bare HEVC with Dolby Vision profile 5 metadata ([#776](https://github.com/martinfrancois/seizurecheck/issues/776)) ([b20bd37](https://github.com/martinfrancois/seizurecheck/commit/b20bd379bde4c16f5e2d788d8049f6464c386252)), closes [#502](https://github.com/martinfrancois/seizurecheck/issues/502)
* **decode:** restore fixture generation and check it weekly ([#769](https://github.com/martinfrancois/seizurecheck/issues/769)) ([5cde198](https://github.com/martinfrancois/seizurecheck/commit/5cde1981e010118d153e51710e95dcaae5b910b9)), closes [#493](https://github.com/martinfrancois/seizurecheck/issues/493)
* **decode:** restore the FFmpeg log destination when the borrowed call ends ([#771](https://github.com/martinfrancois/seizurecheck/issues/771)) ([81a23b7](https://github.com/martinfrancois/seizurecheck/commit/81a23b7872b12b503dfbe131ae9e6ba45741c7ed)), closes [#468](https://github.com/martinfrancois/seizurecheck/issues/468)
* **decode:** retain animated PNG colour tags and read verified ICC profiles ([#770](https://github.com/martinfrancois/seizurecheck/issues/770)) ([d23dfb1](https://github.com/martinfrancois/seizurecheck/commit/d23dfb121c28566bd9e4fc49b8ec7b68d0d9a7fa)), closes [#424](https://github.com/martinfrancois/seizurecheck/issues/424) [#435](https://github.com/martinfrancois/seizurecheck/issues/435)
* **pattern:** return scan buffers before reusing a worker slot ([51200e1](https://github.com/martinfrancois/seizurecheck/commit/51200e1c7d0827308d4e2167a9c08fc43177b06e))
* **report:** name the count that starts the NHK/JBA relaxed tier ([#726](https://github.com/martinfrancois/seizurecheck/issues/726)) ([cbe554d](https://github.com/martinfrancois/seizurecheck/commit/cbe554d320e69a155919db855123c28cf0343a98))
* **xtask:** refresh native bindings in both target directories after an FFmpeg change ([#772](https://github.com/martinfrancois/seizurecheck/issues/772)) ([445931b](https://github.com/martinfrancois/seizurecheck/commit/445931b0a3c92df3d9f404d66d434dd00a3d9545)), closes [#486](https://github.com/martinfrancois/seizurecheck/issues/486)


### Performance Improvements

* cut 1080p all-six feature-film runtime to under 15 minutes ([#732](https://github.com/martinfrancois/seizurecheck/issues/732)) ([6643b6b](https://github.com/martinfrancois/seizurecheck/commit/6643b6bfccc817b0e73c6d04fe9c36ad2356a53b))
* cut 1080p Ofcom feature-film runtime by &gt;3x to under 15 minutes ([#723](https://github.com/martinfrancois/seizurecheck/issues/723)) ([9ff8f27](https://github.com/martinfrancois/seizurecheck/commit/9ff8f27a1414ef927988f7f92dde9b4ab7919e56))
* **flash:** check groups of synchrony windows before individual positions ([e158b43](https://github.com/martinfrancois/seizurecheck/commit/e158b43f5588c79acabd4dbd6f89752206e08e2c))
* share flash measurements and limit pattern replay on long videos ([89c1fcc](https://github.com/martinfrancois/seizurecheck/commit/89c1fcc9741e765b0cfc27950b3d0e4fad9e6b97))

## [0.2.1](https://github.com/martinfrancois/seizurecheck/compare/v0.2.0...v0.2.1) (2026-12-11)


### Performance Improvements

* check pattern bounds with fewer threads ([#666](https://github.com/martinfrancois/seizurecheck/issues/666)) ([264cc8a](https://github.com/martinfrancois/seizurecheck/commit/264cc8ae6e72d1f71446faa0745d013fc219f3cb))
* check the full Tears of Steel reference in under five minutes ([#660](https://github.com/martinfrancois/seizurecheck/issues/660)) ([4a51b92](https://github.com/martinfrancois/seizurecheck/commit/4a51b92cb381dd726b89b778cbce0452c4f6bc5e))
* reuse pattern buffers and reduce per-pixel flash work ([#664](https://github.com/martinfrancois/seizurecheck/issues/664)) ([1476aee](https://github.com/martinfrancois/seizurecheck/commit/1476aeef1f4607f966df121fb0382119ba7bbd5c))

## [0.2.0](https://github.com/martinfrancois/seizurecheck/compare/v0.1.0...v0.2.0) (2026-12-10)


### Features

* **release:** publish a portable Windows ZIP ([#645](https://github.com/martinfrancois/seizurecheck/issues/645)) ([efe0c32](https://github.com/martinfrancois/seizurecheck/commit/efe0c32bf891aba308bdd3bf479fd7d0a0383d6c))
* **release:** publish install scripts for Linux, macOS and Windows ([#644](https://github.com/martinfrancois/seizurecheck/issues/644)) ([94574b0](https://github.com/martinfrancois/seizurecheck/commit/94574b0fddbcd2fed45c3a29c70f23681f9e016d))


### Bug Fixes

* **release:** update the fuzz workspace lockfile on release ([#634](https://github.com/martinfrancois/seizurecheck/issues/634)) ([a1cfa40](https://github.com/martinfrancois/seizurecheck/commit/a1cfa40471bce0ea1edf0a9f429b623e79dd3431))


### Performance Improvements

* count flash-area blocks in 32 bits ([#649](https://github.com/martinfrancois/seizurecheck/issues/649)) ([499ab5e](https://github.com/martinfrancois/seizurecheck/commit/499ab5e7b06ed42006174bc27e09e0f475f72fea))
* reduce analyzer work and shorten hosted CI ([#652](https://github.com/martinfrancois/seizurecheck/issues/652)) ([67523b5](https://github.com/martinfrancois/seizurecheck/commit/67523b5f1c79f8284e4905952c64ddb06cf041d6))
* shorten full verification and video analysis ([#638](https://github.com/martinfrancois/seizurecheck/issues/638)) ([1f6ea6e](https://github.com/martinfrancois/seizurecheck/commit/1f6ea6e9af1c5a9042027709ad9d878077ffe0ee))

## 0.1.0 (2026-12-09)

The first release. What this version can do:

| Topic | In 0.1.0 |
| --- | --- |
| Reads | Video files such as MP4 and MOV from a phone, a video editor or a screen recording, and WebM, MKV and AVI. Animated images: GIF, animated WebP, APNG or AVIF. SDR, PQ and HLG. seizurecheck measures interlaced video as decoded frames and, where the field model admits the file, also field by field. |
| Checks | Luminance flashes and red flashes under six rule sets: WCAG 2.0, 2.1 and 2.2 Success Criterion 2.3.1, the Trace Center 2024 proposal (not a standard), ISO 9241-391:2016, ITU-R BT.1702-3, Ofcom Annex 1 (2017) and NHK/JBA (2020). The last four also check regular patterns. |
| Verdicts | A pass or a fail for each rule set. Each failure names its time span, what failed and the measured value against the limit. Exit code 0 when every checked rule set passes, 1 when at least one fails, 2 for no verdict, for example a damaged file. |
| Reports | A summary in the terminal, an HTML report with a still frame of each failure, and a JSON report with `--json`. |
| Options | `--standard` picks the rule sets. `--from` and `--to` check a time range. `--screen` and `--distance` give the screen size and the viewing distance. In place of those two, `--shown-at` gives the size in CSS pixels at which a web page shows the picture. |
| Runs on | Linux on x86-64 and ARM64 (linked statically, any distribution), macOS 11 or newer on Intel and Apple silicon, Windows 10 or newer on x86-64. |
| Install | Download the `.tar.gz` for your system from [the release](https://github.com/martinfrancois/seizurecheck/releases/tag/v0.1.0), check it against `checksums.txt` and extract it. The program is one file with FFmpeg built in. Copy it into a directory on your PATH. It is not signed, so macOS refuses it at first and Windows may block it; the `README.txt` in the archive gives the command for each. |
| Limits | Not checked: flashes on an object that moves across the picture. Files only: no live sources, still images or audio. A camera pan or scrolling credits can fail a rule set, because motion counts as flashing. [What a pass does not cover](https://github.com/martinfrancois/seizurecheck/blob/v0.1.0/docs/what-a-pass-does-not-cover.md) lists the known gaps. |


### Features

* add explicit spatial-bob field presentation ([#272](https://github.com/martinfrancois/seizurecheck/issues/272)) ([4324fb7](https://github.com/martinfrancois/seizurecheck/commit/4324fb78f3f531e2aabb734e3f16599402631a7e))
* add the HTML report ([c6083c3](https://github.com/martinfrancois/seizurecheck/commit/c6083c3f7dfaf5b1ee8179b25f12fe54b90f3c46))
* add the JSON report with a versioned schema ([e99c01e](https://github.com/martinfrancois/seizurecheck/commit/e99c01e0759c53fba6f289014e175bd56c1a246e))
* analyse cinema-white P3 with SDR and PQ models ([#289](https://github.com/martinfrancois/seizurecheck/issues/289)) ([13a6a1f](https://github.com/martinfrancois/seizurecheck/commit/13a6a1f6024cd8348d1a62f22f56b6794e704003))
* **cli:** analyse on one thread per processor, with --threads to choose ([2b86b07](https://github.com/martinfrancois/seizurecheck/commit/2b86b07e3f9febe60b8067b2199318923c664950))
* **cli:** check a file at the size a web page shows it ([#623](https://github.com/martinfrancois/seizurecheck/issues/623)) ([e0aa08f](https://github.com/martinfrancois/seizurecheck/commit/e0aa08fb563d405ed50b6132f4c260aa67eb6159)), closes [#404](https://github.com/martinfrancois/seizurecheck/issues/404)
* **cli:** check a time range of the file with --from and --to ([678a335](https://github.com/martinfrancois/seizurecheck/commit/678a335de16642b98b6ea2bce68b0ab8aa3629c4))
* **cli:** check video files from the command line ([5250b88](https://github.com/martinfrancois/seizurecheck/commit/5250b88b267fd7bc38938dd55ed26cf2513fb06e))
* **cli:** give the answer first and write the HTML report without being asked ([#568](https://github.com/martinfrancois/seizurecheck/issues/568)) ([6c4c5a7](https://github.com/martinfrancois/seizurecheck/commit/6c4c5a7a2dc471246e91296a0f7118d9eb8e25e6)), closes [#406](https://github.com/martinfrancois/seizurecheck/issues/406)
* **cli:** lay the summary out as one aligned row per rule set in the reader's order ([#599](https://github.com/martinfrancois/seizurecheck/issues/599)) ([bed6da1](https://github.com/martinfrancois/seizurecheck/commit/bed6da1f28ab67f38d6c2f9d77a68488859c01f3)), closes [#575](https://github.com/martinfrancois/seizurecheck/issues/575) [#571](https://github.com/martinfrancois/seizurecheck/issues/571)
* **cli:** measure an interlaced file as frames and as fields ([#611](https://github.com/martinfrancois/seizurecheck/issues/611)) ([a181ebf](https://github.com/martinfrancois/seizurecheck/commit/a181ebfacda5588bd404a45744a689bde3aa696b)), closes [#578](https://github.com/martinfrancois/seizurecheck/issues/578)
* **cli:** state the screen and the distance with their units ([#620](https://github.com/martinfrancois/seizurecheck/issues/620)) ([e7d2993](https://github.com/martinfrancois/seizurecheck/commit/e7d2993f5abb37d027c26373d033176192037857)), closes [#577](https://github.com/martinfrancois/seizurecheck/issues/577)
* **core:** add the flash engine with the luminance rules of ITU-R, Ofcom and ISO ([adf34e7](https://github.com/martinfrancois/seizurecheck/commit/adf34e768585adab09fa6852f9920244608989ee))
* **core:** add the frame type and SDR photometry ([39b84dc](https://github.com/martinfrancois/seizurecheck/commit/39b84dc826f2703ff00d9063d30f0c803daf55fc))
* **core:** add the NHK/JBA guideline with its relaxed tier and scene changes ([c017644](https://github.com/martinfrancois/seizurecheck/commit/c017644557420d815cec98ca6aaef854e1fcc806))
* **core:** add WCAG 2.3.1 and the Trace 2024 proposal with the viewing condition ([5955ba9](https://github.com/martinfrancois/seizurecheck/commit/5955ba93ed8cc46e96b331ce205f086f5f80136c))
* **core:** also count broadcast flash transitions between turning points ([#389](https://github.com/martinfrancois/seizurecheck/issues/389)) ([22d3b6a](https://github.com/martinfrancois/seizurecheck/commit/22d3b6ab41b0fc085b15c7e0d308cb2c6f12aacb))
* **core:** analyse a time range of a video with margins from the rule sets ([465104d](https://github.com/martinfrancois/seizurecheck/commit/465104de66e8736130284411a145aafc5ceb00f5))
* **core:** check regular patterns under ITU-R, Ofcom and ISO 9241-391 ([b802fbe](https://github.com/martinfrancois/seizurecheck/commit/b802fbe17b05ba55818f5ecdfa0d122cd4141e7d))
* **core:** check regular patterns under the NHK/JBA guideline ([b139f7f](https://github.com/martinfrancois/seizurecheck/commit/b139f7fd8d398d3d5c61036d8ae8912dc46416c0))
* **core:** cite ISO 9241-391:2016 and drop the provisional mark ([#570](https://github.com/martinfrancois/seizurecheck/issues/570)) ([3047780](https://github.com/martinfrancois/seizurecheck/commit/304778051fe73b8ccb5ceacff8d54251865ff19d)), closes [#566](https://github.com/martinfrancois/seizurecheck/issues/566) [#567](https://github.com/martinfrancois/seizurecheck/issues/567)
* **core:** detect red flashes and count them apart from luminance flashes ([bdf83e4](https://github.com/martinfrancois/seizurecheck/commit/bdf83e43aad8213516783ab38dd9be9748c20283))
* **core:** end a run once the pixel's last transition has left the counting window ([70cc060](https://github.com/martinfrancois/seizurecheck/commit/70cc060db48b5a546eace20d3edf7e340d0b3bf9)), closes [#66](https://github.com/martinfrancois/seizurecheck/issues/66)
* **core:** give each rule set a stable identifier and say what is not checked yet ([439d55c](https://github.com/martinfrancois/seizurecheck/commit/439d55c2a679bb0a6b0a3ed5910d54dcec9c09ad))
* **core:** hold dim PQ and HLG content to the SDR numbers of NHK/JBA ([3b0d6f3](https://github.com/martinfrancois/seizurecheck/commit/3b0d6f325f688aa21245f622d3d87f8b65c80751)), closes [#56](https://github.com/martinfrancois/seizurecheck/issues/56)
* **core:** measure PQ and HLG content with each rule set's HDR rule ([8cf5d18](https://github.com/martinfrancois/seizurecheck/commit/8cf5d1886b2a4a7e0302b0b9088b027d9dfba1e8))
* **core:** warn of extended flashing under ITU-R, Ofcom and ISO ([abfa288](https://github.com/martinfrancois/seizurecheck/commit/abfa288d031894bf48fa58e2ffe7f8546e3acf6f)), closes [#35](https://github.com/martinfrancois/seizurecheck/issues/35)
* decode additional chroma layouts and Display P3 ([#257](https://github.com/martinfrancois/seizurecheck/issues/257)) ([6104938](https://github.com/martinfrancois/seizurecheck/commit/6104938555c9edbb4f004188b5013464be8e188f))
* decode BT.2020 constant-luminance SDR ([#291](https://github.com/martinfrancois/seizurecheck/issues/291)) ([eda398c](https://github.com/martinfrancois/seizurecheck/commit/eda398c4c4fda50549c6a8868b96b5b1059d54f8))
* **decode:** analyse an MPEG recording cut out of a longer stream between its cuts ([9f64184](https://github.com/martinfrancois/seizurecheck/commit/9f641844ee90a69f14c022e6a3a09d36bc78df48)), closes [#133](https://github.com/martinfrancois/seizurecheck/issues/133)
* **decode:** decode video files and animated images into frames ([11d9102](https://github.com/martinfrancois/seizurecheck/commit/11d9102dabdc5e0d83e3ec2dd6c5aee299734127))
* **decode:** name a cut at a frame boundary of a stream that states no length ([58eda11](https://github.com/martinfrancois/seizurecheck/commit/58eda11fc0e86876f306f8bb70b26a217edb0478))
* **decode:** name the slots of the frame rate that hold no frame ([c7ddd77](https://github.com/martinfrancois/seizurecheck/commit/c7ddd77c905330b01b17f08061ee2dcc6d737fa1))
* **decode:** report the crop a container states and give such a file no verdict ([9042c19](https://github.com/martinfrancois/seizurecheck/commit/9042c19d492969ae39d46c2d1e906963eb945315)), closes [#17](https://github.com/martinfrancois/seizurecheck/issues/17)
* **decode:** report the play count an animated image states ([55fcf97](https://github.com/martinfrancois/seizurecheck/commit/55fcf97ac62b617b051c56f173b4736bf5ab9e58))
* name moving flashes, interlaced fields and two interpretations in the report ([971a22c](https://github.com/martinfrancois/seizurecheck/commit/971a22c1935642763ee8db650d781b5ee8c1b8b4))
* name the interpretations each failure rests on and the verdict under their lenient readings ([0802e9f](https://github.com/martinfrancois/seizurecheck/commit/0802e9feaf4831624a29ebf6776de18e104be1d3))
* publish reference results for individual videos ([#248](https://github.com/martinfrancois/seizurecheck/issues/248)) ([55e866d](https://github.com/martinfrancois/seizurecheck/commit/55e866dfcaea3d6c9061965494cd7ceb1745f400))
* render the Trace Center test definitions to frames in memory ([4daae61](https://github.com/martinfrancois/seizurecheck/commit/4daae6160a8848007671163fb4f0f1f15a65237c))
* report every result of the six rule sets ([395019e](https://github.com/martinfrancois/seizurecheck/commit/395019e1fd9e7538bba8c9f962fc69d6c83d7fbd)), closes [#41](https://github.com/martinfrancois/seizurecheck/issues/41) [#50](https://github.com/martinfrancois/seizurecheck/issues/50) [#28](https://github.com/martinfrancois/seizurecheck/issues/28)
* report qualified counts and Trace failure focus ([#261](https://github.com/martinfrancois/seizurecheck/issues/261)) ([df04c2a](https://github.com/martinfrancois/seizurecheck/commit/df04c2a79229c92037bdfe6fc797f72e5618b638))
* **report:** extend schema 1.2 with evidence, windows, count scope and photometric models ([60e97cd](https://github.com/martinfrancois/seizurecheck/commit/60e97cd863fb112d36969ef3f99a3f161661e469))
* **report:** keep a warning's area apart from a failure and link records at the release tag ([5a38a06](https://github.com/martinfrancois/seizurecheck/commit/5a38a068eb8cdd4d640001b53f1f5404b02cb6fe))
* **report:** link one page of what a pass does not cover from every report ([3a7b088](https://github.com/martinfrancois/seizurecheck/commit/3a7b088b2ea39333cfc437c742f76cb2b257ed98)), closes [#165](https://github.com/martinfrancois/seizurecheck/issues/165)
* **report:** say which time range a report covers, schema 2.0 ([0e52f64](https://github.com/martinfrancois/seizurecheck/commit/0e52f6487ce4a6c740b28be02076b33c887f3c86))
* say how many transitions of a luminance flash failure balance ([403727f](https://github.com/martinfrancois/seizurecheck/commit/403727f8063e30d4824c4791d62b7e5d4e29e85a)), closes [#72](https://github.com/martinfrancois/seizurecheck/issues/72)
* support equal-depth YCgCo colour ([#284](https://github.com/martinfrancois/seizurecheck/issues/284)) ([798e2e0](https://github.com/martinfrancois/seizurecheck/commit/798e2e03ca7c6894726890e74c1bace13b8e0cc9))
* support FCC matrices with stated primaries ([#269](https://github.com/martinfrancois/seizurecheck/issues/269)) ([8daa566](https://github.com/martinfrancois/seizurecheck/commit/8daa566a87a85b03e2126184f5971ef274db8864))
* **xtask:** check each real-footage file whole and read its ranges from that report ([#385](https://github.com/martinfrancois/seizurecheck/issues/385)) ([45f1b4d](https://github.com/martinfrancois/seizurecheck/commit/45f1b4ddd8047d9d84f87a4ac1a4a23a78278037)), closes [#275](https://github.com/martinfrancois/seizurecheck/issues/275)
* **xtask:** check real footage in time ranges, side by side ([b0e7de9](https://github.com/martinfrancois/seizurecheck/commit/b0e7de993c4842beb7b5ccbe4435c3d89ba3771d))
* **xtask:** check that the index states each record's status ([0a04d64](https://github.com/martinfrancois/seizurecheck/commit/0a04d64dfacbff24b6ddbb7293b5d45eab5c0e79))
* **xtask:** compare the speed of two builds with a benchmark ([8980434](https://github.com/martinfrancois/seizurecheck/commit/89804345d6a686caec3afd0cea1f64169744ecdf)), closes [#53](https://github.com/martinfrancois/seizurecheck/issues/53)


### Bug Fixes

* accept complete GStreamer FLV files and reject damaged tag bounds ([#259](https://github.com/martinfrancois/seizurecheck/issues/259)) ([6615929](https://github.com/martinfrancois/seizurecheck/commit/6615929e4e18f1464e92acf95ea8eb2f5ad0fe59))
* bound the concurrent WCAG area of successive flash bursts ([#296](https://github.com/martinfrancois/seizurecheck/issues/296)) ([ba877ac](https://github.com/martinfrancois/seizurecheck/commit/ba877ac88c75932854d2b48735b6060cea3897a0))
* check fragmented MP4 boxes and unverified video length ([#249](https://github.com/martinfrancois/seizurecheck/issues/249)) ([d4d9974](https://github.com/martinfrancois/seizurecheck/commit/d4d99740c1d58afd2e5e5de02b32059fb5aae8a3))
* check the closed mark of an MPEG group against FFmpeg's motion vectors ([#322](https://github.com/martinfrancois/seizurecheck/issues/322)) ([7a4b2e3](https://github.com/martinfrancois/seizurecheck/commit/7a4b2e34c2c19a8e52054619597a6cecf2324899)), closes [#136](https://github.com/martinfrancois/seizurecheck/issues/136)
* **ci:** give the hosted jobs time to finish the checks ([6c998ae](https://github.com/martinfrancois/seizurecheck/commit/6c998ae72f32465539132f09ce319e69237907be))
* **cli:** box the check request, so clippy passes on Windows ([b5f860b](https://github.com/martinfrancois/seizurecheck/commit/b5f860b8cf101a0041ef44267bcc327c5402c4f8))
* **cli:** create the report's temporary file new, never through a link ([#501](https://github.com/martinfrancois/seizurecheck/issues/501)) ([bc17db5](https://github.com/martinfrancois/seizurecheck/commit/bc17db5367ec1f9a8f2b2b12ba06d81516bce1c5))
* **cli:** refuse an analysis that needs more memory than is available ([#510](https://github.com/martinfrancois/seizurecheck/issues/510)) ([32b61b4](https://github.com/martinfrancois/seizurecheck/commit/32b61b4427eff1be560b7f564cb946aeba58cf0c)), closes [#427](https://github.com/martinfrancois/seizurecheck/issues/427) [#482](https://github.com/martinfrancois/seizurecheck/issues/482)
* **cli:** show control characters in messages as their escapes ([#500](https://github.com/martinfrancois/seizurecheck/issues/500)) ([bdfbe9b](https://github.com/martinfrancois/seizurecheck/commit/bdfbe9b0919cbab81f1cd1c0e6d4bea3c2f82eb4))
* **core:** call stripes changing when each one's level steps one way and back ([bcc81e6](https://github.com/martinfrancois/seizurecheck/commit/bcc81e68f0b22e27d4915ed8a9be2645e93e9381))
* **core:** compare red distances on the exact fractions ([9196386](https://github.com/martinfrancois/seizurecheck/commit/919638612e77eef792c83347391a466ce6ea9de7)), closes [#173](https://github.com/martinfrancois/seizurecheck/issues/173)
* **core:** count a tile as changing when the edges of its neighbourhood turn ([96f9891](https://github.com/martinfrancois/seizurecheck/commit/96f9891fb1900ab4bf486cf4e886d6c8009f0a99))
* **core:** count a tile at the edge of a pattern toward its area ([cd6c5bd](https://github.com/martinfrancois/seizurecheck/commit/cd6c5bd4c76b583e6470cfe08a18d573d61d34cb)), closes [#90](https://github.com/martinfrancois/seizurecheck/issues/90)
* **core:** count a tile whose stripes move to and fro as changing ([da92aff](https://github.com/martinfrancois/seizurecheck/commit/da92aff245c124b94e3f97335a36770fe4ccaf89)), closes [#102](https://github.com/martinfrancois/seizurecheck/issues/102)
* **core:** count an edge move where it arrives when the pixel it left turns ([d100f21](https://github.com/martinfrancois/seizurecheck/commit/d100f21ae2f47a9b84b703c5dc810cdc012e37ae))
* **core:** count every NHK/JBA inversion, whatever share goes each way ([#508](https://github.com/martinfrancois/seizurecheck/issues/508)) ([4f7a229](https://github.com/martinfrancois/seizurecheck/commit/4f7a229e0d9c6dbf79f295dcc89b660d0805c7b9)), closes [#442](https://github.com/martinfrancois/seizurecheck/issues/442)
* **core:** count the end tiles of a reversing or oscillating pattern ([8415f6e](https://github.com/martinfrancois/seizurecheck/commit/8415f6ebf9dc4cea6ced1ef26a7829ac623dd11b)), closes [#92](https://github.com/martinfrancois/seizurecheck/issues/92)
* **core:** end the last frame where the file says ([8369605](https://github.com/martinfrancois/seizurecheck/commit/83696053de642ac9fa89768956bde059bbd08750)), closes [#51](https://github.com/martinfrancois/seizurecheck/issues/51)
* **core:** keep the area of a scene-change failure that reaches into a time range ([a4bcb46](https://github.com/martinfrancois/seizurecheck/commit/a4bcb46cbd353ac4b592d95c55f17c7fc0777877)), closes [#76](https://github.com/martinfrancois/seizurecheck/issues/76)
* **core:** measure a stated display gamma of 2.2 with that power ([#503](https://github.com/martinfrancois/seizurecheck/issues/503)) ([ad13293](https://github.com/martinfrancois/seizurecheck/commit/ad13293d1f0fca0b52d2d51143cb85d86c80bf9a)), closes [#420](https://github.com/martinfrancois/seizurecheck/issues/420)
* **core:** measure WCAG's known-display rectangle of G176 on a stated screen ([#615](https://github.com/martinfrancois/seizurecheck/issues/615)) ([0e12b6f](https://github.com/martinfrancois/seizurecheck/commit/0e12b6fc33ddb68fca38b15aaa8585ff852b61a1)), closes [#403](https://github.com/martinfrancois/seizurecheck/issues/403)
* **core:** Ofcom and ISO count bright HDR flashes by ITU-R's contrast limit ([#512](https://github.com/martinfrancois/seizurecheck/issues/512)) ([a2f97d5](https://github.com/martinfrancois/seizurecheck/commit/a2f97d54d00d78814b260dc9b59ff9bd6460c61c)), closes [#415](https://github.com/martinfrancois/seizurecheck/issues/415)
* **core:** put an edge at the middle between its two stripes ([e63e2e3](https://github.com/martinfrancois/seizurecheck/commit/e63e2e3a70694e6eed8fd408730707fbd6557e7d))
* **core:** read the red share in BT.709 primaries too ([#506](https://github.com/martinfrancois/seizurecheck/issues/506)) ([b4ebe2d](https://github.com/martinfrancois/seizurecheck/commit/b4ebe2d08e31a630b6fc00bfd8738e8a6c1a34da)), closes [#422](https://github.com/martinfrancois/seizurecheck/issues/422)
* **core:** start the 66 ms of a transition at the first frame that shows the change ([0a52a60](https://github.com/martinfrancois/seizurecheck/commit/0a52a60f3affc5a80c0ee849c7025405e9e75d73))
* **core:** take a stripe that the side of a pattern cuts into its chain ([b7247b1](https://github.com/martinfrancois/seizurecheck/commit/b7247b18c04f8c30d971a3c886f5e9d103b83600))
* **core:** take the default pattern band's coarse end from 9 picture heights ([#516](https://github.com/martinfrancois/seizurecheck/issues/516)) ([68108cb](https://github.com/martinfrancois/seizurecheck/commit/68108cb7082c03fba813fe5e3056af1b9ca90a31)), closes [#428](https://github.com/martinfrancois/seizurecheck/issues/428)
* **core:** take the diagonal chain of the pixel beside in the checkerboard test ([1b33349](https://github.com/martinfrancois/seizurecheck/commit/1b333496ed0c5aeef71e7b09368f8f22294e8a1d))
* **core:** turn a tile when the way its edges went over the window turns ([2813484](https://github.com/martinfrancois/seizurecheck/commit/28134849c344df37c115eb2bc5d2aa644cd26a70))
* correct sentences that say what psecheck does not do ([8427f4d](https://github.com/martinfrancois/seizurecheck/commit/8427f4da7514e0bbdd4fffd830c2bf1fd29795b9))
* count gradual red flashes between turning points of the red share ([#309](https://github.com/martinfrancois/seizurecheck/issues/309)) ([8e5a1c0](https://github.com/martinfrancois/seizurecheck/commit/8e5a1c0656f7a46ec112a9413356126f03545b4f))
* count observed turns of bounded flat stripes ([#294](https://github.com/martinfrancois/seizurecheck/issues/294)) ([466626c](https://github.com/martinfrancois/seizurecheck/commit/466626c83b09a96ce06b5087f04a62bc68a6d7ba))
* count WCAG luminance transitions between qualifying extrema ([#251](https://github.com/martinfrancois/seizurecheck/issues/251)) ([bd2a6b2](https://github.com/martinfrancois/seizurecheck/commit/bd2a6b2fcf5b307c653f3e5652ab78e20e9177d9))
* decode on one thread so that a file ends the same way in every run ([8af6c8d](https://github.com/martinfrancois/seizurecheck/commit/8af6c8d246a450d926bc61098213418ef197ebb0))
* **decode:** analyse a frame that an MP4 edit list shows in part ([#353](https://github.com/martinfrancois/seizurecheck/issues/353)) ([77eb187](https://github.com/martinfrancois/seizurecheck/commit/77eb1879268f2f90fd3f66128d1c962ffb28351b)), closes [#331](https://github.com/martinfrancois/seizurecheck/issues/331)
* **decode:** apply the crop a stream states exactly, also at the left edge ([0470f6b](https://github.com/martinfrancois/seizurecheck/commit/0470f6b66bd99fff318f05a2accc27792d12df55))
* **decode:** check a GIF behind an ID3 tag for its trailer ([#348](https://github.com/martinfrancois/seizurecheck/issues/348)) ([2a39895](https://github.com/martinfrancois/seizurecheck/commit/2a3989597b1fcc0dc93bcff97f83f4fbf6090279)), closes [#341](https://github.com/martinfrancois/seizurecheck/issues/341)
* **decode:** decode AV1 in strict mode so that dav1d finds damage in a tile ([c3cc415](https://github.com/martinfrancois/seizurecheck/commit/c3cc4152b43c8d6b61078c34a56f56f40ab5e680))
* **decode:** give a GIF image without a graphic control extension 100 ms ([62c361d](https://github.com/martinfrancois/seizurecheck/commit/62c361d301af7bfa306537e58de19659be285796)), closes [#229](https://github.com/martinfrancois/seizurecheck/issues/229)
* **decode:** give a PNG that states a gamma FFmpeg has no transfer function for no verdict ([#523](https://github.com/martinfrancois/seizurecheck/issues/523)) ([9c72dfb](https://github.com/martinfrancois/seizurecheck/commit/9c72dfb9e7f91bb0233040988c4929e9231b7415)), closes [#511](https://github.com/martinfrancois/seizurecheck/issues/511)
* **decode:** give an elementary stream the frame rate its headers state ([deb8c41](https://github.com/martinfrancois/seizurecheck/commit/deb8c41c8905821a76934a0070039c337d3a964c))
* **decode:** give animated PNG frames the delays the file states ([71964b2](https://github.com/martinfrancois/seizurecheck/commit/71964b2a96255b581f34dfcf188bd8102ae2a088)), closes [#36](https://github.com/martinfrancois/seizurecheck/issues/36)
* **decode:** give Dolby Vision with a base layer compatible with nothing no verdict ([#509](https://github.com/martinfrancois/seizurecheck/issues/509)) ([f90ac67](https://github.com/martinfrancois/seizurecheck/commit/f90ac67fb3c9ec615aea728ff446e71f8edeed0f)), closes [#430](https://github.com/martinfrancois/seizurecheck/issues/430)
* **decode:** give H.264 beside a parameter set FFmpeg made up a verdict ([#497](https://github.com/martinfrancois/seizurecheck/issues/497)) ([2ea9698](https://github.com/martinfrancois/seizurecheck/commit/2ea9698e77bad5d65ed61c2614ed70a5573143f2)), closes [#471](https://github.com/martinfrancois/seizurecheck/issues/471)
* **decode:** give MPEG video a verdict only inside a set psecheck reads itself ([237da41](https://github.com/martinfrancois/seizurecheck/commit/237da4127804b619e008fb86e72035cc63d82332)), closes [#106](https://github.com/martinfrancois/seizurecheck/issues/106) [#107](https://github.com/martinfrancois/seizurecheck/issues/107) [#115](https://github.com/martinfrancois/seizurecheck/issues/115) [#116](https://github.com/martinfrancois/seizurecheck/issues/116) [#117](https://github.com/martinfrancois/seizurecheck/issues/117) [#118](https://github.com/martinfrancois/seizurecheck/issues/118) [#126](https://github.com/martinfrancois/seizurecheck/issues/126)
* **decode:** give no verdict on an ASF file FFmpeg reads short ([5ea9440](https://github.com/martinfrancois/seizurecheck/commit/5ea9440c3b56b073c9e5f7b900f11c20eff2c7b2)), closes [#220](https://github.com/martinfrancois/seizurecheck/issues/220)
* **decode:** give the enhancement layer track of a Dolby Vision pair no verdict ([#515](https://github.com/martinfrancois/seizurecheck/issues/515)) ([e8e32a5](https://github.com/martinfrancois/seizurecheck/commit/e8e32a575ec8c47eb43c3c5253b600872e32a845)), closes [#514](https://github.com/martinfrancois/seizurecheck/issues/514)
* **decode:** judge a turned or mirrored video as the picture a player shows ([#610](https://github.com/martinfrancois/seizurecheck/issues/610)) ([fcf7bfd](https://github.com/martinfrancois/seizurecheck/commit/fcf7bfd41e701a3317a2bdaeedb63648b89dd35d)), closes [#590](https://github.com/martinfrancois/seizurecheck/issues/590)
* **decode:** judge zero stuffing by the order the pictures are shown in ([85cde20](https://github.com/martinfrancois/seizurecheck/commit/85cde20e80fec8683d376fc969517e5b62b4c847)), closes [#98](https://github.com/martinfrancois/seizurecheck/issues/98)
* **decode:** leave out a sequence end code after the last slice of an MPEG picture ([16f6257](https://github.com/martinfrancois/seizurecheck/commit/16f62579fd375252f464edf4fead28fc5a6edb5f)), closes [#99](https://github.com/martinfrancois/seizurecheck/issues/99)
* **decode:** leave out MPEG-1 zero stuffing where no picture is missing ([b8065fa](https://github.com/martinfrancois/seizurecheck/commit/b8065fa566887bca0b205674d81e6546e0e858d8)), closes [#38](https://github.com/martinfrancois/seizurecheck/issues/38)
* **decode:** leave the streams psecheck does not analyse alone ([5c72b79](https://github.com/martinfrancois/seizurecheck/commit/5c72b79f3421a5cceb6e8fa7c61d095b6ed7b346)), closes [#134](https://github.com/martinfrancois/seizurecheck/issues/134)
* **decode:** measure the fields of interlaced MXF, MP4 and MOV files ([#619](https://github.com/martinfrancois/seizurecheck/issues/619)) ([4e49875](https://github.com/martinfrancois/seizurecheck/commit/4e49875f5b9461b35f68ae70af086f86b972f231)), closes [#439](https://github.com/martinfrancois/seizurecheck/issues/439)
* **decode:** pin FFmpeg build v9.0.3-1, a security fix ([#487](https://github.com/martinfrancois/seizurecheck/issues/487)) ([af564a4](https://github.com/martinfrancois/seizurecheck/commit/af564a4003a3b242b97adad868814bfc62f7dfa9)), closes [#398](https://github.com/martinfrancois/seizurecheck/issues/398)
* **decode:** place a frame time that repeats or steps back by its decoding time ([f3baf95](https://github.com/martinfrancois/seizurecheck/commit/f3baf95370182504b5061e6a6d45eb4bdca2ba1d)), closes [#63](https://github.com/martinfrancois/seizurecheck/issues/63)
* **decode:** place a repeated frame time shown for less than one frame one frame on ([2b9ca00](https://github.com/martinfrancois/seizurecheck/commit/2b9ca00188481e0906887f23024626e088411377)), closes [#86](https://github.com/martinfrancois/seizurecheck/issues/86)
* **decode:** place the frame after a placed repeat when it stores that place ([8f2ff49](https://github.com/martinfrancois/seizurecheck/commit/8f2ff492f2df98b313422c552eb061f606f2ccab)), closes [#124](https://github.com/martinfrancois/seizurecheck/issues/124)
* **decode:** read an animated PNG longer than FFmpeg's probe as an animation ([#351](https://github.com/martinfrancois/seizurecheck/issues/351)) ([c0c1919](https://github.com/martinfrancois/seizurecheck/commit/c0c1919bbd28e2c95943985b7eb08fe82e39dd10)), closes [#329](https://github.com/martinfrancois/seizurecheck/issues/329)
* **decode:** read MPEG-2 frames coded as two field pictures ([#363](https://github.com/martinfrancois/seizurecheck/issues/363)) ([7ee1726](https://github.com/martinfrancois/seizurecheck/commit/7ee17261106ffb7c82219cdbbe15814f4c3aca95)), closes [#104](https://github.com/martinfrancois/seizurecheck/issues/104)
* **decode:** read x264's HLG streams with the message on key frames ([4d2e17f](https://github.com/martinfrancois/seizurecheck/commit/4d2e17f981798dc0992ed3f124c8f64c40f795ce))
* **decode:** refuse a file that falls short of its stated length ([50e67cc](https://github.com/martinfrancois/seizurecheck/commit/50e67cc9abac8358090ee59c223e30207bb4933f))
* **decode:** refuse a GIF or APNG file that ends without its end mark ([#326](https://github.com/martinfrancois/seizurecheck/issues/326)) ([e41c037](https://github.com/martinfrancois/seizurecheck/commit/e41c037104ff9eb599d2ef4bcbd1893a3c3e11d2))
* **decode:** refuse a video whose transparency is a second coded picture ([#496](https://github.com/martinfrancois/seizurecheck/issues/496)) ([b6a338b](https://github.com/martinfrancois/seizurecheck/commit/b6a338bd42e107cd2f2d3580c907ffa96f11e772)), closes [#440](https://github.com/martinfrancois/seizurecheck/issues/440)
* **decode:** refuse an APNG file cut inside its IEND chunk ([#332](https://github.com/martinfrancois/seizurecheck/issues/332)) ([42b1f03](https://github.com/martinfrancois/seizurecheck/commit/42b1f0322db816ce0bae00da83bc575cb21f8e13))
* **decode:** refuse an AVI file whose readers take other chunks than FFmpeg ([e914fbf](https://github.com/martinfrancois/seizurecheck/commit/e914fbfc0f67ee917018a08b56f66eb3969bca99)), closes [#213](https://github.com/martinfrancois/seizurecheck/issues/213)
* **decode:** refuse an AVI file with a chunk longer than its RIFF size ([e4de4be](https://github.com/martinfrancois/seizurecheck/commit/e4de4be449f85bf6ea16f9e5ca01d11d25ee407d)), closes [#222](https://github.com/martinfrancois/seizurecheck/issues/222)
* **decode:** refuse an elementary stream once a header states no frame rate ([e08ef67](https://github.com/martinfrancois/seizurecheck/commit/e08ef675db7d2c73a374ff8efa901ea496fbeccb)), closes [#204](https://github.com/martinfrancois/seizurecheck/issues/204) [#206](https://github.com/martinfrancois/seizurecheck/issues/206)
* **decode:** refuse AVI and MXF lengths and names that contradict the file ([#375](https://github.com/martinfrancois/seizurecheck/issues/375)) ([c6ae589](https://github.com/martinfrancois/seizurecheck/commit/c6ae589c1d14167fbc3cc8ccd7255206a3591208))
* **decode:** refuse H.264 and HEVC sets that describe the colours differently ([6c866ab](https://github.com/martinfrancois/seizurecheck/commit/6c866ab255f68ff6ad7e76f5bd625fe759759d7f)), closes [#113](https://github.com/martinfrancois/seizurecheck/issues/113)
* **decode:** refuse MPEG streams FFmpeg would decode with another sequence's settings ([be28110](https://github.com/martinfrancois/seizurecheck/commit/be28110455be94b2187701991de5f6bb4b6a177d)), closes [#112](https://github.com/martinfrancois/seizurecheck/issues/112)
* **decode:** refuse MPEG video with forbidden macroblock syntax ([#342](https://github.com/martinfrancois/seizurecheck/issues/342)) ([6349789](https://github.com/martinfrancois/seizurecheck/commit/6349789949d24a28e69a7fd5b4d6e3173ee8f997))
* **decode:** show a short frame delay of an animated image for 100 ms ([fec9dc0](https://github.com/martinfrancois/seizurecheck/commit/fec9dc0fc6bc10255e859ab8d586768548fa0f6f)), closes [#225](https://github.com/martinfrancois/seizurecheck/issues/225)
* **decode:** show each frame of an MPEG-1 elementary stream one frame period after the one before ([c2affbf](https://github.com/martinfrancois/seizurecheck/commit/c2affbf512f7c7a7635f93a18627f549b81da3fe)), closes [#189](https://github.com/martinfrancois/seizurecheck/issues/189)
* **decode:** time MPEG-1 video in AVI one frame period apart ([9a3e1d8](https://github.com/martinfrancois/seizurecheck/commit/9a3e1d8d0056e07ebd9e7a40feecf01515361ba3)), closes [#195](https://github.com/martinfrancois/seizurecheck/issues/195)
* **deps:** go back to serde 1.0.228, because 1.0.229 was yanked ([21136c3](https://github.com/martinfrancois/seizurecheck/commit/21136c39b4a75ec7a17ef5bfc6c7489af4aa89ee))
* **deps:** raise serde_json to 1.0.157, a security fix ([#526](https://github.com/martinfrancois/seizurecheck/issues/526)) ([d64a4e9](https://github.com/martinfrancois/seizurecheck/commit/d64a4e9354f75df1abb7721caedc21623b997a0b))
* detect single-pixel pulses and fine patterns between scan directions ([#258](https://github.com/martinfrancois/seizurecheck/issues/258)) ([e81cd87](https://github.com/martinfrancois/seizurecheck/commit/e81cd87852f6770064ed07aff471891492ae9729))
* detect skipped coded pictures in ASF files ([#256](https://github.com/martinfrancois/seizurecheck/issues/256)) ([5ae68c8](https://github.com/martinfrancois/seizurecheck/commit/5ae68c82dec8347c7de701a5e6c9e2bc153f7e9b))
* detect stationary full-frame stripes with internal texture ([#302](https://github.com/martinfrancois/seizurecheck/issues/302)) ([5d89787](https://github.com/martinfrancois/seizurecheck/commit/5d897877398623084838433f2ced75f1b5840f98))
* detect synchronized slow red flashes along one RGB axis ([#295](https://github.com/martinfrancois/seizurecheck/issues/295)) ([ba84080](https://github.com/martinfrancois/seizurecheck/commit/ba840806e834b57283a719e501f6a957377614d2))
* detect turned dot rows and narrow stripe pulses ([#253](https://github.com/martinfrancois/seizurecheck/issues/253)) ([71fcb9e](https://github.com/martinfrancois/seizurecheck/commit/71fcb9ed1a40128d8cea3ccd03486a5a17601fab))
* disclose prior-transition run dating in reports ([#268](https://github.com/martinfrancois/seizurecheck/issues/268)) ([354a6bc](https://github.com/martinfrancois/seizurecheck/commit/354a6bc78b9cb0c5055f0c96d8a640a054a500df))
* **fixtures:** keep generate.sh from stopping on a closed pipe under load ([f3273dd](https://github.com/martinfrancois/seizurecheck/commit/f3273dd1a4a7737c2f8b402a11d16c528901a1d7))
* **fixtures:** write the GStreamer FLV fixtures the same on every day of the month ([#365](https://github.com/martinfrancois/seizurecheck/issues/365)) ([89c73b4](https://github.com/martinfrancois/seizurecheck/commit/89c73b415beb29dbc94f102c38963b5d2cb5a77c)), closes [#361](https://github.com/martinfrancois/seizurecheck/issues/361)
* give commands that run side by side a share of the processors ([017de0a](https://github.com/martinfrancois/seizurecheck/commit/017de0abbbcb7b5b6498418a930f2575564e86cd))
* make FFmpeg setup advice conditional on the failure ([#290](https://github.com/martinfrancois/seizurecheck/issues/290)) ([6d98f61](https://github.com/martinfrancois/seizurecheck/commit/6d98f6117a30b5c1092d5a1dd224dc2a01ccc8b8))
* measure connected rows inside held dot rectangles ([#301](https://github.com/martinfrancois/seizurecheck/issues/301)) ([88ac3ab](https://github.com/martinfrancois/seizurecheck/commit/88ac3abf4f8ac9c974c5b7cbaf7cc1dee50b69c0))
* pass stationary stripes whose edge samples compression moves ([#308](https://github.com/martinfrancois/seizurecheck/issues/308)) ([6913e59](https://github.com/martinfrancois/seizurecheck/commit/6913e59e5f4a2362a4815c16744b12ee3e74cc3c))
* read an alternative transfer function only where every part carries it ([7525674](https://github.com/martinfrancois/seizurecheck/commit/7525674783c65d11e3b1205fabbff3b9b7d2fe2b))
* read pattern motion in its observation frame ([#282](https://github.com/martinfrancois/seizurecheck/issues/282)) ([39a9146](https://github.com/martinfrancois/seizurecheck/commit/39a9146c2307314c48a58849421e0838a93e0836))
* refuse AV1, MPEG-4, PNG and Motion JPEG streams whose headers describe the colours differently ([0c55d84](https://github.com/martinfrancois/seizurecheck/commit/0c55d84d1979468edbc22200fd9f9c4d04b2deda))
* refuse malformed and unsupported MPEG before reporting ([#263](https://github.com/martinfrancois/seizurecheck/issues/263)) ([c074c22](https://github.com/martinfrancois/seizurecheck/commit/c074c2211fb78b2196e5f0e9fae30ae8ac416af4))
* reject MXF files missing their stated footer ([#254](https://github.com/martinfrancois/seizurecheck/issues/254)) ([d3413c0](https://github.com/martinfrancois/seizurecheck/commit/d3413c0818729c7144aef856026af8bf640c489f))
* **release:** lead each archive to the FFmpeg source and the rebuild steps ([#504](https://github.com/martinfrancois/seizurecheck/issues/504)) ([692eaf6](https://github.com/martinfrancois/seizurecheck/commit/692eaf63afaf18e2d22e8a052edcb8b8e3ecb92e))
* **release:** ship the notices of the code in the programs ([#522](https://github.com/martinfrancois/seizurecheck/issues/522)) ([822de7f](https://github.com/martinfrancois/seizurecheck/commit/822de7f5e7fdefb5ba217b5771c5495c8e19f4d6)), closes [#399](https://github.com/martinfrancois/seizurecheck/issues/399) [#498](https://github.com/martinfrancois/seizurecheck/issues/498) [#507](https://github.com/martinfrancois/seizurecheck/issues/507)
* **report:** correct five report sentences and name interpretations by their reading ([af3665b](https://github.com/martinfrancois/seizurecheck/commit/af3665b6fa90499bee440b7ea771ef4f71a3775a))
* request reproducible MSVC release linking ([#260](https://github.com/martinfrancois/seizurecheck/issues/260)) ([bcf4997](https://github.com/martinfrancois/seizurecheck/commit/bcf499759b58034eb0c8efcce7f47a1bf3da8270))
* retain continuously supported pattern turns ([#274](https://github.com/martinfrancois/seizurecheck/issues/274)) ([08a6608](https://github.com/martinfrancois/seizurecheck/commit/08a6608b02488b83f347f0af4d90b83e81b7452a))
* retain H.264 frame counts across unused parameter sets ([#267](https://github.com/martinfrancois/seizurecheck/issues/267)) ([474cc00](https://github.com/martinfrancois/seizurecheck/commit/474cc006de17b7ff29e14b89eb521e8815abdc11))
* retain H.264 PPS sequence bindings ([#266](https://github.com/martinfrancois/seizurecheck/issues/266)) ([22d7d5f](https://github.com/martinfrancois/seizurecheck/commit/22d7d5f2077b3752e6e3e9559584f7a5d02d754e))
* rotate stripe-level rows before reading cached levels ([#279](https://github.com/martinfrancois/seizurecheck/issues/279)) ([4bae7bf](https://github.com/martinfrancois/seizurecheck/commit/4bae7bf2f9c4130b8928bbbeb779b8bf84fb9cbf))
* say that a failure from motion alone may be a false alarm ([#306](https://github.com/martinfrancois/seizurecheck/issues/306)) ([a77e9ae](https://github.com/martinfrancois/seizurecheck/commit/a77e9aea999311c7aaf3847cf4f6f2e2e701a965))
* **xtask:** forget the release build of the FFmpeg bindings too ([#485](https://github.com/martinfrancois/seizurecheck/issues/485)) ([3f50975](https://github.com/martinfrancois/seizurecheck/commit/3f50975ad0cc1749efbf3c12052671a2ca636df4))


### Performance Improvements

* **core:** compile the core crate as one codegen unit in release builds ([#344](https://github.com/martinfrancois/seizurecheck/issues/344)) ([8b506ac](https://github.com/martinfrancois/seizurecheck/commit/8b506ac7f927811c8f83f265ec3915e1b4a4cef7))
* **core:** copy the pattern scan's staged lines line by line ([28eee44](https://github.com/martinfrancois/seizurecheck/commit/28eee4457b046cf43ff7f338f6c33dafec461dc9))
* **core:** count runs and measure the flash area on bands of rows ([faefdc5](https://github.com/martinfrancois/seizurecheck/commit/faefdc54355e14f1a50f48f425cd7b25acdcaa5d))
* **core:** count the integral images of the windows on bands ([8d4ed23](https://github.com/martinfrancois/seizurecheck/commit/8d4ed236049cf1af8b56e4eab52479efc6c70b1f))
* **core:** count the pattern motion of each frame on bands ([66704a5](https://github.com/martinfrancois/seizurecheck/commit/66704a5309df2c603de47045c97b35f5c159652f))
* **core:** keep only the frames a lookback reaches ([411ff01](https://github.com/martinfrancois/seizurecheck/commit/411ff01fcf62a7696d04cf522bd1f3191e72239c))
* **core:** keep the code values of 8-bit video in 8 bits ([#383](https://github.com/martinfrancois/seizurecheck/issues/383)) ([b674140](https://github.com/martinfrancois/seizurecheck/commit/b674140b129b95d123d9092f71204798b0613f60))
* **core:** overwrite the integral images instead of clearing them ([c63047c](https://github.com/martinfrancois/seizurecheck/commit/c63047c03f8d9e9ebd6ebeaab33894cb32ded874))
* **core:** run the stages before counting on bands of rows over threads ([17d5146](https://github.com/martinfrancois/seizurecheck/commit/17d5146175e22e899c84836551fbf799074612d1))
* **core:** scan patterns and build the frame map on bands of rows ([deabf95](https://github.com/martinfrancois/seizurecheck/commit/deabf9599382348ad2475d3180d618e0d3c23449))
* **core:** share counting stages between rule sets while their runs are the same ([72291c0](https://github.com/martinfrancois/seizurecheck/commit/72291c002d3400f50c148d3be0d5e6d1d66aa043))
* **core:** sum the pattern area and the pattern pixels' frames on bands ([f3ce07f](https://github.com/martinfrancois/seizurecheck/commit/f3ce07fa5a21bcfc25e002b61b797077ca7a7f62))
* **core:** take the memory of the run rings at the first transition ([a8b59b0](https://github.com/martinfrancois/seizurecheck/commit/a8b59b06d65a0f38522936bd18868b90e94d5c17))
* **core:** test the pixels of the WCAG fine pattern test on bands ([0dd5ea6](https://github.com/martinfrancois/seizurecheck/commit/0dd5ea6a6df55a7d41b46a622758bfc38d00d64b))
* **decode:** compile the decode crate as one codegen unit in release builds ([d5ccac8](https://github.com/martinfrancois/seizurecheck/commit/d5ccac8c9c7cdee8de4e368b0039f285d1dea90a))
* hold less memory per pixel in the pattern check and WCAG's flash stages ([#335](https://github.com/martinfrancois/seizurecheck/issues/335)) ([c1997d1](https://github.com/martinfrancois/seizurecheck/commit/c1997d11ef62a82fb77268defa76ebfc438bbbee))
* **pattern:** build the frame map one direction at a time ([#530](https://github.com/martinfrancois/seizurecheck/issues/530)) ([8ad60b7](https://github.com/martinfrancois/seizurecheck/commit/8ad60b77db97f3344e8088cb7075d6ceab7abea1))
* **pattern:** read bounded flat stripes on the bands ([#369](https://github.com/martinfrancois/seizurecheck/issues/369)) ([30125ca](https://github.com/martinfrancois/seizurecheck/commit/30125ca7ccb42798380b555466bb6dccaa1cb117)), closes [#155](https://github.com/martinfrancois/seizurecheck/issues/155)
* record relaxed-tier strength on row bands ([#285](https://github.com/martinfrancois/seizurecheck/issues/285)) ([fa4731d](https://github.com/martinfrancois/seizurecheck/commit/fa4731dc5471509cc6cb8f1c4140e0ae31f78e7e))
* reuse completed stripe endpoint marks within each row ([#287](https://github.com/martinfrancois/seizurecheck/issues/287)) ([e93dd38](https://github.com/martinfrancois/seizurecheck/commit/e93dd3889890ce2153392446c99a912af3c67b65))
* scan retained pattern support on worker bands ([#280](https://github.com/martinfrancois/seizurecheck/issues/280)) ([a8f1649](https://github.com/martinfrancois/seizurecheck/commit/a8f16492384977c53e368fbe0df6e2c7250dc760))
* start footage ranges by estimated prefix work ([#276](https://github.com/martinfrancois/seizurecheck/issues/276)) ([a2e7eaf](https://github.com/martinfrancois/seizurecheck/commit/a2e7eaffc63eb4a27336d267048ff13405893aae))
* **xtask:** start the real-footage runs checked alone first, then the longest ([d560902](https://github.com/martinfrancois/seizurecheck/commit/d5609021fa649de9c6ccd34ceac4cca46593bb1e))
