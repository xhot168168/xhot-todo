//! 配色。色值和对比度规则见 PRD 3.7。

use gpui::{Hsla, Rgba, rgb};
use serde::{Deserialize, Serialize};

/// 主题色与窗口底色至少要有的对比度。
const MIN_CONTRAST: f32 = 3.;
/// 主题色底上的字用窗口底色，对比度低于这个值时改用主文字色。
const COMFORTABLE: f32 = 3.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Ink,
    Blue,
    Teal,
    Green,
    Orange,
    Red,
    Pink,
    Purple,
    /// 调色盘选出的原始颜色 `0xRRGGBB`，显示前会按对比度调整。
    Custom(u32),
}

impl Accent {
    pub const PRESETS: [Self; 8] = [
        Self::Ink,
        Self::Blue,
        Self::Teal,
        Self::Green,
        Self::Orange,
        Self::Red,
        Self::Pink,
        Self::Purple,
    ];

    fn raw(self, appearance: Appearance) -> Rgba {
        let (light, dark) = match self {
            Self::Ink => (0x2B2B2B, 0xE4E4E0),
            Self::Blue => (0x2F6FED, 0x6C9BFF),
            Self::Teal => (0x0E8A8A, 0x3DBDB8),
            Self::Green => (0x2E8B4F, 0x5CBF7E),
            Self::Orange => (0xC9620E, 0xF0954A),
            Self::Red => (0xCF3F4A, 0xF0757D),
            Self::Pink => (0xC2478A, 0xE880B5),
            Self::Purple => (0x7A53D6, 0xA68BF2),
            Self::Custom(color) => (color, color),
        };
        rgb(match appearance {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }

    /// 在这套外观下实际显示的颜色。
    pub fn color(self, appearance: Appearance) -> Hsla {
        readable(self.raw(appearance), background(appearance))
    }
}

/// 当天完成度的三档颜色，不跟随主题色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub low: Hsla,
    pub middle: Hsla,
    pub high: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub appearance: Appearance,
    pub background: Hsla,
    /// 弹层底色。
    pub surface: Hsla,
    pub text: Hsla,
    pub secondary: Hsla,
    /// 已完成任务的灰色字。
    pub done: Hsla,
    pub border: Hsla,
    pub accent: Hsla,
    /// 主题色底上的文字和图标。
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub ring: Ring,
}

impl Theme {
    pub fn new(appearance: Appearance, accent: Accent) -> Self {
        let color = |hex| Hsla::from(rgb(hex));
        let accent = accent.color(appearance);
        let background = background(appearance).into();
        let text = color(match appearance {
            Appearance::Light => 0x1B1B1A,
            Appearance::Dark => 0xEDEDEB,
        });
        let on_accent = if contrast(accent.into(), Rgba::from(background)) >= COMFORTABLE {
            background
        } else {
            text
        };
        match appearance {
            Appearance::Light => Self {
                appearance,
                background,
                surface: color(0xFFFFFF),
                text,
                secondary: color(0x6A6A66),
                done: color(0x8C8C87),
                border: color(0xE6E6E2),
                accent,
                on_accent,
                danger: color(0xCF3F4A),
                ring: Ring {
                    low: color(0xD64550),
                    middle: color(0xB88200),
                    high: color(0x2E8B4F),
                },
            },
            Appearance::Dark => Self {
                appearance,
                background,
                surface: color(0x202023),
                text,
                secondary: color(0x9A9A96),
                done: color(0x75757A),
                border: color(0x2E2E32),
                accent,
                on_accent,
                danger: color(0xF0757D),
                ring: Ring {
                    low: color(0xF0757D),
                    middle: color(0xE3B341),
                    high: color(0x5CBF7E),
                },
            },
        }
    }

