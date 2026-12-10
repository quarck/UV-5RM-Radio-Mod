pub(crate) mod boot;
pub(crate) mod cps;
mod backdrop;
mod icons;
mod launcher;
mod list;
mod modes;
mod scan;
mod standby;

pub(crate) use list::{draw_list, Cache, ListSource};

use crate::app;
use crate::device::display::Display;
use cortex_m::peripheral::SYST;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

pub(crate) const SCREEN_W: i32 = crate::drivers::st7735::WIDTH as i32;
pub(crate) const SCREEN_H: i32 = crate::drivers::st7735::HEIGHT as i32;

pub(crate) fn clear_strip<D>(lcd: &mut D, y: i32, h: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    Rectangle::new(Point::new(0, y), Size::new(SCREEN_W as u32, h as u32))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::BLACK))
        .draw(lcd)
        .ok();
}

/// Text for the screen, or nothing if it isn't ASCII, which is all the fonts draw.
/// Saves the 600 bytes of flash a full UTF-8 check costs.
pub fn ascii_str(bytes: &[u8]) -> &str {
    if bytes.is_ascii() {
        // SAFETY: ASCII is always valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(bytes) }
    } else {
        ""
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct TextBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> TextBuf<N> {
    pub fn new() -> Self {
        TextBuf {
            buf: [0; N],
            len: 0,
        }
    }

    pub fn as_str(&self) -> &str {
        ascii_str(&self.buf[..self.len])
    }
}

/// Where text goes, in place of `core::fmt::Write`: the firmware formats
/// its own numbers (see `TextBuf::num`), so none of the `core::fmt`
/// machinery is linked.
pub trait Sink {
    fn put(&mut self, s: &str);
}

impl<const N: usize> Sink for TextBuf<N> {
    fn put(&mut self, s: &str) {
        self.len = push_bytes(&mut self.buf, self.len, s.as_bytes());
    }
}

/// Appends what fits of `bytes` at `len`; returns the new length.
fn push_bytes(buf: &mut [u8], len: usize, bytes: &[u8]) -> usize {
    let n = bytes.len().min(buf.len() - len);
    buf[len..len + n].copy_from_slice(&bytes[..n]);
    len + n
}

/// Appends `v` in `base` (10, 8 or 16, upper case), padded on the left with
/// `fill` to at least `width` characters; returns the new length.
#[inline(never)]
fn push_num(
    buf: &mut [u8],
    len: usize,
    mut v: u32,
    width: u8,
    fill: u8,
    base: u32,
) -> usize {
    let mut tmp = [0u8; 11]; // u32::MAX in octal
    let mut i = tmp.len();
    loop {
        i -= 1;
        let d = (v % base) as u8;
        tmp[i] = if d < 10 { b'0' + d } else { b'A' - 10 + d };
        v /= base;
        if v == 0 {
            break;
        }
    }
    while tmp.len() - i < width as usize && i > 0 {
        i -= 1;
        tmp[i] = fill;
    }
    push_bytes(buf, len, &tmp[i..])
}

impl<const N: usize> TextBuf<N> {
    #[inline(always)]
    pub fn s(&mut self, s: &str) -> &mut Self {
        self.put(s);
        self
    }

    #[inline(always)]
    pub fn ch(&mut self, c: u8) -> &mut Self {
        self.len = push_bytes(&mut self.buf, self.len, &[c]);
        self
    }

    #[inline(always)]
    pub fn num(&mut self, v: u32, width: u8, fill: u8, base: u32) -> &mut Self {
        self.len = push_num(&mut self.buf, self.len, v, width, fill, base);
        self
    }

    /// Decimal.
    #[inline(always)]
    pub fn u(&mut self, v: u32) -> &mut Self {
        self.num(v, 0, b'0', 10)
    }

    /// Decimal, zero-padded to `width` digits.
    #[inline(always)]
    pub fn u0(&mut self, v: u32, width: u8) -> &mut Self {
        self.num(v, width, b'0', 10)
    }

    /// Signed decimal.
    #[inline(always)]
    pub fn i(&mut self, v: i32) -> &mut Self {
        if v < 0 {
            self.ch(b'-');
        }
        self.u(v.unsigned_abs())
    }
}

pub struct UiState {
    last_mode: Option<app::Mode>,
    standby: standby::Cache,
    list: list::Cache,
    scan: scan::Cache,
    range: modes::RangeCache,
}

impl UiState {
    pub fn new() -> Self {
        UiState {
            last_mode: None,
            standby: standby::Cache::new(),
            list: list::Cache::new(),
            scan: scan::Cache::new(),
            range: modes::RangeCache::new(),
        }
    }
}

#[allow(dead_code)]
fn draw_stack_probe<D>(lcd: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    use embedded_graphics::mono_font::{ascii::FONT_6X10, MonoTextStyle};
    use embedded_graphics::text::Text;

    let (used, free) = crate::hal::stackprobe::high_water();
    let mut t: TextBuf<16> = TextBuf::new();
    t.s("U").u(used).s(" F").u(free);

    let y = SCREEN_H - 10;
    clear_strip(lcd, y, 10);
    Text::new(
        t.as_str(),
        Point::new(1, y + 8),
        MonoTextStyle::new(&FONT_6X10, Rgb565::new(31, 63, 0)),
    )
    .draw(lcd)
    .ok();
}

#[inline(never)]
pub fn draw(
    display: &mut Display<'_>,
    app: &mut app::App<'_>,
    state: &mut UiState,
    syst: &mut SYST,
) {
    let lcd = display.as_draw_target();
    let mode = app.mode();
    if state.last_mode != Some(mode) {
        state.standby = standby::Cache::new();
        state.list = list::Cache::new();
        state.scan = scan::Cache::new();
        state.range = modes::RangeCache::new();
    }
    state.last_mode = Some(mode);
    match mode {
        app::Mode::AppMenu => {
            launcher::draw_app_menu(lcd, app, &mut state.list)
        }
        app::Mode::Scan => scan::draw_scan(lcd, app, &mut state.scan),
        app::Mode::ModeMenu => {
            modes::draw_menu(lcd, app, &mut state.list)
        }
        app::Mode::RangeInput => {
            modes::draw_range(lcd, app, &mut state.range)
        }
        app::Mode::External(_) => app::overlay::draw(lcd, app, syst),
        _ => standby::draw_standby(lcd, app, &mut state.standby),
    };
}
