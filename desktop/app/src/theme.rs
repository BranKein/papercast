//! Design tokens from `docs/design/prototype/index.html` (palette CSS) as a theme system:
//! 3 palettes × light/dark, resolved from a light/dark/system preference.
// slot: later issues (widgets, layout, appearance settings) use the rest of these tokens.
#![allow(dead_code)]

use gpui::{App, Global, Pixels, Rgba, WindowAppearance, px};

/// `#RRGGBB` as an opaque color, usable in `const`.
const fn c(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// `#RRGGBBAA`, usable in `const`.
const fn ca(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 24) & 0xff) as f32 / 255.0,
        g: ((hex >> 16) & 0xff) as f32 / 255.0,
        b: ((hex >> 8) & 0xff) as f32 / 255.0,
        a: (hex & 0xff) as f32 / 255.0,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Palette {
    /// 먹
    #[default]
    Ink,
    /// 지하철
    Metro,
    /// 청자
    Celadon,
}

/// The user's light/dark choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
    #[default]
    System,
}

impl Palette {
    pub fn as_str(self) -> &'static str {
        match self {
            Palette::Ink => "ink",
            Palette::Metro => "metro",
            Palette::Celadon => "celadon",
        }
    }

    // Returns `Option` for stored config values; `FromStr`'s error type would add nothing.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        [Palette::Ink, Palette::Metro, Palette::Celadon]
            .into_iter()
            .find(|palette| palette.as_str() == value)
    }
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Light => "light",
            Mode::Dark => "dark",
            Mode::System => "system",
        }
    }

    // Returns `Option` for stored config values; `FromStr`'s error type would add nothing.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        [Mode::Light, Mode::Dark, Mode::System]
            .into_iter()
            .find(|mode| mode.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

impl Mode {
    /// `appearance` is only read for `Mode::System`.
    pub fn resolve(self, appearance: WindowAppearance) -> Scheme {
        match self {
            Mode::Light => Scheme::Light,
            Mode::Dark => Scheme::Dark,
            Mode::System => match appearance {
                WindowAppearance::Light | WindowAppearance::VibrantLight => Scheme::Light,
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Scheme::Dark,
            },
        }
    }
}

/// One palette in one scheme; field names follow the prototype's CSS variables.
/// Status colors are always shown with an icon and text, never alone.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub bg: Rgba,
    pub rail: Rgba,
    pub side: Rgba,
    pub bar: Rgba,
    pub line: Rgba,
    pub text: Rgba,
    pub text_2: Rgba,
    pub off: Rgba,
    pub accent: Rgba,
    pub accent_ink: Rgba,
    pub selection: Rgba,
    pub running: Rgba,
    pub done: Rgba,
    pub wait: Rgba,
    pub fail: Rgba,
    pub fail_text: Rgba,
    pub scrim: Rgba,
    pub wait_fill: Rgba,
}

const WAIT_FILL: Rgba = c(0xe0a422);
const LIGHT_STATUS: [Rgba; 5] = [
    c(0x1c58a8),
    c(0x1f7a45),
    c(0x86580a),
    c(0xb92f26),
    c(0x9c2820),
];
const DARK_STATUS: [Rgba; 5] = [
    c(0x7fb2f0),
    c(0x6cc98f),
    c(0xe6b655),
    c(0xf08379),
    c(0xf4a59d),
];

