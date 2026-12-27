//! 开场的那座山用哪些字、怎么摆。

use crate::i18n::Lang;

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// 常用汉字，挑日常、中性的。
const HANZI: &str = "的一是在不了有和人这中大为上个我以要他时来用们生到作地于出就分对成会可主发年动同工也能下过子说产种面方后多定行学法所民得经十三之进着等部度家里如水高自二理起小现实加量两当使点从业本去把性好应开它合还因由其些然前外天四日那社义事平形相全表间样与关各重新线内数正心反你明看原又么利比或但质气第向道命此变条只没结解问意建月很情者最立代想已通并提直题程展五果料象员位入常文总次品活设及管特件长求老头基资边流路级少图山统接知较将组见计别她手角期根论运农指几九区强放决西被干做必先回则任取完备茶饭书店花草树木春夏秋冬风雨云雪星光海河湖鸟鱼猫狗米面菜果糖盐衣帽鞋包杯碗灯桌椅床窗门车船飞跑走坐站听读写画唱笑哭睡醒买卖修洗";

/// 山坡的坡度：离中间每远一格，低多少格。
const SLOPE: f32 = 0.5;

/// 小而快的伪随机数。只用来打散位置，不需要更好的。
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn step(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `[0, limit)` 里的整数。
    pub fn below(&mut self, limit: usize) -> usize {
        (self.step() % limit.max(1) as u64) as usize
    }

    /// `[-1, 1)` 里的小数。
    pub fn signed(&mut self) -> f32 {
        (self.step() >> 40) as f32 / (1u64 << 23) as f32 - 1.
    }
}

/// 选 `count` 个字。中文是常用汉字加 52 个字母各至少一次，英文全是字母。
pub fn characters(lang: Lang, count: usize, random: &mut Random) -> Vec<char> {
    let mut chars: Vec<char> = LETTERS.chars().take(count).collect();
    let pool: Vec<char> = match lang {
        Lang::Zh => HANZI.chars().collect(),
        Lang::En => LETTERS.chars().collect(),
    };
    while chars.len() < count {
        chars.push(pool[random.below(pool.len())]);
    }
    for i in (1..chars.len()).rev() {
        chars.swap(i, random.below(i + 1));
    }
    chars
}

/// 宽 `width` 的地面上，堆成 `height` 高的小山需要多少格。
pub fn cells_for_height(width: f32, height: f32, cell: f32) -> usize {
    let rows = height / cell;
    columns(width, cell)
        .map(|offset| (rows - offset.abs() * SLOPE).max(0.).ceil() as usize)
        .sum()
}

/// 堆 `count` 个字的山，从下往上给出每一格的中心：横坐标，和离地高度。
pub fn cells(width: f32, count: usize, cell: f32) -> Vec<(f32, f32)> {
    let columns: Vec<f32> = columns(width, cell).collect();
    let mut heights = vec![0usize; columns.len()];
    let mut cells: Vec<(f32, f32)> = (0..count)
        .filter_map(|_| {
            // 每次放到「坡面」最低的那一列，自然长成中间高两边低。
            let level = |i: usize| heights[i] as f32 + columns[i].abs() * SLOPE;
            let lowest = (0..columns.len()).min_by(|a, b| level(*a).total_cmp(&level(*b)))?;
            let row = heights[lowest];
            heights[lowest] += 1;
            Some((
                width / 2. + columns[lowest] * cell,
                (row as f32 + 0.5) * cell,
            ))
        })
        .collect();
    cells.sort_by(|a, b| a.1.total_cmp(&b.1));
    cells
}

/// 各列离中间多少格。
fn columns(width: f32, cell: f32) -> impl Iterator<Item = f32> {
    let count = ((width / cell) as usize).max(1);
    let middle = (count - 1) as f32 / 2.;
    (0..count).map(move |i| i as f32 - middle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_pile_has_hanzi_and_every_letter() {
        let chars = characters(Lang::Zh, 140, &mut Random::new(7));
        assert_eq!(chars.len(), 140);
        for letter in LETTERS.chars() {
            assert!(chars.contains(&letter), "缺 {letter}");
        }
        let hanzi = chars.iter().filter(|c| !c.is_ascii()).count();
        assert_eq!(hanzi, 140 - 52);
    }

    #[test]
    fn english_pile_is_letters_only() {
        let chars = characters(Lang::En, 200, &mut Random::new(7));
        assert!(chars.iter().all(char::is_ascii_alphabetic));
        assert!(chars.iter().any(char::is_ascii_uppercase));
        assert!(chars.iter().any(char::is_ascii_lowercase));
    }

    #[test]
    fn pile_is_a_mound_of_the_requested_height() {
        for width in [340., 380., 900.] {
            let count = cells_for_height(width, 112., 14.);
            assert!(count > 52, "宽 {width} 时只有 {count} 个字");
            let cells = cells(width, count, 14.);
            let top = cells.iter().map(|c| c.1).fold(0., f32::max) + 7.;
            assert!((98. ..=126.).contains(&top), "宽 {width} 时高 {top}");
            let edge = cells.iter().filter(|c| c.0 < 14.).count();
            let middle = cells
                .iter()
                .filter(|c| (c.0 - width / 2.).abs() < 7.5)
                .count();
            assert!(middle > edge, "应中间高两边低");
            assert!(cells.iter().all(|c| c.0 > 0. && c.0 < width));
        }
    }

    #[test]
    fn random_is_spread_out() {
        let mut random = Random::new(1);
        let values: Vec<f32> = (0..1000).map(|_| random.signed()).collect();
        assert!(values.iter().all(|v| (-1. ..1.).contains(v)));
        assert!(values.iter().sum::<f32>().abs() < 60.);
    }
}