    /// 完成度为 `share` 时圆环的颜色。
    pub fn ring_color(&self, share: f32) -> Hsla {
        if share < 1. / 3. {
            self.ring.low
        } else if share < 2. / 3. {
            self.ring.middle
        } else {
            self.ring.high
        }
    }
}

fn background(appearance: Appearance) -> Rgba {
    rgb(match appearance {
        Appearance::Light => 0xF6F6F4,
        Appearance::Dark => 0x161618,
    })
}

fn luminance(color: Rgba) -> f32 {
    let linear = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// 对比度不够时只改明度，改到刚好达标。
fn readable(color: Rgba, background: Rgba) -> Hsla {
    let original = Hsla::from(color);
    if contrast(color, background) >= MIN_CONTRAST {
        return original;
    }
    let at = |l: f32| Hsla { l, ..original };
    // `far` 一定达标：浅底上的黑色、深底上的白色。
    let mut near = original.l;
    let mut far = if luminance(background) > 0.18 { 0. } else { 1. };
    for _ in 0..16 {
        let middle = (near + far) / 2.;
        if contrast(at(middle).into(), background) >= MIN_CONTRAST {
            far = middle;
        } else {
            near = middle;
        }
    }
    at(far)
}

/// 解析 `#RRGGBB`，井号可省略。
pub fn parse_hex(text: &str) -> Option<u32> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    let valid = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then(|| u32::from_str_radix(digits, 16).ok())?
}

pub fn to_hex(color: impl Into<Rgba>) -> u32 {
    let color = color.into();
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [Appearance; 2] = [Appearance::Light, Appearance::Dark];

    #[test]
    fn presets_are_readable_as_designed() {
        for appearance in BOTH {
            for accent in Accent::PRESETS {
                let ratio = contrast(accent.raw(appearance), background(appearance));
                assert!(ratio >= COMFORTABLE, "{accent:?} {appearance:?} {ratio}");
            }
        }
    }

    #[test]
    fn rings_and_done_text_are_readable() {
        for appearance in BOTH {
            let theme = Theme::new(appearance, Accent::Ink);
            let Ring { low, middle, high } = theme.ring;
            for color in [low, middle, high, theme.done, theme.danger] {
                let ratio = contrast(color.into(), background(appearance));
                assert!(ratio >= MIN_CONTRAST, "{color:?} {appearance:?} {ratio}");
            }
        }
    }

    #[test]
    fn faint_custom_colors_are_adjusted_just_enough() {
        for appearance in BOTH {
            for custom in [0xFFFF00, 0xF6F6F4, 0xFFFFFF, 0x000000, 0x161618, 0x0000FF] {
                let raw = Accent::Custom(custom).raw(appearance);
                let shown = Accent::Custom(custom).color(appearance);
                let ratio = contrast(shown.into(), background(appearance));
                assert!(ratio >= MIN_CONTRAST, "{custom:06X} {ratio}");
                if contrast(raw, background(appearance)) < MIN_CONTRAST {
                    assert!(ratio < MIN_CONTRAST + 0.05, "{custom:06X} 调过头了 {ratio}");
                } else {
                    assert_eq!(to_hex(shown), custom, "够清楚的颜色不应改动");
                }
            }
        }
    }

    #[test]
    fn labels_on_custom_accents_are_readable() {
        for appearance in BOTH {
            for hue in 0..36 {
                for lightness in [0., 0.2, 0.4, 0.5, 0.6, 0.8, 1.] {
                    let custom = gpui::hsla(hue as f32 / 36., 1., lightness, 1.);
                    let theme = Theme::new(appearance, Accent::Custom(to_hex(custom)));
                    let ratio = contrast(theme.on_accent.into(), theme.accent.into());
                    assert!(ratio >= COMFORTABLE, "{custom:?} {appearance:?} {ratio}");
                }
            }
        }
    }

    #[test]
    fn ring_color_boundaries() {
        let theme = Theme::new(Appearance::Light, Accent::Ink);
        let Ring { low, middle, high } = theme.ring;
        for (done, total, color) in [
            (0, 3, low),
            (1, 4, low),
            (1, 3, middle),
            (1, 2, middle),
            (2, 3, high),
            (3, 3, high),
        ] {
            assert_eq!(
                theme.ring_color(done as f32 / total as f32),
                color,
                "{done}/{total}"
            );
        }
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(parse_hex(" #2F6fed "), Some(0x2F6FED));
        assert_eq!(parse_hex("2F6FED"), Some(0x2F6FED));
        for bad in ["", "#", "#FFF", "#GGGGGG", "+12345", "#2F6FED0", "中文"] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
        for color in [0x000000, 0xFFFFFF, 0x2F6FED, 0xC9620E] {
            assert_eq!(to_hex(Hsla::from(rgb(color))), color);
        }
    }
}