const INK_LIGHT: Colors = Colors {
    bg: c(0xf9f9f8),
    rail: c(0xeeeeec),
    side: c(0xf4f4f2),
    bar: c(0xf6f6f4),
    line: c(0xdadad6),
    text: c(0x1f2022),
    text_2: c(0x585a5e),
    off: c(0x6b6d72),
    accent: c(0x1f2022),
    accent_ink: c(0xf9f9f8),
    selection: c(0xe3e3dd),
    running: LIGHT_STATUS[0],
    done: LIGHT_STATUS[1],
    wait: LIGHT_STATUS[2],
    fail: LIGHT_STATUS[3],
    fail_text: LIGHT_STATUS[4],
    scrim: ca(0x1d1a1466),
    wait_fill: WAIT_FILL,
};
const INK_DARK: Colors = Colors {
    bg: c(0x1a1815),
    rail: c(0x14120f),
    side: c(0x1f1c18),
    bar: c(0x221f1b),
    line: c(0x38332b),
    text: c(0xece7dc),
    text_2: c(0xa8a193),
    off: c(0x8a8375),
    accent: c(0xece7dc),
    accent_ink: c(0x1a1815),
    selection: c(0x4a4128),
    running: DARK_STATUS[0],
    done: DARK_STATUS[1],
    wait: DARK_STATUS[2],
    fail: DARK_STATUS[3],
    fail_text: DARK_STATUS[4],
    scrim: ca(0x000000b3),
    wait_fill: WAIT_FILL,
};
const METRO_LIGHT: Colors = Colors {
    bg: c(0xf7f9fd),
    rail: c(0xe9eff9),
    side: c(0xf1f5fc),
    bar: c(0xeef3fb),
    line: c(0xd5deee),
    text: c(0x14233a),
    text_2: c(0x4d5b73),
    off: c(0x66728a),
    accent: c(0x0052a4),
    accent_ink: c(0xffffff),
    selection: c(0xd8e6ff),
    running: c(0x0052a4),
    done: LIGHT_STATUS[1],
    wait: LIGHT_STATUS[2],
    fail: LIGHT_STATUS[3],
    fail_text: LIGHT_STATUS[4],
    scrim: ca(0x1d1a1466),
    wait_fill: WAIT_FILL,
};
const METRO_DARK: Colors = Colors {
    bg: c(0x0e1624),
    rail: c(0x0a111c),
    side: c(0x121c2c),
    bar: c(0x142034),
    line: c(0x25344d),
    text: c(0xe4ebf7),
    text_2: c(0x9fb0cb),
    off: c(0x7d8ca6),
    accent: c(0x6aa6ff),
    accent_ink: c(0x0a1424),
    selection: c(0x1f3a66),
    running: c(0x6aa6ff),
    done: DARK_STATUS[1],
    wait: DARK_STATUS[2],
    fail: DARK_STATUS[3],
    fail_text: DARK_STATUS[4],
    scrim: ca(0x000000b3),
    wait_fill: WAIT_FILL,
};
const CELADON_LIGHT: Colors = Colors {
    bg: c(0xf6f9f7),
    rail: c(0xe6eeea),
    side: c(0xeff4f1),
    bar: c(0xebf1ee),
    line: c(0xcfdcd6),
    text: c(0x15251f),
    text_2: c(0x4a5d55),
    off: c(0x5f7068),
    accent: c(0x1f6b73),
    accent_ink: c(0xffffff),
    selection: c(0xcfe6e2),
    running: LIGHT_STATUS[0],
    done: LIGHT_STATUS[1],
    wait: LIGHT_STATUS[2],
    fail: LIGHT_STATUS[3],
    fail_text: LIGHT_STATUS[4],
    scrim: ca(0x1d1a1466),
    wait_fill: WAIT_FILL,
};
const CELADON_DARK: Colors = Colors {
    bg: c(0x0f1a18),
    rail: c(0x0b1413),
    side: c(0x132120),
    bar: c(0x142321),
    line: c(0x274039),
    text: c(0xe1efe9),
    text_2: c(0x98b3aa),
    off: c(0x7a948b),
    accent: c(0x6cc1c4),
    accent_ink: c(0x08201f),
    selection: c(0x1c4a48),
    running: DARK_STATUS[0],
    done: DARK_STATUS[1],
    wait: DARK_STATUS[2],
    fail: DARK_STATUS[3],
    fail_text: DARK_STATUS[4],
    scrim: ca(0x000000b3),
    wait_fill: WAIT_FILL,
};

impl Colors {
    pub fn of(palette: Palette, scheme: Scheme) -> &'static Colors {
        match (palette, scheme) {
            (Palette::Ink, Scheme::Light) => &INK_LIGHT,
            (Palette::Ink, Scheme::Dark) => &INK_DARK,
            (Palette::Metro, Scheme::Light) => &METRO_LIGHT,
            (Palette::Metro, Scheme::Dark) => &METRO_DARK,
            (Palette::Celadon, Scheme::Light) => &CELADON_LIGHT,
            (Palette::Celadon, Scheme::Dark) => &CELADON_DARK,
        }
    }
}

/// App-wide current theme (a GPUI global). Read with `cx.global::<Theme>()`.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub palette: Palette,
    pub mode: Mode,
    /// `mode` resolved against the system appearance.
    pub scheme: Scheme,
}

impl Global for Theme {}

