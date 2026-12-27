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
#[serde(rename_all = "lowercase", from = "SavedAccent")]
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
}

/// 磁盘上的主题色。旧版调色盘存过自选颜色，现在认不出的一律换成默认色，
/// 不能让整个数据文件因此读不出来。
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedAccent {
    Name(String),
    Other(serde::de::IgnoredAny),
}

impl From<SavedAccent> for Accent {
    fn from(saved: SavedAccent) -> Self {
        let SavedAccent::Name(name) = saved else {
            return Self::default();
        };
        Self::ALL
            .into_iter()
            .find(|accent| format!("{accent:?}").eq_ignore_ascii_case(&name))
            .unwrap_or_default()
    }
}

impl Accent {
    pub const ALL: [Self; 8] = [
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
        };
        rgb(match appearance {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }

    /// 把这个主题色按 `share` 混进中性的底色。墨色本身没有色相，混进去只会变脏，所以不染。
    fn stain(self, neutral: u32, share: f32, appearance: Appearance) -> Rgba {
        if self == Self::Ink {
            return rgb(neutral);
        }
        let color = self.raw(appearance).into();
        Rgba::from(blend(rgb(neutral).into(), color, share))
    }

    /// 窗口底色：跟着主题色染上淡淡一层。
    fn background(self, appearance: Appearance) -> Rgba {
        match appearance {
            Appearance::Light => self.stain(0xF6F6F4, 0.09, appearance),
            Appearance::Dark => self.stain(0x161618, 0.10, appearance),
        }
    }

    /// 在这套外观下实际显示的颜色。
    pub fn color(self, appearance: Appearance) -> Hsla {
        readable(self.raw(appearance), self.background(appearance))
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
        let stain = |hex, share| Hsla::from(accent.stain(hex, share, appearance));
        let base = accent.background(appearance);
        let background = Hsla::from(base);
        // 底色染过以后，灰字和红黄绿的对比度会变，不够时微调明度。
        let clear = |hex| readable(rgb(hex), base);
        let text = color(match appearance {
            Appearance::Light => 0x1B1B1A,
            Appearance::Dark => 0xEDEDEB,
        });
        let tone = accent.color(appearance);
        let on_accent = if contrast(tone.into(), base) >= COMFORTABLE {
            background
        } else {
            text
        };
        match appearance {
            Appearance::Light => Self {
                appearance,
                background,
                surface: stain(0xFFFFFF, 0.025),
                text,
                secondary: clear(0x6A6A66),
                done: clear(0x8C8C87),
                border: stain(0xE6E6E2, 0.14),
                accent: tone,
                on_accent,
                danger: clear(0xCF3F4A),
                ring: Ring {
                    low: clear(0xD64550),
                    middle: clear(0xB88200),
                    high: clear(0x2E8B4F),
                },
            },
            Appearance::Dark => Self {
                appearance,
                background,
                surface: stain(0x202023, 0.10),
                text,
                secondary: clear(0x9A9A96),
                done: clear(0x75757A),
                border: stain(0x2E2E32, 0.16),
                accent: tone,
                on_accent,
                danger: clear(0xF0757D),
                ring: Ring {
                    low: clear(0xF0757D),
                    middle: clear(0xE3B341),
                    high: clear(0x5CBF7E),
                },
            },
        }
    }

    /// 从 `self` 过渡到 `to`。`appearance` 直接取目标的。
    pub fn blend(&self, to: &Self, t: f32) -> Self {
        let mix = |a: Hsla, b: Hsla| blend(a, b, t);
        Self {
            appearance: to.appearance,
            background: mix(self.background, to.background),
            surface: mix(self.surface, to.surface),
            text: mix(self.text, to.text),
            secondary: mix(self.secondary, to.secondary),
            done: mix(self.done, to.done),
            border: mix(self.border, to.border),
            accent: mix(self.accent, to.accent),
            on_accent: mix(self.on_accent, to.on_accent),
            danger: mix(self.danger, to.danger),
            ring: Ring {
                low: mix(self.ring.low, to.ring.low),
                middle: mix(self.ring.middle, to.ring.middle),
                high: mix(self.ring.high, to.ring.high),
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

/// 在 RGB 里混合：从红到绿会经过黄，不会绕色相环。
pub fn blend(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
    .into()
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

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [Appearance; 2] = [Appearance::Light, Appearance::Dark];

    #[test]
    fn everything_is_readable_on_every_tinted_background() {
        for appearance in BOTH {
            for accent in Accent::ALL {
                let theme = Theme::new(appearance, accent);
                let on = |color: Hsla| contrast(color.into(), theme.background.into());
                assert!(on(theme.text) >= 10., "{accent:?} {appearance:?}");
                assert!(on(theme.secondary) >= 4., "{accent:?} {appearance:?}");
                let Ring { low, middle, high } = theme.ring;
                for color in [low, middle, high, theme.accent, theme.done, theme.danger] {
                    let ratio = on(color);
                    assert!(
                        ratio >= MIN_CONTRAST,
                        "{accent:?} {appearance:?} {color:?} {ratio}"
                    );
                }
            }
        }
    }

    #[test]
    fn background_takes_the_hue_of_the_accent() {
        for appearance in BOTH {
            let plain = Theme::new(appearance, Accent::Ink).background;
            for accent in Accent::ALL.into_iter().filter(|a| *a != Accent::Ink) {
                let Hsla { h, s, l, .. } = Theme::new(appearance, accent).background;
                let apart = (h - Hsla::from(accent.raw(appearance)).h).abs();
                assert!(
                    apart.min(1. - apart) < 0.09,
                    "{accent:?} {appearance:?} 色相差 {apart}"
                );
                assert!(s > plain.s, "{accent:?} {appearance:?}");
                assert!(
                    (l - plain.l).abs() < 0.08,
                    "{accent:?} {appearance:?} 太深或太浅"
                );
            }
        }
    }

    #[test]
    fn labels_on_accents_are_readable() {
        for appearance in BOTH {
            for accent in Accent::ALL {
                let theme = Theme::new(appearance, accent);
                let ratio = contrast(theme.on_accent.into(), theme.accent.into());
                assert!(ratio >= COMFORTABLE, "{accent:?} {appearance:?} {ratio}");
            }
        }
    }

    #[test]
    fn accents_saved_by_the_old_color_picker_still_load() {
        let load = |text: &str| serde_json::from_str::<Accent>(text).unwrap();
        for accent in Accent::ALL {
            let saved = serde_json::to_string(&accent).unwrap();
            assert_eq!(load(&saved), accent);
        }
        for old in [r#"{"custom":3108845}"#, r#""lime""#, "7"] {
            assert_eq!(load(old), Accent::Ink, "{old}");
        }
    }

    #[test]
    fn theme_shift_starts_and_ends_exactly() {
        let from = Theme::new(Appearance::Light, Accent::Red);
        let to = Theme::new(Appearance::Dark, Accent::Blue);
        let near = |a: Hsla, b: Hsla| contrast(a.into(), b.into()) < 1.01;
        assert!(near(from.blend(&to, 0.).background, from.background));
        assert!(near(from.blend(&to, 1.).accent, to.accent));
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
}
