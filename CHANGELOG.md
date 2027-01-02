# Changelog

## [1.0.3](https://github.com/martinfrancois/seizurecheck/compare/v1.0.2...v1.0.3) (2027-01-02)


### Bug Fixes

* **core:** find no stripe edge between levels less than 20 cd/m2 apart ([#1399](https://github.com/martinfrancois/seizurecheck/issues/1399)) ([6fd7c88](https://github.com/martinfrancois/seizurecheck/commit/6fd7c8881aa2756cb025be1c9f5ff2aef95196c8))


### Performance Improvements

* check a feature film 7% faster with AVX2 forms of the hot loops ([#1397](https://github.com/martinfrancois/seizurecheck/issues/1397)) ([d518b6b](https://github.com/martinfrancois/seizurecheck/commit/d518b6b24d95b7872c17a4f30f89de0f4323c9a1))

## [1.0.2](https://github.com/martinfrancois/seizurecheck/compare/v1.0.1...v1.0.2) (2026-12-31)


**Some fragmented MP4 files that passed earlier versions now fail, as they should.** In a file whose composition offsets
become more negative from one fragment to the next, later frames got a time that was one or more frames too late, so a
flash sequence could seem slower than it is. FFmpeg writes such files with `-movflags +dash+negative_cts_offsets` and
similar options. If you have checked fragmented MP4 files with negative offsets, check them again.

**Some files that got a verdict now get none.** The message says why:

- a file with very large pictures, when there is too little memory for them. The memory is now compared before the first
  picture is decoded, also for cover art, for a second video stream and for larger pictures right after the end of a time
  range. Such a run ends with exit code 3, where it could end with no message before. More memory gives the verdict.
- a damaged fragmented MP4 file whose boxes don't tell which times its frames have, and one where FFmpeg leaves out
  frames.

**The analysis version of every rule set goes up by one.** Reports on 8-bit SDR video with a few flat stripes can also
name one more interpretation, `bounded-flat-stripe-turns`. No video is known whose verdict changes because of it.


### Bug Fixes

* **core:** find flat stripes with few edges in 8-bit SDR video on several threads ([51e8346](https://github.com/martinfrancois/seizurecheck/commit/51e8346a85a0659b801e46d389352b642889e9d6)), refs [#1310](https://github.com/martinfrancois/seizurecheck/issues/1310)
* **decode:** avoid i64 overflow in Reached::packet ([#1378](https://github.com/martinfrancois/seizurecheck/issues/1378)) ([cc94238](https://github.com/martinfrancois/seizurecheck/commit/cc9423849154b2d7c96b3b5b88c32976e5f4bb3d)), refs [#1349](https://github.com/martinfrancois/seizurecheck/issues/1349)
* **decode:** check the memory before the first picture is decoded ([c92ea3a](https://github.com/martinfrancois/seizurecheck/commit/c92ea3a579f7cbb0749be08f2321ce6d318b12a2))
* **decode:** give fragments with growing negative offsets their own times ([0bf1e4a](https://github.com/martinfrancois/seizurecheck/commit/0bf1e4a1ea021f95a912f5485b3ab439be39581d)), refs [#1251](https://github.com/martinfrancois/seizurecheck/issues/1251)
* **report:** remove the misleading failure note below count charts ([#1259](https://github.com/martinfrancois/seizurecheck/issues/1259)) ([b1c834e](https://github.com/martinfrancois/seizurecheck/commit/b1c834e577332eaccffbfdf69f184c182a64a19b))
* **report:** separate three or more area-limit windows in HTML ([#1385](https://github.com/martinfrancois/seizurecheck/issues/1385)) ([1ea3718](https://github.com/martinfrancois/seizurecheck/commit/1ea37185db438210f1c77e72a2dfdff338957b93))
* state the NHK/JBA relaxed duration threshold as 11 or more transitions ([#1248](https://github.com/martinfrancois/seizurecheck/issues/1248)) ([fd12f1b](https://github.com/martinfrancois/seizurecheck/commit/fd12f1b8ee48eedc95975b2343e1774e0b23f670))
* **xtask:** reject empty, ".", and ".." in ffmpeg::is_name ([#1384](https://github.com/martinfrancois/seizurecheck/issues/1384)) ([8f6a642](https://github.com/martinfrancois/seizurecheck/commit/8f6a6423b19b46f0840eb47d532857afdfac10f3))

## [1.0.1](https://github.com/martinfrancois/seizurecheck/compare/v1.0.0...v1.0.1) (2026-12-31)


**Some videos that passed version 1.0.0 now fail, as they should.** Each of them already failed when it was checked with
`--threads 1`, apart from the last one:

- 8-bit video with light lines one pixel thick beside a slight flicker, checked against all six rule sets;
- 10-bit or 12-bit video with stripes that move, rest for some seconds and move back;
- 8-bit PQ or HLG video with a white above nominal right before red flashes.

If one of these can be in videos you have checked, check them again.

**Some MP4 and MOV files that got a verdict from version 1.0.0 now get none.** Version 1.0.0 could check them without
noticing that a part was missing or unreadable, and some of them passed wrongly:

- a file cut in the sound after its last picture;
- a cut file with an edit list or another box that can't be read, also with `--to` before the cut;
- a file with a `moov` box that states a wrong size and leaves out the video track;
- a file with an `mdat` box after the `moov` box that states a size past the end of the file.

The message names the box and the byte where it starts. Export the file again, or copy it again from its source.

**The analysis version of every rule set goes up by one.** The frames of MPEG-2 video in an ASF file now have the times
that the file states, so such a video can get another verdict.


### Bug Fixes

* **core:** find no red flash in a change of blue alone in 8-bit PQ video ([885955f](https://github.com/martinfrancois/seizurecheck/commit/885955f7658e64cb52c5e81132bd8c4d8651b647)), refs [#1312](https://github.com/martinfrancois/seizurecheck/issues/1312)
* **core:** find patterns in 10-bit and 12-bit video after a rest ([aad814f](https://github.com/martinfrancois/seizurecheck/commit/aad814ff05a630d7cbd5e35fc093efe1486016d8)), refs [#1309](https://github.com/martinfrancois/seizurecheck/issues/1309)
* **core:** find the start of a red change after a white above nominal ([6bba314](https://github.com/martinfrancois/seizurecheck/commit/6bba314d701048fff9dd277031736e14f3b0c16a)), refs [#1313](https://github.com/martinfrancois/seizurecheck/issues/1313)
* **core:** see thin lines beside a flicker when all six rule sets run together ([3e4a458](https://github.com/martinfrancois/seizurecheck/commit/3e4a4586336573f7d7c6d934752bde4f3f652ba4)), refs [#1307](https://github.com/martinfrancois/seizurecheck/issues/1307)
* **decode:** give an MP4 file with bytes after its last box its verdict ([d010e64](https://github.com/martinfrancois/seizurecheck/commit/d010e64d7881ebb25b1af58f9d395bf4a8e9dc85)), refs [#1124](https://github.com/martinfrancois/seizurecheck/issues/1124)
* **decode:** go on after a repeated Theora frame when a still is read again ([94cbc48](https://github.com/martinfrancois/seizurecheck/commit/94cbc486732f486c943d7159f5037f25212ea6d9))
* **decode:** read AVI headers with any number of lists inside one another ([b22c603](https://github.com/martinfrancois/seizurecheck/commit/b22c603bbfb6481a0e920c21781e3d7b6c0e76e0)), refs [#1350](https://github.com/martinfrancois/seizurecheck/issues/1350)
* **decode:** refuse a cut file whose boxes cannot be read, also with `--to` ([e475542](https://github.com/martinfrancois/seizurecheck/commit/e475542c0897d4a0eafc074abc1f3c0f5170b6c0)), refs [#1246](https://github.com/martinfrancois/seizurecheck/issues/1246)
* **decode:** use ASF picture times for MPEG-2 video ([b766927](https://github.com/martinfrancois/seizurecheck/commit/b76692730f5f6665cd67d5a3113bc02c0c005c8f)), refs [#1159](https://github.com/martinfrancois/seizurecheck/issues/1159)

## [1.0.0](https://github.com/martinfrancois/seizurecheck/compare/v0.7.1...v1.0.0) (2026-12-30)


### ⚠ BREAKING CHANGES

* **The names of the rule sets have changed.** `--rule-set` and the `id` of each rule set in the JSON report now name the edition: `wcag-2-3-1` is `wcag-2-2-sc-2-3-1`, `trace` is `trace-2024`, `iso-9241-391` is `iso-9241-391-2016`, `itu-r-bt1702` is `itu-r-bt1702-3`, `ofcom` is `ofcom-2017` and `nhk-jba` is `nhk-jba-2020`. The old names end with exit code 3, and the message suggests the new one. Change them in your scripts. In the JSON report, `short_name` changes too, for example from `Ofcom` to `Ofcom 2017`.
* **The JSON report has schema version 5.0 instead of 4.0.** A program that reads the report has to accept major version 5 and look for the new `id` of each rule set. `video.scan` can have the new value `interlaced`, and `presentation.field_order_origin` the new values `picture_header` and `coded_order`. No field was removed, but some have a value in more cases: `presentation` for the interlaced video named below whose fields are now measured, `video.dropped_pictures` and `video.start_left_out` for VVC, and `video.unstated_length` for animated WebP. `video.scan` now names the field order of some files that it called `progressive`. Where the colours change partway, `video.colour` has the first ones. `largest_flash_areas` leaves out all luminance flashes once one of them used the relaxed tier of NHK/JBA, now also when that flash moves.
* **The analysis version of each rule set goes up by one,** once for all changes of this release: WCAG 2.3.1 has 7, the Trace Center 2024 proposal 6, and ISO 9241-391, ITU-R BT.1702-3, Ofcom and NHK/JBA have 8. Don't compare results of different analysis versions as if they came from the same check.
* **core:** a video with stripes, checks or another regular pattern can fail ISO 9241-391, ITU-R BT.1702-3, Ofcom or NHK/JBA where it passed with 0.3.0 to 0.7.1 on 8 threads or more ([#1214](https://github.com/martinfrancois/seizurecheck/issues/1214)). The result could change from one run to the next. Check such videos again.
* **core:** a red flash that moves across the picture can fail every rule set where it passed ([#858](https://github.com/martinfrancois/seizurecheck/issues/858)). It fails from its seventh change in a second, over the area the rule set limits. The JSON report calls it a red flash with the limit `moving_flashes`. Check videos with moving red flashes again.
* **core:** a red flash that changes between more than two colours, such as red, magenta and yellow, can fail WCAG 2.3.1, ISO 9241-391, ITU-R BT.1702-3, Ofcom or NHK/JBA where it passed ([#374](https://github.com/martinfrancois/seizurecheck/issues/374)). Check videos with such red flashes again.
* **core:** under NHK/JBA a strong, long or vividly red flash that moves fails from its seventh change in a second, and no longer only from its eleventh ([#859](https://github.com/martinfrancois/seizurecheck/issues/859)). A gentle one with up to ten changes in a second, for at most 2 seconds, passes with the warning for the relaxed tier. Check videos with moving flashes again if they passed NHK/JBA.
* **core:** a video that starts in grey and then flashes brightly, above 160 cd/m², can fail NHK/JBA or the Trace Center 2024 proposal where it passed ([#1175](https://github.com/martinfrancois/seizurecheck/issues/1175)). It passed only when all six rule sets were checked together, which is the default. Check such videos again.
* **core:** stripes that pulse can get another verdict under NHK/JBA when ITU-R BT.1702-3 is checked in the same run, as by default ([#1176](https://github.com/martinfrancois/seizurecheck/issues/1176)). A pass can become a fail, and for very narrow stripes a fail can become a pass. The verdict is now always the one that NHK/JBA gives alone. Check such videos again.
* **core:** stripes with soft edges in a picture more than 16,383 pixels wide or high can fail ITU-R BT.1702-3 where they passed because NHK/JBA was checked in the same run ([#1177](https://github.com/martinfrancois/seizurecheck/issues/1177)). Check videos of that size again.
* **decode:** interlaced video of these kinds can fail where it passed, because each of its two fields is now measured too: ProRes in MXF ([#1054](https://github.com/martinfrancois/seizurecheck/issues/1054)), Canopus HQ, HQA and HQX in MXF, AVI, MP4 and MOV ([#1023](https://github.com/martinfrancois/seizurecheck/issues/1023)), and Motion JPEG ([#986](https://github.com/martinfrancois/seizurecheck/issues/986)) and uncompressed Avid video ([#991](https://github.com/martinfrancois/seizurecheck/issues/991)) in AVI, MP4 and MOV. The report calls such a video interlaced. Check it again. The report now also calls interlaced Apple Intermediate Codec, SpeedHQ and MagicYUV video interlaced. Their fields are still not measured, and `not_covered` then has the entry `flashes-between-fields`.
* **decode:** a Motion JPEG video of which FFmpeg loses a picture or a field without an error, and uncompressed interlaced Avid video with an odd number of rows, end with exit code 2 ([#986](https://github.com/martinfrancois/seizurecheck/issues/986), [#991](https://github.com/martinfrancois/seizurecheck/issues/991)). Export such a video in another format, such as ProRes in MOV.
* **decode:** AVC-Intra can get another verdict, in both directions, because its brightness is now read at the narrow range, as cameras record it ([#495](https://github.com/martinfrancois/seizurecheck/issues/495), [#865](https://github.com/martinfrancois/seizurecheck/issues/865)). Until now seizurecheck followed the full range that such a file states or that FFmpeg makes up for it. Check AVC-Intra files again. A file whose container states the narrow range gets a verdict, where it ended with exit code 2. One whose container states the full range too now ends with exit code 2. Check the original recording, or export it again without that statement.
* **decode:** a video or an animated image with an embedded ICC colour profile can get another verdict or exit code 2. This concerns animated WebP and AVIF ([#916](https://github.com/martinfrancois/seizurecheck/issues/916)), MP4 and MOV ([#934](https://github.com/martinfrancois/seizurecheck/issues/934)), the pictures inside Motion JPEG, JPEG-LS, JPEG 2000 and TIFF video ([#946](https://github.com/martinfrancois/seizurecheck/issues/946)), and MOV tracks copied to Matroska ([#1002](https://github.com/martinfrancois/seizurecheck/issues/1002)). Until now the profile was ignored. A profile that means sRGB or Display P3 is now measured with its colours. A file with any other profile gets no verdict, and neither does one whose profile contradicts its colour tags, changes partway or isn't whole. Check such files again, and export those that end with exit code 2 in sRGB or Display P3.
* **decode:** a file with an ICC profile that means sRGB or Display P3, but isn't one of the two profiles recognised before, gets a verdict where it ended with exit code 2, for example an animated PNG ([#935](https://github.com/martinfrancois/seizurecheck/issues/935)).
* **decode:** a video whose pixels aren't square, or whose picture size changes, can get another verdict where a flash lies in single rows or columns ([#930](https://github.com/martinfrancois/seizurecheck/issues/930)). Check such videos again.
* **decode:** an H.264, HEVC or VVC video whose pictures FFmpeg drops or returns in the wrong order ends with exit code 2, where it could get a verdict on the wrong pictures ([#919](https://github.com/martinfrancois/seizurecheck/issues/919), [#932](https://github.com/martinfrancois/seizurecheck/issues/932), [#945](https://github.com/martinfrancois/seizurecheck/issues/945)). This happens when the file gives a wrong number for how many pictures a player has to put in order, or where recordings were joined. An H.264 video also ends with exit code 2 when its frame numbers show that a frame was lost just before they start again at 0 or 1 ([#942](https://github.com/martinfrancois/seizurecheck/issues/942)). Use another copy or export the video again.
* **decode:** an animated WebP that is shorter or longer than its header states can end with exit code 2, where it got a verdict on the frames that were there ([#937](https://github.com/martinfrancois/seizurecheck/issues/937)). Get a complete copy or export it again.
* **decode:** a video whose colour tags, picture shape or, for interlaced video, picture size change partway can get a verdict, where it ended with exit code 2 ([#917](https://github.com/martinfrancois/seizurecheck/issues/917), [#924](https://github.com/martinfrancois/seizurecheck/issues/924), [#941](https://github.com/martinfrancois/seizurecheck/issues/941)). A script that expects exit code 2 for such files has to accept 0 and 1.

### Features

* **decode:** analyse a video whose colour tags change partway ([d464592](https://github.com/martinfrancois/seizurecheck/commit/d464592e8d72a76bd3ffe9910a8e951e075b7bdc)), refs [#917](https://github.com/martinfrancois/seizurecheck/issues/917)
* **decode:** analyse a video whose picture changes its shape partway ([bcf68fd](https://github.com/martinfrancois/seizurecheck/commit/bcf68fd502a17ce9bac6ce9f2740b8c18537fe6a)), refs [#924](https://github.com/martinfrancois/seizurecheck/issues/924)
* **decode:** analyse interlaced video whose picture size or colours change partway ([daf35a1](https://github.com/martinfrancois/seizurecheck/commit/daf35a14e0a40add8152034a2e358488835fcc66)), refs [#941](https://github.com/martinfrancois/seizurecheck/issues/941)
* **decode:** recognise each ICC profile that means sRGB or Display P3 ([1730e0b](https://github.com/martinfrancois/seizurecheck/commit/1730e0bb40069d4a31a4a2d7e40a4ac34f9bec2d)), refs [#935](https://github.com/martinfrancois/seizurecheck/issues/935)
* name the edition of the standard in each rule set ([18d22c3](https://github.com/martinfrancois/seizurecheck/commit/18d22c3a9e5237b7f0ae4714aedf6094a85b5887))
* **release:** publish the schema of the JSON report with each release ([99dfb7f](https://github.com/martinfrancois/seizurecheck/commit/99dfb7fbe2db18973ae74042d25759f1b3033af7)), refs [#939](https://github.com/martinfrancois/seizurecheck/issues/939)
* **report:** mark the pixels when the second count is within 2% of the check ([#1186](https://github.com/martinfrancois/seizurecheck/issues/1186)) ([9d468e0](https://github.com/martinfrancois/seizurecheck/commit/9d468e0622b06fd7f1ee11e669ac6803cb0acb1f)), refs [#1182](https://github.com/martinfrancois/seizurecheck/issues/1182)


### Bug Fixes

* **cli:** end the check when every picture worker panics ([e4f3d01](https://github.com/martinfrancois/seizurecheck/commit/e4f3d0121ef053876e4cf9c8f071e548cdcf7323)), refs [#944](https://github.com/martinfrancois/seizurecheck/issues/944)
* **cli:** keep glibc from refusing a block while there is memory ([#1184](https://github.com/martinfrancois/seizurecheck/issues/1184)) ([83dd1bc](https://github.com/martinfrancois/seizurecheck/commit/83dd1bc1ab6cc9f6dbcefe4ab90efbb67b8a7ef1)), refs [#1181](https://github.com/martinfrancois/seizurecheck/issues/1181)
* **cli:** keep the verdict when the report leaves the summary no room ([0e79cd3](https://github.com/martinfrancois/seizurecheck/commit/0e79cd3418cc111b745c9697705df82e37b2298e)), refs [#1004](https://github.com/martinfrancois/seizurecheck/issues/1004)
* **cli:** warn when two close frames can take more memory than there is ([53c4fb6](https://github.com/martinfrancois/seizurecheck/commit/53c4fb644bea5fe2b44bfc93b175acf8cb8d9a01)), refs [#1090](https://github.com/martinfrancois/seizurecheck/issues/1090)
* **core:** count a red flash that moves across the picture ([2be3ddf](https://github.com/martinfrancois/seizurecheck/commit/2be3ddf87f43563f2bc0f02163dc18235417e4dd)), refs [#858](https://github.com/martinfrancois/seizurecheck/issues/858)
* **core:** count stripes that a scan of a part of the lines left out ([#1111](https://github.com/martinfrancois/seizurecheck/issues/1111)) ([9e27c5e](https://github.com/martinfrancois/seizurecheck/commit/9e27c5eed48e961b0c5b37afa5b8cd3ddbd06595)), refs [#1110](https://github.com/martinfrancois/seizurecheck/issues/1110)
* **core:** end the replay when one of its threads panics ([2bad781](https://github.com/martinfrancois/seizurecheck/commit/2bad7810fff481577ad1c5b0b45dc19c7fc91b44)), refs [#940](https://github.com/martinfrancois/seizurecheck/issues/940)
* **core:** fail a red flash that goes through four colours ([4dc363c](https://github.com/martinfrancois/seizurecheck/commit/4dc363c3f0e60a87f31e2aed7845d0d2886aeb53)), refs [#374](https://github.com/martinfrancois/seizurecheck/issues/374)
* **core:** fail bright flashes after a grey start under NHK/JBA and Trace 2024 ([#1193](https://github.com/martinfrancois/seizurecheck/issues/1193)) ([a386761](https://github.com/martinfrancois/seizurecheck/commit/a3867610b99aff6b23a32dfa448290ac485efcde)), refs [#1175](https://github.com/martinfrancois/seizurecheck/issues/1175)
* **core:** find every edge of ITU-R in the scan of very wide pictures ([0674bde](https://github.com/martinfrancois/seizurecheck/commit/0674bde74e180e5a204666842abeaf4f0f130e75)), refs [#1177](https://github.com/martinfrancois/seizurecheck/issues/1177)
* **core:** give NHK/JBA its own marks of a pulsing pattern beside ITU-R ([accf837](https://github.com/martinfrancois/seizurecheck/commit/accf8370fb8113849088e6980242f0c5d1b21466)), refs [#1176](https://github.com/martinfrancois/seizurecheck/issues/1176)
* **core:** hold a flash that moves to every limit of the relaxed tier ([#1070](https://github.com/martinfrancois/seizurecheck/issues/1070)) ([bbe67c7](https://github.com/martinfrancois/seizurecheck/commit/bbe67c77a4698d36ae353cfe461a7bedf0c16579)), refs [#859](https://github.com/martinfrancois/seizurecheck/issues/859)
* **core:** judge a pattern the same in every run on 8 threads or more ([5a2e306](https://github.com/martinfrancois/seizurecheck/commit/5a2e306674d406cf4b99f60db0abef679ea305c8)), refs [#1214](https://github.com/martinfrancois/seizurecheck/issues/1214)
* **core:** never read pattern lines that a scan left out ([d8848c7](https://github.com/martinfrancois/seizurecheck/commit/d8848c7044f97ca6d2964389f83a23ac8625f56e)), refs [#1180](https://github.com/martinfrancois/seizurecheck/issues/1180)
* **decode:** count the pictures of a VVC stream that FFmpeg leaves out ([32c1325](https://github.com/martinfrancois/seizurecheck/commit/32c1325e4a35c1cc58dd826a072dada9761b41c2)), refs [#979](https://github.com/martinfrancois/seizurecheck/issues/979)
* **decode:** decode white pixels of 10-bit DNxHD and DNxHR as white on ARM64 ([00c47d2](https://github.com/martinfrancois/seizurecheck/commit/00c47d23ce840d1f493780da260f1ba7bea05965)), refs [#954](https://github.com/martinfrancois/seizurecheck/issues/954)
* **decode:** do not follow the full range AVC-Intra states ([#1024](https://github.com/martinfrancois/seizurecheck/issues/1024)) ([1e0cb84](https://github.com/martinfrancois/seizurecheck/commit/1e0cb849e877c7ba9523c2aa3e8500e959c15090)), refs [#865](https://github.com/martinfrancois/seizurecheck/issues/865)
* **decode:** find H.264 frames lost where the frame numbers start again ([f1ffa69](https://github.com/martinfrancois/seizurecheck/commit/f1ffa69160561809fafa0be2d1b127f26733d74e)), refs [#942](https://github.com/martinfrancois/seizurecheck/issues/942)
* **decode:** give no verdict on a VVC stream whose pictures FFmpeg returns out of order ([80b3423](https://github.com/martinfrancois/seizurecheck/commit/80b3423537e44176f32d2907c40dc65ddb47589c)), refs [#945](https://github.com/martinfrancois/seizurecheck/issues/945)
* **decode:** give no verdict on an animated WebP that is cut short ([d0631df](https://github.com/martinfrancois/seizurecheck/commit/d0631df3d6e4019803cea9abe662a54ad9ee8313)), refs [#937](https://github.com/martinfrancois/seizurecheck/issues/937)
* **decode:** give no verdict on an H.264 stream of which FFmpeg drops a picture ([2a77cda](https://github.com/martinfrancois/seizurecheck/commit/2a77cda20551b7ad35fa0700dd23f71e154992ce)), refs [#919](https://github.com/martinfrancois/seizurecheck/issues/919)
* **decode:** give no verdict on an HEVC stream whose pictures FFmpeg returns out of order ([29e5e33](https://github.com/martinfrancois/seizurecheck/commit/29e5e337cb96944b16b9c6046aaeaa8fed6b4361)), refs [#932](https://github.com/martinfrancois/seizurecheck/issues/932)
* **decode:** keep the share of single rows and columns where some are repeated ([7dacc38](https://github.com/martinfrancois/seizurecheck/commit/7dacc38f716755df330601acec64ad33eaa9611f)), refs [#930](https://github.com/martinfrancois/seizurecheck/issues/930)
* **decode:** measure a video with the colours of its ICC profile ([d019e0d](https://github.com/martinfrancois/seizurecheck/commit/d019e0dc69d2063cbfcb516c9876bb272c550315)), refs [#934](https://github.com/martinfrancois/seizurecheck/issues/934)
* **decode:** measure a video with the colours of the ICC profile in its pictures ([3111eb4](https://github.com/martinfrancois/seizurecheck/commit/3111eb49b43628c1b2c1af499705fdfb3ff72eec)), refs [#946](https://github.com/martinfrancois/seizurecheck/issues/946)
* **decode:** measure an animated WebP or AVIF with the colours of its ICC profile ([0ee3064](https://github.com/martinfrancois/seizurecheck/commit/0ee306434a58965c8fd821baba2bca729224ead5)), refs [#916](https://github.com/martinfrancois/seizurecheck/issues/916)
* **decode:** measure the fields of interlaced Motion JPEG ([f503da3](https://github.com/martinfrancois/seizurecheck/commit/f503da3e5c0c8f0d346779714352f1144384f87a)), refs [#986](https://github.com/martinfrancois/seizurecheck/issues/986)
* **decode:** measure the fields of ProRes and Canopus video in MXF ([c387cd3](https://github.com/martinfrancois/seizurecheck/commit/c387cd377bb069b5e8a0f51f2d0a9c661b2e912a)), refs [#1054](https://github.com/martinfrancois/seizurecheck/issues/1054)
* **decode:** measure the fields of uncompressed interlaced Avid video ([4c667b9](https://github.com/martinfrancois/seizurecheck/commit/4c667b9515fd8ebb3c813f6a6f48e2f06fc6733a)), refs [#991](https://github.com/martinfrancois/seizurecheck/issues/991)
* **decode:** read AVC-Intra without parameter sets at the narrow range ([20fb7f8](https://github.com/martinfrancois/seizurecheck/commit/20fb7f8114614d34ee809b89c6f515d644e5d627)), refs [#495](https://github.com/martinfrancois/seizurecheck/issues/495)
* **decode:** read from the picture that it holds two fields ([2ab9e47](https://github.com/martinfrancois/seizurecheck/commit/2ab9e47cb9ed93acc3306b648b3843023a9bdedf)), refs [#1023](https://github.com/martinfrancois/seizurecheck/issues/1023)
* **decode:** read the ICC profile in a QuickTime header ([391b78b](https://github.com/martinfrancois/seizurecheck/commit/391b78b4e20906f73bca7d6ae80210227a53b755)), refs [#1002](https://github.com/martinfrancois/seizurecheck/issues/1002)
* **decode:** refuse a transport stream that ends with a codec change ([0f2ad27](https://github.com/martinfrancois/seizurecheck/commit/0f2ad27b50ced50d3d692a80748ff26b6257cbf5)), refs [#1212](https://github.com/martinfrancois/seizurecheck/issues/1212)
* **decode:** show the right part in the stills of a video whose crop moves ([90cf3d9](https://github.com/martinfrancois/seizurecheck/commit/90cf3d9bbdf60ad7937b44d576097de8208ab857)), refs [#1029](https://github.com/martinfrancois/seizurecheck/issues/1029)
* **release:** name the authors of libm and mimalloc in the licence list ([8d5eeda](https://github.com/martinfrancois/seizurecheck/commit/8d5eeda1f86e94a466336e92319badb21c78d379)), refs [#1162](https://github.com/martinfrancois/seizurecheck/issues/1162)
* **report:** name the header of the picture as the origin of the field order ([c4a3186](https://github.com/martinfrancois/seizurecheck/commit/c4a3186eef8a83280a8f5e8867abf0187a18c874))


### Performance Improvements

* allocate with mimalloc in the Linux programs of a release ([29f937c](https://github.com/martinfrancois/seizurecheck/commit/29f937c9aa09f8e39a202b135f03c7612577c93f)), refs [#697](https://github.com/martinfrancois/seizurecheck/issues/697)
* **cli:** check patterns in the faster way with little more memory ([5e10c35](https://github.com/martinfrancois/seizurecheck/commit/5e10c35a377447c8d10d22b070aa9ba63d130386))
* **cli:** end long checks some seconds sooner with the marks and the report side by side ([#1201](https://github.com/martinfrancois/seizurecheck/issues/1201)) ([fbb92b7](https://github.com/martinfrancois/seizurecheck/commit/fbb92b7b4fc48845b39e02139fedc3b0d4b480ec))
* **cli:** keep every report picture that waits on the disk, so none is decoded twice ([#1170](https://github.com/martinfrancois/seizurecheck/issues/1170)) ([26eef63](https://github.com/martinfrancois/seizurecheck/commit/26eef6371a7b94999abbd98b3e8765df381e8bb8))
* **cli:** read the pictures of the HTML report side by side ([#1187](https://github.com/martinfrancois/seizurecheck/issues/1187)) ([d553123](https://github.com/martinfrancois/seizurecheck/commit/d553123797ecf408340dc7a0f218593c63e6973a))
* **cli:** take the fingerprint of the file beside the analysis ([#1098](https://github.com/martinfrancois/seizurecheck/issues/1098)) ([7743032](https://github.com/martinfrancois/seizurecheck/commit/7743032ff7186387bfb68e4da7a2012ee74118a5)), refs [#1009](https://github.com/martinfrancois/seizurecheck/issues/1009)
* compute the fingerprint almost twice as fast on ARM64 servers with a Neoverse N2 ([8d9e2e7](https://github.com/martinfrancois/seizurecheck/commit/8d9e2e75b9fe651d49e45d18e182f5a7a8bfc12b)), refs [#1064](https://github.com/martinfrancois/seizurecheck/issues/1064)
* **core:** add up the cells of moving flashes in a seventh less time ([#1149](https://github.com/martinfrancois/seizurecheck/issues/1149)) ([f23e1a7](https://github.com/martinfrancois/seizurecheck/commit/f23e1a765a3ff11991feefc11d2f666a64124050))
* **core:** count a flashing frame in blocks of 64 pixels ([#1085](https://github.com/martinfrancois/seizurecheck/issues/1085), [#1093](https://github.com/martinfrancois/seizurecheck/issues/1093)) ([1c0fc55](https://github.com/martinfrancois/seizurecheck/commit/1c0fc5522a1b09601354f3660ebe435bc29ca938))
* **core:** filter fine patterns 64 pixels at a time at every common picture size ([#1062](https://github.com/martinfrancois/seizurecheck/issues/1062)) ([f5313d3](https://github.com/martinfrancois/seizurecheck/commit/f5313d3f8bab6f81249119f4a3ffc451af080334)), refs [#1020](https://github.com/martinfrancois/seizurecheck/issues/1020)
* **core:** find the edges of eight lines without a branch ([ba0cd0e](https://github.com/martinfrancois/seizurecheck/commit/ba0cd0e6e0fb5d87ffa08d8412cefed5febd474b))
* **core:** give the memory of a busy scene back during the first pass ([#1202](https://github.com/martinfrancois/seizurecheck/issues/1202)) ([55155e0](https://github.com/martinfrancois/seizurecheck/commit/55155e029c218fcf53c8d2ceadc80a0fe97ab65d))
* **core:** halve the processor time of 30 fps video by analysing its frames in groups ([#1102](https://github.com/martinfrancois/seizurecheck/issues/1102)) ([c90a0c1](https://github.com/martinfrancois/seizurecheck/commit/c90a0c1ba819bc6c0523143dfb6fd9f91382e3b8)), refs [#1019](https://github.com/martinfrancois/seizurecheck/issues/1019)
* **core:** keep a flash that can only draw a warning in its batch ([#1067](https://github.com/martinfrancois/seizurecheck/issues/1067)) ([593811f](https://github.com/martinfrancois/seizurecheck/commit/593811f6d1f62a2f1cf7d527ed8f95d275a398f5)), refs [#1015](https://github.com/martinfrancois/seizurecheck/issues/1015)
* **core:** keep the last frames of a batch in the planes the next one reads ([#1188](https://github.com/martinfrancois/seizurecheck/issues/1188)) ([529f6ac](https://github.com/martinfrancois/seizurecheck/commit/529f6acd8aacb6bde1349b94d1f6ce6b8166ed84))
* **core:** let the map of the flashes read the runs the count starts ([#1079](https://github.com/martinfrancois/seizurecheck/issues/1079)) ([27872b5](https://github.com/martinfrancois/seizurecheck/commit/27872b54746ec06c4bdddc5ffd24f634e85830c3)), refs [#1075](https://github.com/martinfrancois/seizurecheck/issues/1075)
* **core:** let the replay workers share one small store of map buffers ([#1198](https://github.com/martinfrancois/seizurecheck/issues/1198)) ([a03a5e5](https://github.com/martinfrancois/seizurecheck/commit/a03a5e567b5faa666f807ba0ec4d469994301969))
* **core:** look back at strong runs and shared pixels only where there are any ([#1091](https://github.com/martinfrancois/seizurecheck/issues/1091)) ([eefe3bb](https://github.com/martinfrancois/seizurecheck/commit/eefe3bb27d1a4c1697c25f3de87c5a4de631c759)), refs [#1087](https://github.com/martinfrancois/seizurecheck/issues/1087)
* **core:** look for the highest count of a failure only where it can rise ([#1065](https://github.com/martinfrancois/seizurecheck/issues/1065), [#1083](https://github.com/martinfrancois/seizurecheck/issues/1083), [#1092](https://github.com/martinfrancois/seizurecheck/issues/1092)) ([d2a4a7e](https://github.com/martinfrancois/seizurecheck/commit/d2a4a7e160386264a7642fafdd42e32c3d1eed16)), refs [#1030](https://github.com/martinfrancois/seizurecheck/issues/1030)
* **core:** measure the luminance of two models with named instructions ([#1165](https://github.com/martinfrancois/seizurecheck/issues/1165)) ([4db3882](https://github.com/martinfrancois/seizurecheck/commit/4db38821e49008a918f1190854776456f3126089))
* **core:** measure the rectangle of a frame near the limit only where a warning needs it ([#1171](https://github.com/martinfrancois/seizurecheck/issues/1171)) ([79e8a14](https://github.com/martinfrancois/seizurecheck/commit/79e8a144c6f4b9b1ace11e03ce0cfc0ac8bd4dad))
* **core:** note where weak runs start instead of searching back for it ([#1164](https://github.com/martinfrancois/seizurecheck/issues/1164)) ([21839aa](https://github.com/martinfrancois/seizurecheck/commit/21839aa51039cf71aa1b126b2f7f58c041c40743))
* **core:** read a failure's highest count instead of counting it again ([#1167](https://github.com/martinfrancois/seizurecheck/issues/1167)) ([ad806a5](https://github.com/martinfrancois/seizurecheck/commit/ad806a581f87c6e18d9274cca75d05f6ecc51fda))
* **core:** read every line at once where the search before needed them ([#1172](https://github.com/martinfrancois/seizurecheck/issues/1172)) ([f7f9ac1](https://github.com/martinfrancois/seizurecheck/commit/f7f9ac168b85959a46074cf5083904c1f629dee0))
* **core:** replay the patterns two frames at a time and read on meanwhile ([#1196](https://github.com/martinfrancois/seizurecheck/issues/1196)) ([0d9415e](https://github.com/martinfrancois/seizurecheck/commit/0d9415eac8d0c21aad3a0d94f373c82934f00703))
* **core:** share the threads of the replay equally on 24 to 30 threads ([#1191](https://github.com/martinfrancois/seizurecheck/issues/1191)) ([d9f3ece](https://github.com/martinfrancois/seizurecheck/commit/d9f3ece09edd4916c2ba45d1a5e27b8f45fee177))
* **core:** shorten the work of the first pass that runs on one thread ([#1190](https://github.com/martinfrancois/seizurecheck/issues/1190)) ([4d71b09](https://github.com/martinfrancois/seizurecheck/commit/4d71b09e1ddceea64ca73efe15fae51b56a47a82))
* **core:** skip the quick red proof where it can spare little ([7f93b54](https://github.com/martinfrancois/seizurecheck/commit/7f93b541bdc67fffaeacb5748cb8bff9c6e18407))
* **core:** take half off the time for the maps of where a video flashes ([#1116](https://github.com/martinfrancois/seizurecheck/issues/1116)) ([9fa37fe](https://github.com/martinfrancois/seizurecheck/commit/9fa37fe336daea0a42a26fed6db2c82ba4ff27a9))
* **core:** take up to 5% off the processor time with a cheaper first test for red ([#1163](https://github.com/martinfrancois/seizurecheck/issues/1163)) ([320b582](https://github.com/martinfrancois/seizurecheck/commit/320b58267d80f33661b069abb655b1eace93aa61))
* **core:** test the tiles of the pattern check in vectors ([#1115](https://github.com/martinfrancois/seizurecheck/issues/1115)) ([b76ee4f](https://github.com/martinfrancois/seizurecheck/commit/b76ee4f07d63a1d35b39f85c627dd1ca6d499b26))
* free the buffers of the first pass before the patterns are replayed ([#1199](https://github.com/martinfrancois/seizurecheck/issues/1199)) ([3040516](https://github.com/martinfrancois/seizurecheck/commit/30405167cdd99dcf62b8a4faf3ad3707f2b0181e))
* hold fewer frames and one layout of strengths in the first pass ([#1194](https://github.com/martinfrancois/seizurecheck/issues/1194)) ([92ae961](https://github.com/martinfrancois/seizurecheck/commit/92ae961a56d69439ba7a7466818f10d9f6affefc))
* hold less of a long film in memory while its patterns are checked ([#1169](https://github.com/martinfrancois/seizurecheck/issues/1169)) ([83d81aa](https://github.com/martinfrancois/seizurecheck/commit/83d81aa2df94e60e99ed86664e075fa02ef78566))
* keep the last frame of a pattern failure while its frames are replayed ([#1101](https://github.com/martinfrancois/seizurecheck/issues/1101)) ([9d6f6ba](https://github.com/martinfrancois/seizurecheck/commit/9d6f6bab983d299f0e74b0c200079e796a6f19d1)), refs [#1097](https://github.com/martinfrancois/seizurecheck/issues/1097)
* **report:** compress the still frames of the HTML report 25 times faster ([#1060](https://github.com/martinfrancois/seizurecheck/issues/1060)) ([b913361](https://github.com/martinfrancois/seizurecheck/commit/b913361f6d9914b09a631d459ed7398d39987ea9)), refs [#1056](https://github.com/martinfrancois/seizurecheck/issues/1056)
* **report:** write the HTML report of a long film in up to half the time ([#1166](https://github.com/martinfrancois/seizurecheck/issues/1166)) ([eac5e9b](https://github.com/martinfrancois/seizurecheck/commit/eac5e9b9681d349ccae669589ce1b3488fb3f170))
* use the planes of a dropped frame again ([#1059](https://github.com/martinfrancois/seizurecheck/issues/1059)) ([015b2e0](https://github.com/martinfrancois/seizurecheck/commit/015b2e0127354c8f613549c769ac54bffc722422))


### Documentation

* correct four pages for the release of version 1.0.0 ([bbff2d6](https://github.com/martinfrancois/seizurecheck/commit/bbff2d6d4d4eb7bb6fd3386a38dbde88ce4ce715))

## [0.7.1](https://github.com/martinfrancois/seizurecheck/compare/v0.7.0...v0.7.1) (2026-12-26)


### Bug Fixes

* **core:** ask a late start for its history one frame earlier ([7f15a83](https://github.com/martinfrancois/seizurecheck/commit/7f15a8395ef4dd5351bf1ef80b2a2b29b7d8f3f9))
* **core:** check a late start of the detailed pattern reading in each stretch ([4d5ed98](https://github.com/martinfrancois/seizurecheck/commit/4d5ed981d746cbed32656b8581b8dac1c9781fef)), refs [#1028](https://github.com/martinfrancois/seizurecheck/issues/1028)
* **core:** keep the warning for an uncounted pattern when pictures repeat ([4af8de0](https://github.com/martinfrancois/seizurecheck/commit/4af8de029e70fa731bb035e6f566bbc49649b2ce)), refs [#1107](https://github.com/martinfrancois/seizurecheck/issues/1107)

## [0.7.0](https://github.com/martinfrancois/seizurecheck/compare/v0.6.0...v0.7.0) (2026-12-25)


### Bug Fixes

* **cli:** count the other fields of a stated screen in the memory estimates ([61fa10e](https://github.com/martinfrancois/seizurecheck/commit/61fa10e8df14775ddea72116eb57dc680d88216b)), refs [#825](https://github.com/martinfrancois/seizurecheck/issues/825)
* **cli:** keep the verdict and the reports on a full disk ([4a79791](https://github.com/martinfrancois/seizurecheck/commit/4a797911ac1c4e58bf32e19b6a897c59dbca180c)), refs [#998](https://github.com/martinfrancois/seizurecheck/issues/998)
* **cli:** limit the frames decoded ahead in bytes ([e2a2342](https://github.com/martinfrancois/seizurecheck/commit/e2a2342adf365cdba4de28c39f70861664ca7bce))
* **cli:** warn of memory only below 3.3 GB at 1080p and 12.5 GB at 4K ([f59658c](https://github.com/martinfrancois/seizurecheck/commit/f59658ce85f0fe2daf31426f8e1e4c23021b130f))
* **core:** check strong coloured flashing as fast with more memory ([a59fe4d](https://github.com/martinfrancois/seizurecheck/commit/a59fe4d91363547637ecd4bede62b9ac57d73b72)), refs [#956](https://github.com/martinfrancois/seizurecheck/issues/956)


### Performance Improvements

* **core:** count a failure without a look into a map for each pixel ([719f3be](https://github.com/martinfrancois/seizurecheck/commit/719f3be2d8e6de7438f7f674f0cf348ca7b6f181)), refs [#990](https://github.com/martinfrancois/seizurecheck/issues/990)
* **core:** share the red histories of pixels that turned together ([2423eee](https://github.com/martinfrancois/seizurecheck/commit/2423eeed70aad63bb2e2011882b001ad2990821f))
* cut full 1080p all-six feature-film peak RSS by 59.5% (20.42 GiB to 8.27 GiB) ([#994](https://github.com/martinfrancois/seizurecheck/issues/994)) ([4eb6cd0](https://github.com/martinfrancois/seizurecheck/commit/4eb6cd07219a346b1886ab417bc377db89dccbd1))
* decode ProRes on several threads ([52869ea](https://github.com/martinfrancois/seizurecheck/commit/52869ea44d5729f2cfaa5eaeabadbbf3ba007eae))


### Documentation

* give the film times and the Linux memory peaks of version 0.7.0 ([144222f](https://github.com/martinfrancois/seizurecheck/commit/144222f5b72930d9cd5b0a34132506cc88e6aafd))

## [0.6.0](https://github.com/martinfrancois/seizurecheck/compare/v0.5.0...v0.6.0) (2026-12-24)


### ⚠ BREAKING CHANGES

* a warning of the JSON report can have the new kind large_in_view, in schema version 4.0, and every warning has the new field solid_angle. It gives how much of the view the flash covers and the most that is not large, in steradians, and is null for every other kind. No verdict changes. A reader that refuses unknown fields or kinds must accept both, and Rust code that builds a Warning of seizurecheck-report must set the field.
* each rule set of the JSON report has the new field largest_flash_areas, in schema version 4.0. It is null where the rule set does not measure this area, as under WCAG 2.3.1 and the Trace Center 2024 proposal, and otherwise a list with at most one entry for luminance flashes and one for red flashes. The schema says which flashing the list leaves out. A reader that refuses unknown fields must accept the field, and Rust code that builds a RuleSetResult of seizurecheck-report must set it.
* **core:** a video that passed the NHK/JBA guideline can now fail it. Inversions of the picture count toward the limit for scene changes however long each one takes, where they had to be as quick as a cut before. The rule set lists this reading as the interpretation an-inversion-counts-however-long-it-takes, and a failure that rests on it names it. No failure turns into a pass, and the other rule sets keep their verdicts.
* in seizurecheck-report the RuleSetResult has the new field flash_map, and the functions that write the HTML report take the frame of the maps.
* in the Rust crates StatedViewingCondition::distance returns a Distance, which is one length or a range, and ViewingCondition::Stated of the report has the new field farthest_viewing_distance_mm.
* **cli:** the library of the package seizurecheck-cli is called `seizurecheck`, and the text of `NoVerdict` no longer starts with the name of the program.
* **report:** the JSON report has other names and always every field. A program that reads one of these has to change:
    - In `transition_counts`, `end` is now `until`.
    - In a `relaxed_duration` limit, `since` is `first_transition` and `until` is `last_transition`.
    - `presentation`, `other_windows`, `also_measured_with`, `stated_gamma`, `red_transition`, `found_in` and `measured_with` are always there, null or empty where they were left out.
    - Under `presentation`, `spatial-bob-repeat` is now `spatial_bob_repeat`.
    - Under `presentation`, `top-field-first` is now `top_field_first`.
    - Under `presentation`, `bottom-field-first` is now `bottom_field_first`.
    - Under `presentation`, `decoder-output` is now `decoder_output`.
    - Under `presentation`, `avi-stream-header` is now `avi_stream_header`.
    - Under `presentation`, `mpeg2-sequence` is now `mpeg2_sequence`.
    - Under `presentation`, `h264-vui` is now `h264_vui`.
    - Under `presentation`, `mxf-edit-rate` is now `mxf_edit_rate`.
    - Under `presentation`, `mp4-sample-table` is now `mp4_sample_table`.
    - Under `presentation`, `caller-declared` is now `caller_declared`.
    - Under `presentation`, `whole-picture` is now `whole_picture`.
* **report:** the JSON report has `not_covered` instead of `not_checked` and `fields_not_measured`. Read the `id` of each entry.
* **decode:** `seizurecheck_decode::Options` has the new field `picture_size`, and `Notes` has `enlarged_frames` and `pixels_made_square`. A program that builds one without `..Default::default()` has to name them. `picture_size: None` reads a file at the size of its first picture.
* **decode:** an animated WebP or AVIF without colour tags is measured as sRGB instead of as television, so its verdict can change in either direction. The analysis version of each rule set goes up by one.
* **decode:** JPEG 2000 with 4:4:4 chroma or R'G'B' outside MXF gets no verdict where neither a JP2 header nor the matrix of R'G'B' says what the samples are, as in a MOV file that FFmpeg wrote with `-format j2k`. Neither does JPEG 2000 with a palette. Export the video in another format, such as ProRes in MOV, and check that. Where the JP2 header says what the samples are, a verdict can change, for example from pass to fail, because seizurecheck read Y'CbCr as R'G'B' before. Check such files again.
* **decode:** an H.264 stream with a field picture that has no other field of its frame gets no verdict, whether the field was lost or never coded. That includes a recording that stops between two fields.
* The messages of `AnalysisError::Format`, `DecodeError::Frame` and `PresentationError::Frame` no longer hold the cause: print the chain of `source()`. `AnalysisError::ThreadsNotStarted` has the field `reason`, and `AnalysisError` is no longer `Copy`.
* **core:** `Analyzer::limit_to`, `Analyzer::with_threads` and `AnalysisError::TimeRangeAfterTheFirstFrame` are gone. Give the range, the margins and the threads to `Analyzer::with_options` in `AnalyzerOptions`; `Analyzer::new` stays for a whole video on one thread. `ParallelAnalyzer::new`, `limit_to`, `keep_recent`, `set_pattern_workers` and `set_queue_capacity` became fields of `ParallelOptions`, which `ParallelAnalyzer::with_options` takes.
* `--rule-set` replaces `--standard`, and four identifiers change on the command line and in the JSON report, whose `schema_version` is now 4.0: `itu-r-bt1702-3` is `itu-r-bt1702`, `ofcom-annex-1` is `ofcom`, `trace-2024` is `trace` and `nhk-jba-2020` is `nhk-jba`. Scripts that select rule sets or look one up in a report must use the new names.
* **cli:** `--memory-mb` is gone. Write `--memory 4GB` or `--memory 4000MB` in place of `--memory-mb 4000`. The unit is required.
* **cli:** a run that could not finish exits with 3 instead of 2, for example after a wrong option, a missing file, a report that cannot be written, too little memory or an internal error. A script that tests for exactly 2 to find runs without a verdict must also test for 3, or treat every code above 1 as no verdict.
* **cli:** a run whose reader of standard output stops early exits with 0 or 1, the code of its verdict, instead of 2, and keeps its reports. A script that took exit code 2 as the sign of a closed pipe must look at the program that reads the output instead.

### Features

* check a range of viewing distances ([1f55601](https://github.com/martinfrancois/seizurecheck/commit/1f556011a2ccb7ca4b77d28d0d317e8085523bd4)), refs [#606](https://github.com/martinfrancois/seizurecheck/issues/606)
* **cli:** check a file with one library function ([6668f40](https://github.com/martinfrancois/seizurecheck/commit/6668f4009c7b4163d28e64ffa070fb9ab278e67a)), refs [#463](https://github.com/martinfrancois/seizurecheck/issues/463)
* **cli:** check reference clips built into the program with --self-test ([d5f7822](https://github.com/martinfrancois/seizurecheck/commit/d5f78228322c710f26843e2b316d18d44d542acd)), refs [#597](https://github.com/martinfrancois/seizurecheck/issues/597)
* **cli:** state the memory limit with its unit ([ea24b0b](https://github.com/martinfrancois/seizurecheck/commit/ea24b0bd1d786030d1f964a8dcb8c7d62983993e)), refs [#581](https://github.com/martinfrancois/seizurecheck/issues/581)
* **cli:** tell a refused file from a run that could not finish ([9a51122](https://github.com/martinfrancois/seizurecheck/commit/9a51122d0a4c07f481dfb40ea20140cb7fe28133)), refs [#410](https://github.com/martinfrancois/seizurecheck/issues/410)
* **core:** report the highest count of a flash failure ([638f518](https://github.com/martinfrancois/seizurecheck/commit/638f518eaee0c19be16243ba6c4f5a414291ae80)), refs [#431](https://github.com/martinfrancois/seizurecheck/issues/431)
* **decode:** analyse a video whose picture size changes partway ([71a61dc](https://github.com/martinfrancois/seizurecheck/commit/71a61dc40ee21792a31c8046b8357d1238e2cebc)), refs [#475](https://github.com/martinfrancois/seizurecheck/issues/475)
* map where the picture flashes ([161ac2a](https://github.com/martinfrancois/seizurecheck/commit/161ac2a2e786f4bd1316c9ec7e84b04a2d9c8b7b)), refs [#596](https://github.com/martinfrancois/seizurecheck/issues/596)
* name rule sets by document and rule, and select them with --rule-set ([510a620](https://github.com/martinfrancois/seizurecheck/commit/510a620dea86674dceebc7c9712f31f3d1666e4a)), refs [#583](https://github.com/martinfrancois/seizurecheck/issues/583)
* **report:** count the interpretations in the JSON report ([b37f8cf](https://github.com/martinfrancois/seizurecheck/commit/b37f8cf86377c6c5a16d253b1225a5ca1183576a)), refs [#600](https://github.com/martinfrancois/seizurecheck/issues/600)
* **report:** give one list with ids of everything a pass leaves out ([6029cf3](https://github.com/martinfrancois/seizurecheck/commit/6029cf397e2e00868d6bd7998aec025aa4eead5e)), refs [#928](https://github.com/martinfrancois/seizurecheck/issues/928)
* **report:** say which frame an end is and write every field ([c82735f](https://github.com/martinfrancois/seizurecheck/commit/c82735f09d9f973756ea1b358619802213619c7c)), refs [#929](https://github.com/martinfrancois/seizurecheck/issues/929)
* say how large a flash came within the area limit ([491b80b](https://github.com/martinfrancois/seizurecheck/commit/491b80b9682fc6cb0e2a6d861e94f3b500e3375f))
* warn of a flash within the area limit that is large in the view ([a44faa1](https://github.com/martinfrancois/seizurecheck/commit/a44faa11077a5ef0c4756edf0305f172b1380481))


### Bug Fixes

* **cli:** keep the verdict when the reader of the output stops early ([32b6dbc](https://github.com/martinfrancois/seizurecheck/commit/32b6dbcf7d88046a126c6ee891e5e9b275a5c68b)), refs [#569](https://github.com/martinfrancois/seizurecheck/issues/569)
* **core:** count an NHK/JBA inversion however long it takes ([7311d32](https://github.com/martinfrancois/seizurecheck/commit/7311d321883ba9969c9c1efbea446f291197e675))
* **core:** give NHK/JBA its own pattern result after a shared scan ([9d16c33](https://github.com/martinfrancois/seizurecheck/commit/9d16c33b1f50f4aad0f1f020ab209355ff8c1f45)), refs [#949](https://github.com/martinfrancois/seizurecheck/issues/949)
* **core:** keep an NHK/JBA pattern edge in a shared scan ([74c0680](https://github.com/martinfrancois/seizurecheck/commit/74c0680a6c12517a291d68436c2c88af1190826e)), refs [#976](https://github.com/martinfrancois/seizurecheck/issues/976)
* **core:** treat two equal luminances as no change under any limit ([755b8ea](https://github.com/martinfrancois/seizurecheck/commit/755b8ea0652a5902f00161f6c52fcbe47ca7d821)), refs [#637](https://github.com/martinfrancois/seizurecheck/issues/637)
* **decode:** follow an H.264 order count that starts again at the start ([a4aa2cf](https://github.com/martinfrancois/seizurecheck/commit/a4aa2cfeaffad3ed752dc317705aba3c93c2bed1)), refs [#900](https://github.com/martinfrancois/seizurecheck/issues/900)
* **decode:** measure an animated image without colour tags as sRGB ([7410f44](https://github.com/martinfrancois/seizurecheck/commit/7410f447a812c49dea238edd1288bb03743a25f5)), refs [#885](https://github.com/martinfrancois/seizurecheck/issues/885)
* **decode:** refuse an H.264 field without the other field of its frame ([48e9ecb](https://github.com/martinfrancois/seizurecheck/commit/48e9ecbb112923e28e1a3a07731e44c241a45c60)), refs [#893](https://github.com/martinfrancois/seizurecheck/issues/893)
* **decode:** refuse JPEG 2000 that does not say whether it is R'G'B' ([d95fbd6](https://github.com/martinfrancois/seizurecheck/commit/d95fbd67c3a0505f88b2e40aad70b394479ef7a5)), refs [#898](https://github.com/martinfrancois/seizurecheck/issues/898)
* name the cause of an error once, and why threads did not start ([925caec](https://github.com/martinfrancois/seizurecheck/commit/925caec39965c337e1fe747ef80cea7614495b86)), refs [#465](https://github.com/martinfrancois/seizurecheck/issues/465)


### Code Refactoring

* **cli:** call the library seizurecheck and let it name settings ([737a299](https://github.com/martinfrancois/seizurecheck/commit/737a299d13d0f09889fcf2d2cf4c432e956faa3c))
* **core:** set an analysis up in one call ([3ae6ef3](https://github.com/martinfrancois/seizurecheck/commit/3ae6ef3e81cd6be64454d42dac246ffc732accf9)), refs [#467](https://github.com/martinfrancois/seizurecheck/issues/467)

## [0.5.0](https://github.com/martinfrancois/seizurecheck/compare/v0.4.0...v0.5.0) (2026-12-24)


### ⚠ BREAKING CHANGES

* **core:** Ofcom lists ofcom-pacing-follows-from-the-count in place of pacing-follows-from-the-count. An Ofcom failure whose leading edges are far enough apart in one direction only no longer rests on nine-frames-are-360-ms. In the library, LenientReading gains LeadingEdgesApart, and RuleSet::leading_edges_apart replaces leading_edges_frames_apart. The analysis versions of ITU-R and Ofcom are 6.
* **decode:** JPEG 2000 with 4:4:4 chroma or R'G'B' gets no verdict where the header of an MXF file does not say which it is, or another container states a matrix of Y'CbCr. JPEG 2000 with a picture for each field, with 11, 13 or 15 bits a sample in Y'CbCr, or in MXF with a component beside its colours, gets none either. Export the video in another format, such as ProRes in MOV, and check that. A verdict can also change, from a pass to a fail or the other way, where the colours of a JPEG 2000 file were read wrongly before.
* **decode:** DNxHD and DNxHR video with 4:4:4 chroma, such as DNxHR 444, no longer gets a verdict. Export the video from the program that made it in another format, such as ProRes 4444, and check that.
* **decode:** two kinds of H.264 and HEVC video that could get a verdict before get none now. One is a track whose edit list shows pictures from before the first one that decoding can start at. The other is a stream without any picture that decoding can surely start at. Export the whole video again from the program that made it, and check that.
* **report:** the JSON report has schema version 3.0. For an animated image `video.duration` is the length of one pass. The length that was analysed is in the new `video.loop_duration`. Each time has a new field `pass`, which is null for a file that does not loop.
* Callers constructing a Failure of seizurecheck-report must set red_transition. Supply the evidence or its unavailable reason for a red flash and None for any other failure.
* **core:** videos with a flash on a moving object that passed now fail. The library's `Limit` and the limits of the JSON report gain `moving_flashes`, and the analysis version of every rule set goes up. A program that matches on every `Limit` has to handle `MovingFlashes`, and one that reads the JSON report has to accept `moving_flashes`.
* **core:** `WarningKind` of `seizurecheck-core` and of `seizurecheck-report` has the new variant `MovingFlash`. A program that matches every variant has to handle it.

### Features

* **core:** fail a flash that moves across the picture ([3d9cd88](https://github.com/martinfrancois/seizurecheck/commit/3d9cd8884dc903647d61243f9f0ab1922a96d992))
* **core:** warn of a possible flash on a moving object ([5a8a0ab](https://github.com/martinfrancois/seizurecheck/commit/5a8a0abaf7e2ec4d519fd696e51bf2a32c28d8fe))
* report both endpoint luminances of a red transition ([54db232](https://github.com/martinfrancois/seizurecheck/commit/54db232062244bd2da3ca9f8c3252e975530fea2)), refs [#426](https://github.com/martinfrancois/seizurecheck/issues/426)
* **report:** give the length of an animated image and the pass of each time ([7175075](https://github.com/martinfrancois/seizurecheck/commit/717507501895909710eca8ef33ba9702aaeebe97)), refs [#412](https://github.com/martinfrancois/seizurecheck/issues/412)
* **report:** mark the pixels over the limit at a failure's first frame ([9ccf083](https://github.com/martinfrancois/seizurecheck/commit/9ccf083f7e0f820ad021bd58a4b3f289cca84a6d)), refs [#457](https://github.com/martinfrancois/seizurecheck/issues/457)
* **report:** name the stricter side every failure of a fail rests on ([fdf393c](https://github.com/martinfrancois/seizurecheck/commit/fdf393cf28bfd0a23f89980166d7b8a335512d5a)), refs [#384](https://github.com/martinfrancois/seizurecheck/issues/384)
* **report:** show the first and last frames of each failure ([6b5b234](https://github.com/martinfrancois/seizurecheck/commit/6b5b23417b4076c8c4e9f545a59c0b602cbd8ede))


### Bug Fixes

* **cli:** estimate the memory of today's analysis ([32bb161](https://github.com/martinfrancois/seizurecheck/commit/32bb161a7146771bdf8f1112ca0e46e0cfbc1c55)), refs [#926](https://github.com/martinfrancois/seizurecheck/issues/926)
* **core:** count a displayed stripe pulse during a pan ([9f8b65f](https://github.com/martinfrancois/seizurecheck/commit/9f8b65f73cbb5f1fd576718821576d0e43b9b7b1)), refs [#299](https://github.com/martinfrancois/seizurecheck/issues/299)
* **core:** count short ISO flash bursts before and after merging ([1303330](https://github.com/martinfrancois/seizurecheck/commit/1303330406b77a3774b2fa487fb0ccfe15218822)), refs [#429](https://github.com/martinfrancois/seizurecheck/issues/429)
* **core:** date gentle flashing from its first change in batches at every width ([f1052b3](https://github.com/martinfrancois/seizurecheck/commit/f1052b362af404475668f265b653bd049fd177d6)), refs [#897](https://github.com/martinfrancois/seizurecheck/issues/897)
* **core:** end the sharing of runs when only one counter starts ([64f19e3](https://github.com/martinfrancois/seizurecheck/commit/64f19e359f55695023f7470ed29decad697c522a)), refs [#925](https://github.com/martinfrancois/seizurecheck/issues/925)
* **core:** fail red areas that turn in step on any number of threads ([0895396](https://github.com/martinfrancois/seizurecheck/commit/08953966596500b61b4a74ae3ea0d2b8326aa37d)), refs [#870](https://github.com/martinfrancois/seizurecheck/issues/870)
* **core:** fail single rows that go a pixel opposite ways ([b81a782](https://github.com/martinfrancois/seizurecheck/commit/b81a782a63383319f4882168fd6e74c8964c56e6)), refs [#312](https://github.com/martinfrancois/seizurecheck/issues/312)
* **core:** fail woven red areas on any number of threads ([c627875](https://github.com/martinfrancois/seizurecheck/commit/c6278752869c6d185cdc1f4141a56bc30fd2a579)), refs [#884](https://github.com/martinfrancois/seizurecheck/issues/884)
* **core:** find bright stripes in their first frame for NHK/JBA ([90e983c](https://github.com/martinfrancois/seizurecheck/commit/90e983c9d4d14b0a8279bec1b43926e27121a8d5)), refs [#943](https://github.com/martinfrancois/seizurecheck/issues/943)
* **core:** forget a run after a pause once it has left the window of a batch ([6befc45](https://github.com/martinfrancois/seizurecheck/commit/6befc455bf646548d97a6ce308d8d9223c89e553)), refs [#918](https://github.com/martinfrancois/seizurecheck/issues/918)
* **core:** forget grey changes that left the counting window ([e0f0e85](https://github.com/martinfrancois/seizurecheck/commit/e0f0e851b2f061ce7794721b1f95561265ed0f22)), refs [#936](https://github.com/martinfrancois/seizurecheck/issues/936)
* **core:** measure every part near the limit in a batch ([515c829](https://github.com/martinfrancois/seizurecheck/commit/515c829527ca79025e793cb55f6eb0c95ced9c1a)), refs [#931](https://github.com/martinfrancois/seizurecheck/issues/931)
* **core:** name the leading-edge allowance a failure rests on ([bf2d78b](https://github.com/martinfrancois/seizurecheck/commit/bf2d78bc49e8bb1f8b5f4673143efd2adf6f6db2)), refs [#418](https://github.com/martinfrancois/seizurecheck/issues/418)
* **core:** name the red flash definition in the WCAG edition ([7146840](https://github.com/martinfrancois/seizurecheck/commit/71468403fa94136c4444f0838eb7d1b795810d88)), refs [#585](https://github.com/martinfrancois/seizurecheck/issues/585)
* **core:** name the television reading of a Trace verdict on SDR video ([b2b6835](https://github.com/martinfrancois/seizurecheck/commit/b2b683517a1e4d71c94b421ba2d20802f80fc8f4)), refs [#473](https://github.com/martinfrancois/seizurecheck/issues/473)
* **core:** start a red change where the held colour ends ([0695801](https://github.com/martinfrancois/seizurecheck/commit/0695801994abcdf3da2fc4806e695dc3e61f61c6)), refs [#938](https://github.com/martinfrancois/seizurecheck/issues/938)
* **core:** warn on prolonged flashing in small areas ([71b5d0b](https://github.com/martinfrancois/seizurecheck/commit/71b5d0b9d9807339027b8a558a5977885b2a2c66)), refs [#444](https://github.com/martinfrancois/seizurecheck/issues/444)
* **core:** warn on prolonged red flashes ([65c5d7c](https://github.com/martinfrancois/seizurecheck/commit/65c5d7c50c5b97a1d23289273c2d8171d90a4ef1)), refs [#556](https://github.com/martinfrancois/seizurecheck/issues/556)
* **decode:** analyse an H.264 or HEVC recording from its first random access picture ([86c7691](https://github.com/martinfrancois/seizurecheck/commit/86c76913d3edaebe4acc4912c4850ef52a97799e)), refs [#407](https://github.com/martinfrancois/seizurecheck/issues/407)
* **decode:** count the pictures FFmpeg drops where an HEVC sequence starts ([16d9be7](https://github.com/martinfrancois/seizurecheck/commit/16d9be7ba87efe067776fee794607660532a245d)), refs [#867](https://github.com/martinfrancois/seizurecheck/issues/867)
* **decode:** cover DNxHD and DNxHR and refuse 4:4:4 chroma ([a1f5cb4](https://github.com/martinfrancois/seizurecheck/commit/a1f5cb42de91add5a25f16727185753649d64a03)), refs [#588](https://github.com/martinfrancois/seizurecheck/issues/588)
* **decode:** read JPEG 2000 in MXF as its track describes it ([bdcdf2e](https://github.com/martinfrancois/seizurecheck/commit/bdcdf2e884fa788ce1ff2968b093a955e93d0c77)), refs [#589](https://github.com/martinfrancois/seizurecheck/issues/589)


### Performance Improvements

* **core:** bring film_speed and core benchmarks below 100% of baseline ([#933](https://github.com/martinfrancois/seizurecheck/issues/933)) ([3120a9f](https://github.com/martinfrancois/seizurecheck/commit/3120a9f9ba069da1388a14c505040f2ffb12c928))
* **core:** vectorize flash continuations and streamline moving-flash cells ([dde1aae](https://github.com/martinfrancois/seizurecheck/commit/dde1aae43b9c3dde8da79037b7a37cddca47ac79))

## [0.4.0](https://github.com/martinfrancois/seizurecheck/compare/v0.3.0...v0.4.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* **decode:** An H.264 file whose selected picture set and replacement sequence set give different visible rectangles now exits 2 without a verdict.
* **core:** Region::Window in seizurecheck-core has a new also_stated field. Supply an empty slice for no additional fields or match with `..`. Callers constructing a RuleSetResult in seizurecheck-report must supply other_windows, an empty Vec for none.
* **core:** windows and area limits change wherever the 10 degree field is not a whole number of pixels, which is nearly every picture, so a verdict near the limit can change. The core library's Window gains a private field_pixels, so it is built with Window::whole instead of a struct literal. The report's WindowSize gains field_pixels, and the area limit of a window is now a share of the window's pixels rather than a round share. The analysis versions of WCAG 2.3.1 and the Trace proposal are 4 and 3, one above 0.3.0.
* **core:** The JSON field cycles_per_degree_from_farthest of a stripe period is now cycles_per_degree_at_coarse_end, and a screen stated by its diagonal now fills it. The report's schema_version goes to 2.0, from 1.0 in 0.3.0. Read the new name.
* **report:** Failure::pattern_found_in_words of the report library now takes the report's viewing condition and video, because its words depend on whether the page stretches the picture. Pass the viewing condition and the video that the report is built from, before they go into Report::new.
* **decode:** `PresentationIntervalOrigin` gains `H264Vui` in the Rust library and `h264-vui` in the JSON report. Match the new value in code that handles every origin. Check interlaced H.264 transport streams again: they may now fail on a flash between the fields.
* **decode:** a video of pixels that are not square is now analysed at the size a player shows it, so its verdicts and report can change. A pixel shape that stretches the picture more than 4 times, or that only a picture header states, now gets no verdict and exits with code 2. The interpretation `pixel-shape-not-applied` is gone. Every rule set's analysis version rises with it, to the numbers the turn a stream states also needs: ITU-R BT.1702, Ofcom, ISO 9241-391 and Trace 2024 to 3, WCAG 2.3.1 and NHK/JBA to 4.
* **decode:** a video whose pictures state a turn is now analysed turned, so its verdicts and report can change. A video that asks for two different turns now gets no verdict and exits with code 2. Every rule set's analysis version rises by one: ITU-R BT.1702, Ofcom, ISO 9241-391 and Trace 2024 to 3, WCAG 2.3.1 and NHK/JBA to 4.
* **report:** `seizurecheck_report::Video` gains the public field `timecode` and `seizurecheck_decode::VideoInfo` gains `start_timecode`. Code that builds them with a struct literal must set the new field. The summary gives each failure and warning a line with its frames, such as "frames 36–88 (53 frames)", and the "Video" line ends with the start timecode when the file states one. A script that reads the summary by line number must allow for the extra lines.
* **report:** `seizurecheck_report::Video` gains the public fields `frames`, `frame_rate`, `scan`, `codec`, `container` and `stream`, and `seizurecheck_decode::Notes` gains `frame_rate_held`. Code that builds them with a struct literal must set the new fields. The summary has one more line, labelled "Video", above the line labelled "Screen". A script that reads the summary by line number must skip it.
* a PNG that states a gamma is now measured with the power it states, on the sRGB curve and, where FFmpeg's tag names a display gamma for the value, with that gamma and on a television, so its verdicts and report can change. In the JSON report such a PNG states the transfer function `png-gamma-<value>`, for example `png-gamma-0.55556`, in place of `bt470m`, `bt470bg` or a refusal, its photometric model has the curve `png_gamma` with a `stated_gamma` field, the other displays are listed in `also_measured_with`, and each failure names its display in `measured_with`. Check such PNG files again, and handle the new transfer function and curve in code that reads the report.
* **decode:** A file whose container states other colour tags than its video stream, for example an MP4 retagged with `ffmpeg -c copy -color_trc ...`, or Motion JPEG that FFmpeg wrote with the BT.709 matrix, now exits 2 without a verdict. Give the container and the stream the same colour tags, for example by re-muxing with the stream's own tags, and check the file again.

### Features

* **report:** give each time its frame number and timecode ([#806](https://github.com/martinfrancois/seizurecheck/issues/806)) ([1b209e6](https://github.com/martinfrancois/seizurecheck/commit/1b209e626fa681ef563a125e0d38345776b08f56)), closes [#408](https://github.com/martinfrancois/seizurecheck/issues/408)
* **report:** state the frame count, frame rate, scan, codec and container ([#797](https://github.com/martinfrancois/seizurecheck/issues/797)) ([dd1138a](https://github.com/martinfrancois/seizurecheck/commit/dd1138a098e69bf35798fbbec6bbbcfa256e3846)), closes [#409](https://github.com/martinfrancois/seizurecheck/issues/409)


### Bug Fixes

* **cli:** measure interlaced fields on both displays for tagged gamma ([5a766cb](https://github.com/martinfrancois/seizurecheck/commit/5a766cb95082e0006a79764650e36bdfc655d86c)), closes [#789](https://github.com/martinfrancois/seizurecheck/issues/789)
* **cli:** name the field order a container states when the fields were measured in the other ([#795](https://github.com/martinfrancois/seizurecheck/issues/795)) ([c6aa2a3](https://github.com/martinfrancois/seizurecheck/commit/c6aa2a3cafbfa908b8c35d7610a9e034bdb6fb26)), closes [#618](https://github.com/martinfrancois/seizurecheck/issues/618)
* **core:** also measure a rectangle as tall as the 10 degree circle on a stated screen ([a98e073](https://github.com/martinfrancois/seizurecheck/commit/a98e07361093640fb6c58bd9afdfab52527a73e4))
* **core:** count every pixel a flash window's 10 degree field reaches into ([e5b8b02](https://github.com/martinfrancois/seizurecheck/commit/e5b8b0233c50d7936caa1dbf2f0b80d2f9ab731d)), closes [#621](https://github.com/martinfrancois/seizurecheck/issues/621)
* **core:** reach every end of a stripe and keep periods past 4,096 pixels ([#801](https://github.com/martinfrancois/seizurecheck/issues/801)) ([d3e729f](https://github.com/martinfrancois/seizurecheck/commit/d3e729f71548021f775840d896e82f3f7f73d52f)), closes [#518](https://github.com/martinfrancois/seizurecheck/issues/518)
* **core:** take a diagonal's coarse pattern end from a 16:9 screen turned the other way ([bd6a068](https://github.com/martinfrancois/seizurecheck/commit/bd6a068982404bc7dfecde6a8aa69b6809d8b6c6))
* **core:** take the default fine end of the pattern band from 3 picture heights ([#802](https://github.com/martinfrancois/seizurecheck/issues/802)) ([2bc96d5](https://github.com/martinfrancois/seizurecheck/commit/2bc96d5a0e46c53954450fa2f845d4f1b8c605aa)), closes [#519](https://github.com/martinfrancois/seizurecheck/issues/519)
* **decode:** apply a turn that the pictures of a stream state ([#794](https://github.com/martinfrancois/seizurecheck/issues/794)) ([ed70cdf](https://github.com/martinfrancois/seizurecheck/commit/ed70cdfde634752dfc308d0ee3d8bdff408fa2d0)), closes [#609](https://github.com/martinfrancois/seizurecheck/issues/609)
* **decode:** measure fields in MPEG-2 video coded as field pictures ([#805](https://github.com/martinfrancois/seizurecheck/issues/805)) ([817bd07](https://github.com/martinfrancois/seizurecheck/commit/817bd0748b7a1bb5a0bde447c0e02ad13c67ce3b)), closes [#357](https://github.com/martinfrancois/seizurecheck/issues/357)
* **decode:** measure the fields of interlaced MPEG-2 in MPEG program streams ([#804](https://github.com/martinfrancois/seizurecheck/issues/804)) ([2eff6fc](https://github.com/martinfrancois/seizurecheck/commit/2eff6fcb6cf9b06a722d0c76650208e05c0a50e8)), closes [#614](https://github.com/martinfrancois/seizurecheck/issues/614)
* **decode:** measure the fields of timed H.264 in MPEG transport streams ([#803](https://github.com/martinfrancois/seizurecheck/issues/803)) ([beb5c99](https://github.com/martinfrancois/seizurecheck/commit/beb5c99b62f43949c0b44bd4e270485e28020581)), closes [#613](https://github.com/martinfrancois/seizurecheck/issues/613)
* **decode:** read the frame rate of raw DV from its frames ([#798](https://github.com/martinfrancois/seizurecheck/issues/798)) ([c298a3b](https://github.com/martinfrancois/seizurecheck/commit/c298a3b55237cdd150f2ea70d4e6332314f952e0)), closes [#787](https://github.com/martinfrancois/seizurecheck/issues/787)
* **decode:** refuse a file whose container states other colours than its stream ([#799](https://github.com/martinfrancois/seizurecheck/issues/799)) ([574edbc](https://github.com/martinfrancois/seizurecheck/commit/574edbc85f1b0acb636e0b876800c886c545445b)), closes [#788](https://github.com/martinfrancois/seizurecheck/issues/788)
* **decode:** refuse H.264 pictures with conflicting crops ([f0f1c9b](https://github.com/martinfrancois/seizurecheck/commit/f0f1c9b98639eadfe3f354c17702ccd9ccb86607)), closes [#823](https://github.com/martinfrancois/seizurecheck/issues/823)
* **decode:** stretch the picture to square pixels before the analysis ([#800](https://github.com/martinfrancois/seizurecheck/issues/800)) ([dccc36b](https://github.com/martinfrancois/seizurecheck/commit/dccc36b12a31d18886b54f02812681f94342cf6d)), closes [#469](https://github.com/martinfrancois/seizurecheck/issues/469)
* **decode:** take the codec's rate where FFmpeg's reader approximates it ([7961f7a](https://github.com/martinfrancois/seizurecheck/commit/7961f7a48285dbf72ea08f570ee739eb3b64cfc3)), closes [#587](https://github.com/martinfrancois/seizurecheck/issues/587)
* measure a file that states a display gamma on a television as well ([#810](https://github.com/martinfrancois/seizurecheck/issues/810)) ([4a92004](https://github.com/martinfrancois/seizurecheck/commit/4a920046847fef17ed5296d4dabb272d906af627)), closes [#494](https://github.com/martinfrancois/seizurecheck/issues/494)
* measure a PNG gamma with its exponent and on the sRGB curve ([#811](https://github.com/martinfrancois/seizurecheck/issues/811)) ([31b82fa](https://github.com/martinfrancois/seizurecheck/commit/31b82fa2262c43b53fe951568eb6a433617b45cd)), closes [#505](https://github.com/martinfrancois/seizurecheck/issues/505) [#521](https://github.com/martinfrancois/seizurecheck/issues/521)
* **report:** call the cycles per degree of a stretched picture bounds ([30e2396](https://github.com/martinfrancois/seizurecheck/commit/30e2396f614ba6c8c3d14911bfa5673e9802e070)), closes [#622](https://github.com/martinfrancois/seizurecheck/issues/622)
* **report:** name the full window when a flash window extends beyond the frame ([79f5098](https://github.com/martinfrancois/seizurecheck/commit/79f50981a58f1c2864e83e2e272675c1f6edfa65)), closes [#832](https://github.com/martinfrancois/seizurecheck/issues/832)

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
