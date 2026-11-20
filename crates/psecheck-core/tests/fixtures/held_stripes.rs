//! The partly held 1008 by 720 drawings used by the public verdict and stripe ownership tests.

#[derive(Clone, Copy, Debug)]
pub enum HeldPart {
    LowerHalf,
    Center,
    UnequalLowerHalf,
}

impl HeldPart {
    pub fn held(self, x: u32, y: u32) -> bool {
        match self {
            Self::Center => (264..936).contains(&x) && (216..696).contains(&y),
            Self::LowerHalf | Self::UnequalLowerHalf => y >= 456,
        }
    }

    pub fn grey(self, frame: u32, x: u32, y: u32) -> u16 {
        if !(96..1104).contains(&x) || !(96..816).contains(&y) {
            return 128;
        }
        let held = self.held(x, y);
        let t = if held { 0 } else { i64::from(frame) % 120 };
        let offset = 1024 * t.min(120 - t) / 60 - 512;
        let stripe = (724 * i64::from(x + y) + offset).rem_euclid(120 * 1024);
        if held && matches!(self, Self::UnequalLowerHalf) {
            // Only the light level changes. The stationary widths divide the period 1:2.
            if stripe < 40 * 1024 {
                255 - u16::from(frame % 2 == 1)
            } else {
                0
            }
        } else if stripe < 60 * 1024 {
            255
        } else {
            0
        }
    }
}
