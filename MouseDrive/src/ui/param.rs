#![deny(unsafe_code)]

//! What a numeric setting may be, how it reads and how far one step takes it.

use std::ops::RangeInclusive;

use crate::lang::{Lang, parse_num};

/// Page Up and Page Down move this many steps.
pub const PAGE_STEPS: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fmt {
    Num(usize),
    /// A number followed by its unit.
    Unit(usize, &'static str),
    /// A fraction shown as a percentage; `per` follows the sign, as in "%100/s".
    Pct {
        scale: f64,
        decimals: usize,
        per: &'static str,
    },
}

impl Fmt {
    pub const PCT0: Fmt = Fmt::Pct {
        scale: 1.0,
        decimals: 0,
        per: "",
    };
    pub const PCT1: Fmt = Fmt::Pct {
        scale: 1.0,
        decimals: 1,
        per: "",
    };

    pub fn number(self, lang: Lang, v: f64) -> String {
        match self {
            Fmt::Num(d) | Fmt::Unit(d, _) => lang.num(v, d),
            Fmt::Pct {
                scale, decimals, ..
            } => lang.num(v * scale * 100.0, decimals),
        }
    }

    /// What stands before and after the number.
    pub fn affixes(self, lang: Lang) -> (&'static str, String) {
        match (self, lang) {
            (Fmt::Num(_), _) => ("", String::new()),
            (Fmt::Unit(_, unit), _) => ("", format!(" {unit}")),
            (Fmt::Pct { per, .. }, Lang::Tr) => ("%", per.to_string()),
            (Fmt::Pct { per, .. }, Lang::En) => ("", format!("%{per}")),
        }
    }

    pub fn text(self, lang: Lang, v: f64) -> String {
        let (before, after) = self.affixes(lang);
        format!("{before}{}{after}", self.number(lang, v))
    }

    /// Accepts the number with or without its unit.
    pub fn parse(self, text: &str) -> Option<f64> {
        let bare = text
            .trim_start_matches(['%', ' '])
            .trim_end_matches(|c: char| c.is_alphabetic() || matches!(c, '%' | '/' | ' '));
        let n = parse_num(bare)?;
        Some(match self {
            Fmt::Num(_) | Fmt::Unit(..) => n,
            Fmt::Pct { scale, .. } => n / (100.0 * scale),
        })
    }

    /// The smallest difference the text can show.
    fn resolution(self) -> f64 {
        let unit = |d: usize| 10f64.powi(-(d.min(6) as i32));
        match self {
            Fmt::Num(d) | Fmt::Unit(d, _) => unit(d),
            Fmt::Pct {
                scale, decimals, ..
            } => unit(decimals) / (100.0 * scale),
        }
    }
}

pub struct Param<'a> {
    pub label: &'a str,
    pub tip: &'a str,
    pub default: f64,
    pub range: RangeInclusive<f64>,
    pub fmt: Fmt,
    pub step: f64,
    pub fine: f64,
    zero: Option<&'a str>,
    logarithmic: bool,
}

impl<'a> Param<'a> {
    pub fn new(
        label: &'a str,
        tip: &'a str,
        default: f64,
        range: RangeInclusive<f64>,
        fmt: Fmt,
    ) -> Self {
        let resolution = fmt.resolution();
        Self {
            label,
            tip,
            default,
            range,
            fmt,
            step: resolution,
            fine: resolution,
            zero: None,
            logarithmic: false,
        }
    }

    /// `step` for the arrows and the wheel, `fine` with Shift and while dragging.
    pub fn steps(self, step: f64, fine: f64) -> Self {
        Self { step, fine, ..self }
    }

    /// Gives small values as much of the rail as large ones. Needs a positive minimum.
    pub fn log(self) -> Self {
        Self {
            logarithmic: *self.range.start() > 0.0,
            ..self
        }
    }

    /// Shows a word instead of zero, for settings that zero switches off.
    pub fn zero(self, word: &'a str) -> Self {
        Self {
            zero: Some(word),
            ..self
        }
    }

