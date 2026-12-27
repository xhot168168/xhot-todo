//! 界面文案，中文和英文。

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Zh,
    En,
}

/// 固定文案。两种语言必须都给全，漏一个就编译不过。
pub struct Texts {
    pub today: &'static str,
    pub add: &'static str,
    pub placeholder: &'static str,
    pub empty: &'static str,
    /// 过去的日子没有任务。
    pub empty_past: &'static str,
    pub rename: &'static str,
    pub language: &'static str,
    pub appearance: &'static str,
    pub accent: &'static str,
    pub pin: &'static str,
    pub delete: &'static str,
    pub done: &'static str,
    pub undo: &'static str,
    pub previous_week: &'static str,
    pub next_week: &'static str,
    pub save_failed: &'static str,
    pub data_unreadable: &'static str,
    pub open: &'static str,
    pub quit: &'static str,
    pub hide: &'static str,
    pub edit: &'static str,
    pub cut: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub select_all: &'static str,
}

const ZH: Texts = Texts {
    today: "今日计划",
    add: "添加",
    placeholder: "要做什么？",
    empty: "还没有计划",
    empty_past: "这天没有计划",
    rename: "编辑",
    language: "语言",
    appearance: "外观",
    accent: "主题色",
    pin: "窗口置顶",
    delete: "删除",
    done: "完成",
    undo: "撤销",
    previous_week: "上一周",
    next_week: "下一周",
    save_failed: "保存失败，改动可能丢失",
    data_unreadable: "旧数据读不出来，已备份到",
    open: "打开 XHot Todo",
    quit: "退出 XHot Todo",
    hide: "隐藏 XHot Todo",
    edit: "编辑",
    cut: "剪切",
    copy: "拷贝",
    paste: "粘贴",
    select_all: "全选",
};

const EN: Texts = Texts {
    today: "Today",
    add: "Add",
    placeholder: "What needs doing?",
    empty: "Nothing planned",
    empty_past: "Nothing was planned",
    rename: "Edit",
    language: "Language",
    appearance: "Appearance",
    accent: "Accent",
    pin: "Keep on top",
    delete: "Delete",
    done: "Done",
    undo: "Undo",
    previous_week: "Previous week",
    next_week: "Next week",
    save_failed: "Couldn't save. Changes may be lost",
    data_unreadable: "Old data was unreadable. Backed up to",
    open: "Open XHot Todo",
    quit: "Quit XHot Todo",
    hide: "Hide XHot Todo",
    edit: "Edit",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    select_all: "Select All",
};

impl Lang {
    pub const ALL: [Self; 2] = [Self::Zh, Self::En];

    /// 系统语言是中文就用中文，否则用英文。
    pub fn system() -> Self {
        Self::from_locale(&sys_locale::get_locale().unwrap_or_default())
    }

    fn from_locale(locale: &str) -> Self {
        if locale.to_ascii_lowercase().starts_with("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }

    /// 语言自己的名字，不随界面语言变化。
    pub fn name(self) -> &'static str {
        match self {
            Self::Zh => "中",
            Self::En => "EN",
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Self::Zh => &ZH,
            Self::En => &EN,
        }
    }

    pub fn weekday(self, date: Date) -> &'static str {
        const ZH: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
        const EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let names = match self {
            Self::Zh => ZH,
            Self::En => EN,
        };
        names[date.weekday().to_monday_zero_offset() as usize]
    }

    /// 列表标题里的日期；不在今年时带上年份。
    pub fn long_date(self, date: Date, today: Date) -> String {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let (year, month, day) = (date.year(), date.month(), date.day());
        let weekday = self.weekday(date);
        let same_year = year == today.year();
        match self {
            Self::Zh if same_year => format!("{month}月{day}日 周{weekday}"),
            Self::Zh => format!("{year}年{month}月{day}日 周{weekday}"),
            Self::En => {
                let month = MONTHS[month as usize - 1];
                let year = if same_year {
                    String::new()
                } else {
                    format!(", {year}")
                };
                format!("{weekday}, {month} {day}{year}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn locale_picks_language() {
        for zh in ["zh-Hans-CN", "zh_TW", "ZH"] {
            assert_eq!(Lang::from_locale(zh), Lang::Zh);
        }
        for en in ["en-US", "fr-FR", ""] {
            assert_eq!(Lang::from_locale(en), Lang::En);
        }
    }

    #[test]
    fn long_date_shows_year_only_when_needed() {
        let today = date(2026, 12, 27);
        assert_eq!(
            Lang::Zh.long_date(date(2026, 12, 23), today),
            "12月23日 周三"
        );
        assert_eq!(
            Lang::Zh.long_date(date(2027, 1, 1), today),
            "2027年1月1日 周五"
        );
        assert_eq!(Lang::En.long_date(date(2026, 12, 23), today), "Wed, Dec 23");
        assert_eq!(
            Lang::En.long_date(date(2027, 1, 1), today),
            "Fri, Jan 1, 2027"
        );
    }
}
