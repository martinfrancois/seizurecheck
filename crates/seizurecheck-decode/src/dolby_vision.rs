//! Whether the pictures of a Dolby Vision video can be shown as they are coded.
//!
//! The container of a Dolby Vision file states the profile and, in
//! `dv_bl_signal_compatibility_id`, which kind of signal the base layer is besides Dolby Vision:
//! HDR10, SDR, HLG, or none. Where it states none, as profile 5 always does, a player makes the
//! picture it shows from the coded pictures with the reshaping that each frame's metadata
//! describes. seizurecheck does not apply that reshaping, so such a video gets no verdict, and
//! neither does a stream that holds no base layer. Why:
//! `docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md`.

/// Where FFmpeg's `AVDOVIDecoderConfigurationRecord` holds the profile. The record is single
/// bytes, and a newer FFmpeg adds fields after the ones it has (`libavutil/dovi_meta.h`).
const PROFILE: usize = 2;
/// Where the record holds `bl_present_flag`: whether the stream holds a base layer.
const BASE_LAYER: usize = 6;
/// Where the record holds `dv_bl_signal_compatibility_id`.
const COMPATIBILITY: usize = 7;
/// The `dv_bl_signal_compatibility_id` of a base layer that is compatible with nothing.
const WITH_NOTHING: u8 = 0;
/// The profile whose base layer is compatible with nothing by its definition.
const NEVER_COMPATIBLE: u8 = 5;

/// Why the stream FFmpeg takes for the enhancement layer of a Dolby Vision video in two tracks
/// is not read, whatever its configuration says about a base layer. Why:
/// `docs/adr/0343-the-stream-ffmpeg-takes-for-the-enhancement-layer-of-a-dolby-vision-pair-gets-no-verdict.md`.
pub(crate) const AN_ENHANCEMENT_LAYER: &str = "FFmpeg takes the video stream for the enhancement \
     layer of a Dolby Vision video in two tracks, and a player does not show the pictures of an \
     enhancement layer alone";

