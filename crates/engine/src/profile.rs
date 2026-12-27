use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Draft,
    Standard,
    High,
    Cinematic,
    Photoreal,
}

impl Quality {
    pub const ALL: [Self; 5] = [Self::Draft, Self::Standard, Self::High, Self::Cinematic, Self::Photoreal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Standard => "standard",
            Self::High => "high",
            Self::Cinematic => "cinematic",
            Self::Photoreal => "photoreal",
        }
    }
}

impl fmt::Display for Quality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What a real-time engine should turn on. Photoreal has none, because it needs a path tracer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    pub width: u32,
    pub height: u32,
    /// Rendered size compared with the output, per axis.
    pub supersample: f32,
    /// Edge samples as a power of two.
    pub msaa: u32,
    pub global_illumination: bool,
    pub ambient_occlusion: bool,
    pub reflections: bool,
    pub shadow_size: u32,
    /// Moments blended into one frame.
    pub samples: u32,
    /// Images drawn and thrown away while indirect light settles.
    pub warmup: u32,
}

impl Profile {
    pub fn of(quality: Quality) -> Option<Self> {
        let draft = Self {
            width: 640,
            height: 360,
            supersample: 1.0,
            msaa: 1,
            global_illumination: false,
            ambient_occlusion: false,
            reflections: false,
            shadow_size: 2048,
            samples: 1,
            warmup: 4,
        };
        let standard = Self { width: 1280, height: 720, msaa: 1, global_illumination: true, ambient_occlusion: true, shadow_size: 4096, warmup: 40, ..draft };
        let high = Self { width: 1920, height: 1080, msaa: 2, reflections: true, shadow_size: 8192, ..standard };
        match quality {
            Quality::Draft => Some(draft),
            Quality::Standard => Some(standard),
            Quality::High => Some(high),
            Quality::Cinematic => Some(Self { supersample: 1.5, samples: 6, warmup: 60, ..high }),
            Quality::Photoreal => None,
        }
    }
}