impl Theme {
    pub fn colors(&self) -> &'static Colors {
        Colors::of(self.palette, self.scheme)
    }

    /// Registers (or replaces) the global theme. Forced light/dark also sets the native window
    /// chrome; system mode releases it so the window follows the OS again.
    pub fn set(cx: &mut App, palette: Palette, mode: Mode) {
        cx.set_window_appearance(match mode {
            Mode::Light => Some(WindowAppearance::Light),
            Mode::Dark => Some(WindowAppearance::Dark),
            Mode::System => None,
        });
        let scheme = mode.resolve(cx.window_appearance());
        cx.set_global(Theme {
            palette,
            mode,
            scheme,
        });
    }

    /// Re-resolves `Mode::System` after the OS appearance changed.
    pub fn refresh_system(cx: &mut App) {
        let Theme { palette, mode, .. } = *cx.global::<Theme>();
        if mode == Mode::System {
            Theme::set(cx, palette, mode);
        }
    }
}

/// Font families. GPUI takes one family name; ".SystemUIFont" is its system UI font.
pub const FONT_UI: &str = ".SystemUIFont";
pub const FONT_SERIF: &str = "Iowan Old Style";
pub const FONT_MONO: &str = "Menlo";

/// Font sizes (xs, sm, md, lg, xl, 2xl).
pub const FS_XS: Pixels = px(12.0);
pub const FS_SM: Pixels = px(13.0);
pub const FS_MD: Pixels = px(14.0);
pub const FS_LG: Pixels = px(16.0);
pub const FS_XL: Pixels = px(20.0);
pub const FS_2XL: Pixels = px(24.0);

/// Spacing.
pub const SP_1: Pixels = px(4.0);
pub const SP_2: Pixels = px(8.0);
pub const SP_3: Pixels = px(12.0);
pub const SP_4: Pixels = px(16.0);
pub const SP_5: Pixels = px(24.0);

/// Corner radii.
pub const R_SM: Pixels = px(4.0);
pub const R_MD: Pixels = px(6.0);
pub const R_LG: Pixels = px(8.0);
pub const R_XL: Pixels = px(14.0);
pub const R_SHEET: Pixels = px(18.0);

#[cfg(test)]
mod tests {
    use super::*;

    const PALETTES: [Palette; 3] = [Palette::Ink, Palette::Metro, Palette::Celadon];
    const SCHEMES: [Scheme; 2] = [Scheme::Light, Scheme::Dark];

    fn all() -> impl Iterator<Item = (Palette, Scheme, &'static Colors)> {
        PALETTES
            .into_iter()
            .flat_map(|p| SCHEMES.into_iter().map(move |s| (p, s, Colors::of(p, s))))
    }

    fn luminance(c: Rgba) -> f32 {
        let lin = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (hi, lo) = (
            luminance(a).max(luminance(b)),
            luminance(a).min(luminance(b)),
        );
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn every_token_is_set() {
        for (p, s, k) in all() {
            let list = [
                k.bg,
                k.rail,
                k.side,
                k.bar,
                k.line,
                k.text,
                k.text_2,
                k.off,
                k.accent,
                k.accent_ink,
                k.selection,
                k.running,
                k.done,
                k.wait,
                k.fail,
                k.fail_text,
                k.scrim,
                k.wait_fill,
            ];
            assert!(
                list.iter().all(|x| x.a > 0.0),
                "{p:?} {s:?} has an unset token"
            );
        }
    }

    #[test]
    fn text_is_readable_on_surfaces() {
        for (p, s, k) in all() {
            for (name, surface) in [
                ("bg", k.bg),
                ("rail", k.rail),
                ("side", k.side),
                ("bar", k.bar),
            ] {
                assert!(
                    contrast(k.text, surface) >= 4.5,
                    "{p:?} {s:?} text on {name}"
                );
                assert!(
                    contrast(k.text_2, surface) >= 4.5,
                    "{p:?} {s:?} text-2 on {name}"
                );
            }
            assert!(
                contrast(k.accent_ink, k.accent) >= 4.5,
                "{p:?} {s:?} accent-ink on accent"
            );
        }
    }

    #[test]
    fn mode_resolves_against_system_appearance() {
        use WindowAppearance::*;
        for a in [Light, VibrantLight, Dark, VibrantDark] {
            assert_eq!(Mode::Light.resolve(a), Scheme::Light);
            assert_eq!(Mode::Dark.resolve(a), Scheme::Dark);
        }
        assert_eq!(Mode::System.resolve(Light), Scheme::Light);
        assert_eq!(Mode::System.resolve(VibrantLight), Scheme::Light);
        assert_eq!(Mode::System.resolve(Dark), Scheme::Dark);
        assert_eq!(Mode::System.resolve(VibrantDark), Scheme::Dark);
    }

    #[test]
    fn hex_conversion() {
        let k = c(0x1f7a45);
        assert_eq!((k.r * 255.0).round() as u8, 0x1f);
        assert_eq!((ca(0x1d1a1466).a * 255.0).round() as u8, 0x66);
    }
}