/// Why a video stream with this Dolby Vision configuration record is not read, or `None` when
/// the record states a base layer that can be measured as it is coded.
pub(crate) fn refusal(record: &[u8]) -> Option<String> {
    let (Some(&profile), Some(&base_layer), Some(&compatibility)) = (
        record.get(PROFILE),
        record.get(BASE_LAYER),
        record.get(COMPATIBILITY),
    ) else {
        return Some(format!(
            "the video has a Dolby Vision configuration of {} bytes, which seizurecheck cannot \
             read",
            record.len()
        ));
    };
    // The stream of an enhancement layer alone, as a file with two video tracks has one.
    if base_layer == 0 {
        return Some(format!(
            "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile \
             {profile} and no base layer in the stream (`bl_present_flag` 0), so the stream does \
             not hold the pictures a player shows"
        ));
    }
    if compatibility == WITH_NOTHING {
        return Some(format!(
            "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile \
             {profile} and a base layer that is compatible with nothing \
             (`dv_bl_signal_compatibility_id` {WITH_NOTHING}): seizurecheck does not apply the \
             processing of Dolby Vision and does not measure such a base layer"
        ));
    }
    // A flipped bit in the compatibility must not give profile 5 a verdict.
    (profile == NEVER_COMPATIBLE).then(|| {
        format!(
            "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile \
             {NEVER_COMPATIBLE}, whose base layer is compatible with nothing, and a \
             `dv_bl_signal_compatibility_id` of {compatibility}, which contradict each other"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record as FFmpeg 9 fills it: version 1.0, the profile, level 1, a reshaping stream and a
    /// base layer without an enhancement layer, the compatibility, and no compression.
    fn record(profile: u8, compatibility: u8) -> [u8; 9] {
        [1, 0, profile, 1, 1, 0, 1, compatibility, 0]
    }

    /// The profiles of HEVC, AVC and AV1 in use.
    const PROFILES: [u8; 7] = [4, 5, 7, 8, 9, 10, 20];

    #[test]
    fn a_base_layer_compatible_with_nothing_is_refused_with_its_profile() {
        assert_eq!(
            refusal(&record(5, 0)).as_deref(),
            Some(
                "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 5 \
                 and a base layer that is compatible with nothing \
                 (`dv_bl_signal_compatibility_id` 0): seizurecheck does not apply the processing \
                 of Dolby Vision and does not measure such a base layer"
            )
        );
        for profile in PROFILES {
            assert_eq!(
                refusal(&record(profile, 0)),
                Some(format!(
                    "the Dolby Vision configuration of the video, as FFmpeg reads it, has \
                     profile {profile} and a base layer that is compatible with nothing \
                     (`dv_bl_signal_compatibility_id` 0): seizurecheck does not apply the \
                     processing of Dolby Vision and does not measure such a base layer"
                ))
            );
        }
    }

    #[test]
    fn a_compatible_base_layer_is_read_in_every_profile_but_5() {
        // HDR10 is 1, SDR 2, HLG 4 and the HDR10 of Ultra HD Blu-ray 6. The other numbers have
        // no meaning yet and are read too.
        for profile in PROFILES.into_iter().filter(|&profile| profile != 5) {
            for compatibility in 1..=15 {
                assert_eq!(
                    refusal(&record(profile, compatibility)),
                    None,
                    "profile {profile} with {compatibility}"
                );
            }
        }
    }

    #[test]
    fn profile_5_with_a_compatible_base_layer_contradicts_itself() {
        assert_eq!(
            refusal(&record(5, 1)).as_deref(),
            Some(
                "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 5, \
                 whose base layer is compatible with nothing, and a \
                 `dv_bl_signal_compatibility_id` of 1, which contradict each other"
            )
        );
        for compatibility in 2..=15 {
            assert_eq!(
                refusal(&record(5, compatibility)),
                Some(format!(
                    "the Dolby Vision configuration of the video, as FFmpeg reads it, has \
                     profile 5, whose base layer is compatible with nothing, and a \
                     `dv_bl_signal_compatibility_id` of {compatibility}, which contradict each \
                     other"
                ))
            );
        }
    }

    #[test]
    fn a_stream_without_a_base_layer_is_refused() {
        // The enhancement layer of profile 7 in a track of its own, a profile 8 stream that
        // has neither layer, and two streams without a base layer that are refused for the
        // missing layer first: one whose compatibility is 0, and one of profile 5 with another
        // compatibility.
        for (profile, record) in [
            (7, [1, 0, 7, 1, 1, 1, 0, 6, 0]),
            (8, [1, 0, 8, 1, 1, 0, 0, 1, 0]),
            (8, [1, 0, 8, 1, 1, 0, 0, 0, 0]),
            (5, [1, 0, 5, 1, 1, 0, 0, 2, 0]),
        ] {
            assert_eq!(
                refusal(&record),
                Some(format!(
                    "the Dolby Vision configuration of the video, as FFmpeg reads it, has \
                     profile {profile} and no base layer in the stream (`bl_present_flag` 0), so \
                     the stream does not hold the pictures a player shows"
                ))
            );
        }
    }

    #[test]
    fn a_stream_with_a_base_layer_and_an_enhancement_layer_is_read() {
        // Profile 7 in one track: the base layer is the HDR10 of Ultra HD Blu-ray.
        assert_eq!(refusal(&[1, 0, 7, 1, 1, 1, 1, 6, 0]), None);
    }

    #[test]
    fn a_record_that_ends_before_the_compatibility_is_refused() {
        // Eight bytes hold every field that is read.
        assert_eq!(refusal(&record(8, 1)[..8]), None);
        assert_eq!(
            refusal(&record(8, 1)[..7]).as_deref(),
            Some(
                "the video has a Dolby Vision configuration of 7 bytes, which seizurecheck \
                 cannot read"
            )
        );
        assert_eq!(
            refusal(&[]).as_deref(),
            Some(
                "the video has a Dolby Vision configuration of 0 bytes, which seizurecheck \
                 cannot read"
            )
        );
    }
}
