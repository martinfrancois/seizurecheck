//! Holds the ICC profiles in the pictures of a video against each other.
//!
//! A Motion JPEG, JPEG 2000 or TIFF video can carry an ICC profile in each picture. seizurecheck measures
//! a video with the colours of its first picture, so every picture has to hold the same profile, or none.
//! Why: `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

use std::fmt;

/// Why the profiles in the pictures do not settle the colours of the video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unsettled {
    /// A picture holds another profile than the first, or only one of the two holds one.
    Differ,
    /// A picture holds a profile that is cut or lacks a part.
    Unread,
    /// A JPEG 2000 picture states a profile and its colours once more.
    StatedTwice,
}

impl fmt::Display for Unsettled {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Differ => "the pictures of the video do not all hold the same ICC profile",
            Self::Unread => {
                "a picture of the video holds an ICC profile that is not whole, so its colours are not known"
            }
            Self::StatedTwice => {
                "a picture of the video holds an ICC profile and states its colours a second time"
            }
        })
    }
}

/// The profile of the first picture, against which every later one is held.
#[derive(Debug, Default)]
pub(crate) struct PictureProfiles {
    /// Whether the packet of the first picture holds a profile, where seizurecheck looks for one.
    in_the_packets: Option<bool>,
    /// Whether the first picture was read.
    started: bool,
    /// The profile of the first picture, where it has one.
    profile: Option<Vec<u8>>,
}

impl PictureProfiles {
    /// Takes whether the next packet holds a profile. The packets are read ahead of the frames, so all have
    /// to be alike.
    pub(crate) fn packet(&mut self, holds: bool) -> Result<(), Unsettled> {
        if *self.in_the_packets.get_or_insert(holds) == holds {
            Ok(())
        } else {
            Err(Unsettled::Differ)
        }
    }

    /// Takes the profile of the next picture.
    pub(crate) fn picture(&mut self, profile: Option<&[u8]>) -> Result<(), Unsettled> {
        if profile.is_none() && self.in_the_packets == Some(true) {
            return Err(Unsettled::Unread);
        }
        if !self.started {
            self.started = true;
            self.profile = profile.map(<[u8]>::to_vec);
        }
        if self.profile.as_deref() == profile {
            Ok(())
        } else {
            Err(Unsettled::Differ)
        }
    }

    /// The profile of the pictures, once the first is read.
    pub(crate) fn profile(&self) -> Option<&[u8]> {
        self.profile.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::{PictureProfiles, Unsettled};

    #[test]
    fn every_picture_holds_the_profile_of_the_first() {
        for (first, others) in [
            (Some(&b"one"[..]), [Some(&b"two"[..]), None]),
            (None, [Some(b"one"), Some(b"")]),
        ] {
            for other in others {
                let mut profiles = PictureProfiles::default();
                assert_eq!(profiles.profile(), None);
                assert_eq!(profiles.picture(first), Ok(()));
                assert_eq!(profiles.picture(first), Ok(()));
                assert_eq!(profiles.picture(other), Err(Unsettled::Differ));
                assert_eq!(profiles.profile(), first);
            }
        }
    }

    #[test]
    fn a_profile_in_a_packet_has_to_reach_the_frame() {
        let mut profiles = PictureProfiles::default();
        assert_eq!(profiles.packet(true), Ok(()));
        assert_eq!(profiles.picture(None), Err(Unsettled::Unread));
        assert_eq!(profiles.packet(true), Ok(()));
        assert_eq!(profiles.packet(false), Err(Unsettled::Differ));
        let mut profiles = PictureProfiles::default();
        assert_eq!(profiles.packet(false), Ok(()));
        assert_eq!(profiles.picture(None), Ok(()));
        assert_eq!(profiles.packet(true), Err(Unsettled::Differ));
    }
}