    pub fn word_for(&self, v: f64) -> Option<&'a str> {
        self.zero.filter(|_| v == 0.0)
    }

    pub fn text(&self, lang: Lang, v: f64) -> String {
        self.word_for(v)
            .map_or_else(|| self.fmt.text(lang, v), str::to_string)
    }

    pub fn differs(&self, v: f64) -> bool {
        (v - self.default).abs() > 1e-9
    }

    /// Position on the rail, from 0 to 1.
    pub fn fraction(&self, v: f64) -> f64 {
        let (min, max) = (*self.range.start(), *self.range.end());
        let v = v.clamp(min, max);
        if self.logarithmic {
            (v / min).ln() / (max / min).ln()
        } else {
            (v - min) / (max - min)
        }
    }

    pub fn at_fraction(&self, fraction: f64) -> f64 {
        let (min, max) = (*self.range.start(), *self.range.end());
        let f = fraction.clamp(0.0, 1.0);
        if self.logarithmic {
            min * (max / min).powf(f)
        } else {
            min + f * (max - min)
        }
    }

    /// Nearest multiple of `step` inside the range.
    pub fn snapped(&self, v: f64, step: f64) -> f64 {
        // Dividing by a power of ten last keeps 63 * 0.05 at 3.15.
        let tidy = ((v / step).round() * step * 1e9).round() / 1e9;
        tidy.clamp(*self.range.start(), *self.range.end())
    }

    pub fn shown(&self, v: f64) -> f64 {
        self.snapped(v, self.fmt.resolution())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speed() -> Param<'static> {
        Param::new("", "", 3.0, 0.5..=10.0, Fmt::Num(2))
            .steps(0.05, 0.01)
            .log()
    }

    #[test]
    fn units_follow_each_language_and_are_optional_when_typing() {
        let ms = Fmt::Unit(0, "ms");
        assert_eq!(ms.text(Lang::Tr, 10.0), "10 ms");
        assert_eq!(ms.parse("120 ms"), Some(120.0));
        assert_eq!(ms.parse("120"), Some(120.0));
        assert_eq!(ms.parse("ms"), None);
        let rate = Fmt::Pct {
            scale: 0.01,
            decimals: 0,
            per: "/s",
        };
        assert_eq!(rate.text(Lang::Tr, 400.0), "%400/s");
        assert_eq!(rate.text(Lang::En, 400.0), "400%/s");
        assert_eq!(rate.parse("%400/s"), Some(400.0));
        assert_eq!(rate.parse("400%/s"), Some(400.0));
        assert_eq!(Fmt::PCT1.parse("12,5"), Some(0.125));
        assert_eq!(Fmt::PCT0.text(Lang::Tr, 0.65), Lang::Tr.pct(0.65, 0));
    }

    #[test]
    fn a_log_rail_ends_at_the_range_and_reverses_itself() {
        let p = speed();
        assert_eq!(p.fraction(0.5), 0.0);
        assert_eq!(p.fraction(10.0), 1.0);
        for v in [0.5, 1.0, 3.0, 9.99] {
            assert!((p.at_fraction(p.fraction(v)) - v).abs() < 1e-9);
        }
        // The default sits past the middle instead of in the first quarter.
        assert!(p.fraction(3.0) > 0.55);
    }

    #[test]
    fn a_range_from_zero_stays_linear() {
        let p = Param::new("", "", 0.0, 0.0..=500.0, Fmt::Num(0)).log();
        assert_eq!(p.fraction(250.0), 0.5);
        assert_eq!(p.at_fraction(0.5), 250.0);
    }

    #[test]
    fn steps_land_on_round_values_inside_the_range() {
        let p = speed();
        assert_eq!(p.snapped(3.0 + p.step, p.step), 3.05);
        assert_eq!(p.snapped(3.12 + p.step, p.step), 3.15);
        assert_eq!(p.snapped(11.0, p.step), 10.0);
        assert_eq!(p.shown(4.23678), 4.24);
    }

    #[test]
    fn zero_reads_as_a_word_when_it_switches_the_setting_off() {
        let p = Param::new("", "", 0.0, 0.0..=10.0, Fmt::Unit(0, "ms")).zero("Yok");
        assert_eq!(p.text(Lang::Tr, 0.0), "Yok");
        assert_eq!(p.text(Lang::Tr, 5.0), "5 ms");
    }
}
