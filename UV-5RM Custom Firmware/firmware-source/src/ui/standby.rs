use super::{icons, TextBuf, SCREEN_H, SCREEN_W};
use crate::app::{self, ChannelDisplayMode};
use crate::device::radio::{Modulation, Power, SubAudio};
use embedded_graphics::mono_font::{
    ascii::{FONT_5X8, FONT_6X10, FONT_9X18},
    MonoFont, MonoTextStyle,
};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;

const BG: Rgb565 = Rgb565::BLACK;
const FG: Rgb565 = Rgb565::WHITE;
const ACCENT: Rgb565 = Rgb565::new(24, 8, 4);
const STATUS_BG: Rgb565 = Rgb565::BLACK;
const AMBER: Rgb565 = Rgb565::new(31, 50, 0);
const ALERT: Rgb565 = Rgb565::new(31, 8, 4);
const GREEN: Rgb565 = Rgb565::new(0, 55, 6);
const DIM: Rgb565 = Rgb565::new(13, 26, 13);
const HAIR: Rgb565 = Rgb565::new(6, 12, 6);
const SLAVE: Rgb565 = Rgb565::new(20, 40, 20);

const MARGIN: i32 = 6;
const RIGHT_MARGIN: i32 = 6;
const STRIPE_W: i32 = 3;

const STATUS_HEIGHT: i32 = 12;
const ROW1_H: i32 = 12;
const ROW2_H: i32 = 22;
const ROW3_H: i32 = 12;
const BAND_HEIGHT: i32 = ROW1_H + ROW2_H + ROW3_H;
const BAND_TOP0: i32 = STATUS_HEIGHT + 1;
const BAND_TOP1: i32 = BAND_TOP0 + BAND_HEIGHT + 1;
const METER_RULE_Y: i32 = BAND_TOP1 + BAND_HEIGHT;
const METER_TOP: i32 = METER_RULE_Y + 2;
const METER_H: i32 = 14;

const TINY_W: i32 = FONT_5X8.character_size.width as i32;
const SMALL_W: i32 = FONT_6X10.character_size.width as i32;
const BIG_W: i32 = FONT_9X18.character_size.width as i32;

const CONTENT_X: i32 = STRIPE_W;
const LABEL_X: i32 = MARGIN + 22;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Snapshot {
    is_transmitting: bool,
    power_save: bool,
    dual_standby: bool,
    key_locked: bool,
    master_index: usize,
    dtmf_dial_active: bool,
    dtmf_dial_len: usize,
    channel_input_len: usize,
    freq_input_len: usize,
    tx_prohibited: bool,
    no_channels_notice: bool,
    sides: [SideSnapshot; 2],
}

pub(super) struct Cache {
    structural: Option<Snapshot>,
    battery: Option<(u8, u16)>,
    rx_status: [Option<RxStatusState>; 2],
    tx_elapsed: Option<u32>,
    /// Uptime (100us units) of the last battery redraw.
    battery_at: u32,
    meter: Option<MeterState>,
    /// Uptime (100us units) of the last live receive meter redraw.
    meter_at: u32,
    spectrum: SpectrumCache,
}

impl Cache {
    pub fn new() -> Self {
        Cache {
            structural: None,
            battery: None,
            rx_status: [None, None],
            tx_elapsed: None,
            battery_at: 0,
            meter: None,
            meter_at: 0,
            spectrum: SpectrumCache::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum RxStatusText {
    None,
    Rx,
    Tx,
    LastSignal,
}

#[derive(Clone, Copy, PartialEq)]
struct RxStatusState {
    text: RxStatusText,
}

#[derive(Clone, Copy, PartialEq)]
struct MeterState {
    tx: bool,
    /// TX: mic bar segments. RX: S step, 1-9 = S1-S9, 10-13 = S9+10..+40.
    level: u8,
    live: bool,
    /// RX: false when there is no reading to show ("--").
    reading: bool,
    side: Option<u8>,
}

#[derive(Clone, Copy, PartialEq)]
struct SideSnapshot {
    freq_hz: u32,
    is_channel_mode: bool,
    channel_num: u16,
    modulation: Modulation,
    power: Power,
    subaudio_tx: SubAudio,
    subaudio_rx: SubAudio,
    offset_hz: u32,
    freq_dir: u8,
    wide_band: bool,
    reversed: bool,
}

impl Snapshot {
    fn overlay_active(&self) -> bool {
        self.tx_prohibited || self.no_channels_notice
    }

    fn flags(&self) -> (bool, bool, bool, bool) {
        (
            self.is_transmitting,
            self.power_save,
            self.dual_standby,
            self.key_locked,
        )
    }

    fn capture(app: &app::App) -> Self {
        let is_transmitting = app.is_transmitting();
        let master_index = app.master_index();
        let side = |i: usize| -> SideSnapshot {
            let transmitting_here = is_transmitting && i == master_index;
            let freq_hz = if transmitting_here {
                app.side_tx_freq_hz(i)
            } else {
                app.side_freq_hz(i)
            };
            SideSnapshot {
                freq_hz,
                is_channel_mode: app.side_is_channel_mode(i),
                channel_num: app.side_channel_num(i),
                modulation: app.side_modulation(i),
                power: app.side_power(i),
                subaudio_tx: app.side_subaudio_tx(i),
                subaudio_rx: app.side_subaudio_rx(i),
                offset_hz: app.side_offset_hz(i),
                freq_dir: app.side_freq_dir(i),
                wide_band: app.side_wide_band(i),
                reversed: app.side_reversed(i),
            }
        };
        Snapshot {
            is_transmitting,
            power_save: app.power_save_active(),
            dual_standby: app.dual_standby_enabled(),
            key_locked: app.is_key_locked(),
            master_index,
            dtmf_dial_active: app.dtmf_dial_active(),
            dtmf_dial_len: app.dtmf_dial_len(),
            channel_input_len: app.channel_input_len(),
            freq_input_len: app.freq_input_len(),
            tx_prohibited: app.tx_prohibited(),
            no_channels_notice: app.no_channels_notice(),
            sides: [side(0), side(1)],
        }
    }
}

fn fill<D>(lcd: &mut D, x: i32, y: i32, w: i32, h: i32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    if w <= 0 || h <= 0 {
        return;
    }
    Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32))
        .into_styled(PrimitiveStyle::with_fill(color))
        .draw(lcd)
        .ok();
}

fn text<D>(
    lcd: &mut D,
    s: &str,
    font: &MonoFont,
    x: i32,
    baseline: i32,
    color: Rgb565,
) where
    D: DrawTarget<Color = Rgb565>,
{
    Text::new(s, Point::new(x, baseline), MonoTextStyle::new(font, color))
        .draw(lcd)
        .ok();
}

fn text_right<D>(
    lcd: &mut D,
    s: &str,
    font: &MonoFont,
    baseline: i32,
    color: Rgb565,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let w = s.len() as i32 * font.character_size.width as i32;
    text(lcd, s, font, SCREEN_W - RIGHT_MARGIN - w, baseline, color);
}

/// Where side `i` is drawn, or `None` when it isn't: in spectrum mode only
/// the master VFO is shown, in the top half.
fn side_top(app: &app::App, i: usize) -> Option<i32> {
    if app.mode() == app::Mode::Spectrum {
        (i == app.master_index()).then_some(BAND_TOP0)
    } else if i == 0 {
        Some(BAND_TOP0)
    } else {
        Some(BAND_TOP1)
    }
}

fn full_redraw<D>(lcd: &mut D, app: &app::App, snap: &Snapshot)
where
    D: DrawTarget<Color = Rgb565>,
{
    fill(lcd, 0, 0, SCREEN_W, SCREEN_H, BG);
    fill(lcd, 0, 0, SCREEN_W, STATUS_HEIGHT, STATUS_BG);
    fill(lcd, 0, STATUS_HEIGHT, SCREEN_W, 1, ACCENT);
    fill(lcd, 0, BAND_TOP1 - 1, SCREEN_W, 1, HAIR);
    if app.mode() != app::Mode::Spectrum {
        fill(lcd, MARGIN, METER_RULE_Y, SCREEN_W - 2 * MARGIN, 1, HAIR);
    }

    draw_flags(lcd, app);
    for i in 0..2 {
        let Some(top) = side_top(app, i) else {
            continue;
        };
        draw_stripe(lcd, snap, i, top);
        draw_row1(lcd, app, i, top);
        draw_row2(lcd, app, i, top);
        draw_row3(lcd, app, i, top);
    }

    if app.tx_prohibited() {
        draw_overlay(lcd, "TX PROHIBITED", ALERT);
    } else if app.no_channels_notice() {
        draw_overlay(lcd, "NO CHANNELS", AMBER);
    }
}

pub fn draw_standby<D>(lcd: &mut D, app: &app::App, cache: &mut Cache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let snap = Snapshot::capture(app);

    let overlay_active = snap.overlay_active();
    let prev_overlay_active = cache
        .structural
        .as_ref()
        .map(|p| p.overlay_active())
        .unwrap_or(false);
    let overlay_content_changed = cache.structural.as_ref().map_or(true, |p| {
        p.tx_prohibited != snap.tx_prohibited
            || p.no_channels_notice != snap.no_channels_notice
    });
    let first_frame = cache.structural.is_none();

    let did_full_redraw = if overlay_active {
        first_frame || !prev_overlay_active || overlay_content_changed
    } else {
        first_frame || prev_overlay_active
    };

    if did_full_redraw {
        full_redraw(lcd, app, &snap);
    } else if !overlay_active {
        let prev = cache.structural.as_ref().unwrap(); // Some, since !first_frame here

        let tx_state_changed = prev.is_transmitting != snap.is_transmitting;
        let master_changed = prev.master_index != snap.master_index;

        if prev.flags() != snap.flags() {
            draw_flags(lcd, app);
        }
        if snap.is_transmitting {
            draw_tx_timer(lcd, app, &mut cache.tx_elapsed, tx_state_changed);
        } else if tx_state_changed {
            cache.tx_elapsed = None;
        }

        for i in 0..2usize {
            let Some(top) = side_top(app, i) else {
                continue;
            };
            let p = &prev.sides[i];
            let s = &snap.sides[i];
            let is_master = i == snap.master_index;
            let p_tx_here = prev.is_transmitting && i == prev.master_index;
            let s_tx_here = snap.is_transmitting && i == snap.master_index;

            if master_changed || p_tx_here != s_tx_here {
                draw_stripe(lcd, &snap, i, top);
            }

            let row1_input_changed = if is_master {
                prev.channel_input_len != snap.channel_input_len
            } else {
                prev.dtmf_dial_active != snap.dtmf_dial_active
            };
            if master_changed
                || row1_input_changed
                || (p.is_channel_mode, p.channel_num)
                    != (s.is_channel_mode, s.channel_num)
            {
                draw_row1(lcd, app, i, top);
            }

            let row2_input_changed = if is_master {
                prev.freq_input_len != snap.freq_input_len
            } else {
                prev.dtmf_dial_active != snap.dtmf_dial_active
                    || (snap.dtmf_dial_active
                        && prev.dtmf_dial_len != snap.dtmf_dial_len)
            };
            if master_changed
                || row2_input_changed
                || p.freq_hz != s.freq_hz
                || (p.is_channel_mode, p.channel_num)
                    != (s.is_channel_mode, s.channel_num)
            {
                draw_row2(lcd, app, i, top);
            }

            let row3_input_changed =
                !is_master && prev.dtmf_dial_active != snap.dtmf_dial_active;
            if master_changed
                || row3_input_changed
                || p_tx_here != s_tx_here
                || (
                    p.modulation,
                    p.power,
                    p.subaudio_tx,
                    p.subaudio_rx,
                    p.offset_hz,
                    p.freq_dir,
                    p.wide_band,
                    p.reversed,
                ) != (
                    s.modulation,
                    s.power,
                    s.subaudio_tx,
                    s.subaudio_rx,
                    s.offset_hz,
                    s.freq_dir,
                    s.wide_band,
                    s.reversed,
                )
            {
                draw_row3(lcd, app, i, top);
            }
        }
    }
    // else: overlay_active and unchanged from last tick -- already fully
    // painted, nothing structural to touch.

    cache.structural = Some(snap);

    draw_battery(
        lcd,
        app,
        &mut cache.battery,
        &mut cache.battery_at,
        did_full_redraw,
    );
    for i in 0..2usize {
        let Some(top) = side_top(app, i) else {
            continue;
        };
        draw_rx_status(
            lcd,
            app,
            i,
            top,
            &mut cache.rx_status[i],
            did_full_redraw,
        );
    }
    if app.mode() == app::Mode::Spectrum {
        draw_spectrum(lcd, app, &mut cache.spectrum, did_full_redraw);
    } else {
        draw_meter(
            lcd,
            app,
            &mut cache.meter,
            &mut cache.meter_at,
            did_full_redraw,
        );
    }
}

fn draw_overlay<D>(lcd: &mut D, label: &str, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    let width = label.len() as i32 * SMALL_W + 16;
    let x = (SCREEN_W - width) / 2;
    let y = SCREEN_H / 2 - 11;
    fill(lcd, x, y, width, 22, BG);
    icons::draw_outline(
        lcd,
        Point::new(x, y),
        Size::new(width as u32, 22),
        color,
    );
    text(
        lcd,
        label,
        &FONT_6X10,
        x + 8,
        y + FONT_6X10.baseline as i32 + 6,
        color,
    );
}

// status bar

const FLAGS_W: i32 = 100;

fn draw_flags<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    fill(lcd, 0, 0, FLAGS_W, STATUS_HEIGHT, STATUS_BG);
    let baseline = FONT_5X8.baseline as i32 + 2;
    let mut x = 4;

    if app.is_transmitting() {
        render_tx_timer(lcd, app);
        x += 5 * SMALL_W + 5;
    } else {
        for (on, label, color) in [
            (app.power_save_active(), "PS", DIM),
            (app.dual_standby_enabled(), "DWR", ACCENT),
        ] {
            if on {
                text(lcd, label, &FONT_5X8, x, baseline, color);
                x += (label.len() as i32 + 1) * TINY_W;
            }
        }
    }
    if app.is_key_locked() {
        icons::draw_padlock(lcd, x, 2, AMBER);
    }
    let short = app.chan_mode_short();
    text(
        lcd,
        short,
        &FONT_5X8,
        FLAGS_W - short.len() as i32 * TINY_W - 2,
        baseline,
        ACCENT,
    );
}

fn render_tx_timer<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    let secs = app.tx_elapsed_seconds();
    let mut buf: TextBuf<8> = TextBuf::new();
    buf.u0(secs as u32 / 60, 2).s(":").u0(secs as u32 % 60, 2);
    text(
        lcd,
        buf.as_str(),
        &FONT_6X10,
        4,
        FONT_6X10.baseline as i32 + 2,
        ALERT,
    );
}

fn draw_tx_timer<D>(
    lcd: &mut D,
    app: &app::App,
    last: &mut Option<u32>,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let secs = app.tx_elapsed_seconds();
    if !force && *last == Some(secs) {
        return;
    }
    *last = Some(secs);
    draw_flags(lcd, app);
}

/// The battery readout redraws at most this often (100us units): every screen
/// update is heard as a click in the receive audio.
const BATTERY_INTERVAL: u32 = 600_000;

fn draw_battery<D>(
    lcd: &mut D,
    app: &app::App,
    last: &mut Option<(u8, u16)>,
    last_at: &mut u32,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let state = (app.battery_bars(), app.battery_voltage_cv());
    if !force && *last == Some(state) {
        return;
    }
    let now = crate::hal::uptime::now32();
    if !force
        && last.is_some()
        && now.wrapping_sub(*last_at) < BATTERY_INTERVAL
    {
        return;
    }
    *last_at = now;
    *last = Some(state);
    let (bars, cv) = state;

    let icon_x = SCREEN_W - RIGHT_MARGIN - icons::BATTERY_W;
    fill(
        lcd,
        FLAGS_W,
        0,
        SCREEN_W - FLAGS_W,
        STATUS_HEIGHT,
        STATUS_BG,
    );

    let mut volts: TextBuf<8> = TextBuf::new();
    volts.u(cv as u32 / 100).s(".").u0(cv as u32 % 100, 2).s("V");
    let volts = volts.as_str();
    text(
        lcd,
        volts,
        &FONT_5X8,
        icon_x - 4 - volts.len() as i32 * TINY_W,
        FONT_5X8.baseline as i32 + 2,
        DIM,
    );
    let charge = match bars {
        0 | 1 => ALERT,
        2 => AMBER,
        _ => GREEN,
    };
    icons::draw_battery(lcd, icon_x, 1, bars, DIM, charge);
}

// bands

fn draw_stripe<D>(lcd: &mut D, snap: &Snapshot, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let master = i == snap.master_index;
    let color = if snap.is_transmitting && master {
        ALERT
    } else if master {
        ACCENT
    } else {
        HAIR
    };
    fill(lcd, 0, top, STRIPE_W, BAND_HEIGHT, color);
}

fn draw_rx_status<D>(
    lcd: &mut D,
    app: &app::App,
    i: usize,
    top: i32,
    last: &mut Option<RxStatusState>,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let is_master = i == app.master_index();
    let is_watching = i == app.watching_index();
    let transmitting_here = app.is_transmitting() && is_master;

    let text_kind = if transmitting_here {
        RxStatusText::Tx
    } else if is_watching && (app.is_monitor() || app.rssi_open()) {
        // Steady, not blinking: every screen update is heard as a click in
        // the receive audio.
        RxStatusText::Rx
    } else if app.last_signal_side() == Some(i) {
        RxStatusText::LastSignal
    } else {
        RxStatusText::None
    };

    let state = RxStatusState { text: text_kind };
    if !force && *last == Some(state) {
        return;
    }
    *last = Some(state);

    fill(lcd, CONTENT_X, top, LABEL_X - CONTENT_X, ROW1_H, BG);
    let (label, color) = match text_kind {
        RxStatusText::Tx => ("TX", ALERT),
        RxStatusText::Rx => ("RX", GREEN),
        RxStatusText::LastSignal => (">>", AMBER),
        RxStatusText::None => return,
    };
    text(
        lcd,
        label,
        &FONT_6X10,
        MARGIN,
        top + FONT_6X10.baseline as i32 + 2,
        color,
    );
}

fn draw_row1<D>(lcd: &mut D, app: &app::App, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    fill(lcd, LABEL_X, top, SCREEN_W - LABEL_X, ROW1_H, BG);
    let is_master = i == app.master_index();
    let baseline = top + FONT_6X10.baseline as i32 + 2;

    if !is_master && app.dtmf_dial_active() {
        return;
    }
    if is_master && app.channel_input_len() > 0 {
        draw_channel_number_input(lcd, app, baseline);
        return;
    }

    let mut label: TextBuf<8> = TextBuf::new();
    if app.side_is_channel_mode(i) {
        label.s("M").u0(app.side_channel_num(i) as u32 + 1, 3);
    } else {
        label.s("VFO");
    }
    text(
        lcd,
        label.as_str(),
        &FONT_6X10,
        LABEL_X,
        baseline,
        if is_master { ACCENT } else { DIM },
    );

    if app.channel_display_mode() == ChannelDisplayMode::Frequency {
        let name = app.side_name_str(i);
        if app.side_is_channel_mode(i) && !name.is_empty() {
            let name = &name[..name.len().min(12)];
            text_right(
                lcd,
                name,
                &FONT_5X8,
                top + FONT_5X8.baseline as i32 + 3,
                DIM,
            );
        }
    }
}

fn draw_row2<D>(lcd: &mut D, app: &app::App, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let y = top + ROW1_H;
    fill(lcd, CONTENT_X, y, SCREEN_W - CONTENT_X, ROW2_H, BG);
    let is_master = i == app.master_index();
    let transmitting_here = app.is_transmitting() && is_master;
    let baseline = y + FONT_9X18.baseline as i32 + 3;
    let channel_mode = app.side_is_channel_mode(i);
    let name = app.side_name_str(i);
    let has_name = channel_mode && !name.is_empty();
    let fg = if is_master { FG } else { SLAVE };

    let freq_hz = if transmitting_here {
        app.side_tx_freq_hz(i)
    } else {
        app.side_freq_hz(i)
    };

    if is_master && app.freq_input_len() > 0 {
        draw_freq_input(lcd, app, baseline);
    } else if !is_master && app.dtmf_dial_active() {
        draw_dtmf_dial_input(lcd, app, y + FONT_6X10.baseline as i32 + 5);
    } else {
        match app.channel_display_mode() {
            ChannelDisplayMode::NameFreq if has_name => {
                let shown = &name[..name.len().min(10)];
                text(lcd, shown, &FONT_9X18, CONTENT_X + 3, baseline, fg);
                let mut freq_line: TextBuf<12> = TextBuf::new();
                freq_line
                    .u(freq_hz / 1_000_000)
                    .s(".")
                    .u0(freq_hz / 100 % 10_000, 4);
                text_right(lcd, freq_line.as_str(), &FONT_6X10, baseline, fg);
            }
            ChannelDisplayMode::Name if has_name => {
                let shown = &name[..name.len().min(16)];
                text_right(lcd, shown, &FONT_9X18, baseline, fg);
            }
            _ => draw_frequency(lcd, freq_hz, baseline, fg),
        }
    }
}

fn draw_row3<D>(lcd: &mut D, app: &app::App, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let y = top + ROW1_H + ROW2_H;
    fill(lcd, CONTENT_X, y, SCREEN_W - CONTENT_X, ROW3_H, BG);
    if i == app.master_index() || !app.dtmf_dial_active() {
        draw_mode_line(lcd, app, i, y + FONT_5X8.baseline as i32 + 2);
    }
}

pub(crate) fn draw_frequency<D>(
    lcd: &mut D,
    freq_hz: u32,
    baseline_y: i32,
    color: Rgb565,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let mhz = freq_hz / 1_000_000;
    let frac = (freq_hz % 1_000_000) / 10; // 5 fractional digits (kHz + 2 extra)

    let mut head: TextBuf<8> = TextBuf::new();
    head.num(mhz, 3, b' ', 10).s(".").u0(frac / 100, 3);
    let mut tail: TextBuf<4> = TextBuf::new();
    tail.u0(frac % 100, 2);

    let head_w = head.as_str().len() as i32 * BIG_W;
    let tail_w = tail.as_str().len() as i32 * SMALL_W;
    let x = SCREEN_W - RIGHT_MARGIN - tail_w - head_w;

    text(lcd, head.as_str(), &FONT_9X18, x, baseline_y, color);
    text(
        lcd,
        tail.as_str(),
        &FONT_6X10,
        x + head_w,
        baseline_y - FONT_9X18.baseline as i32 + FONT_6X10.baseline as i32,
        color,
    );
}

/// Mid-entry VFO frequency: `"xxx.x--"`
fn draw_freq_input<D>(lcd: &mut D, app: &app::App, baseline_y: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let len = app.freq_input_len();
    let mut buf: TextBuf<8> = TextBuf::new();
    for pos in 0..6usize {
        if pos == 3 {
            buf.s(".");
        }
        if pos < len {
            buf.u(app.freq_input_digit(pos) as u32);
        } else {
            buf.s("-");
        }
    }
    let w = buf.as_str().len() as i32 * BIG_W;
    text(
        lcd,
        buf.as_str(),
        &FONT_9X18,
        SCREEN_W - RIGHT_MARGIN - w,
        baseline_y,
        AMBER,
    );
}

fn draw_channel_number_input<D>(lcd: &mut D, app: &app::App, baseline_y: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let len = app.channel_input_len();
    let mut buf: TextBuf<8> = TextBuf::new();
    buf.s("M");
    for pos in 0..3usize {
        if pos + len < 3 {
            buf.s("-");
        } else {
            buf.u(app.freq_input_digit(pos + len - 3) as u32);
        }
    }
    text(lcd, buf.as_str(), &FONT_6X10, LABEL_X, baseline_y, AMBER);
}

fn draw_dtmf_dial_input<D>(lcd: &mut D, app: &app::App, baseline_y: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let len = app.dtmf_dial_len();
    let cap = app.dtmf_dial_capacity();
    let mut buf: TextBuf<17> = TextBuf::new();
    buf.s(">");
    for pos in 0..cap {
        if pos < len {
            buf.ch(dtmf_char(app.dtmf_dial_digit(pos)) as u8);
        } else {
            buf.s("-");
        }
    }
    text(lcd, buf.as_str(), &FONT_6X10, MARGIN, baseline_y, AMBER);
}

fn tone_mode_label(tx: SubAudio, rx: SubAudio) -> &'static str {
    match (tx, rx) {
        (SubAudio::None, SubAudio::None) => "",
        (SubAudio::Ctcss(_), SubAudio::None) => "Tone",
        (SubAudio::Ctcss(t), SubAudio::Ctcss(r)) if t == r => "TSQL",
        (
            SubAudio::Dcs {
                code: tc,
                inverted: ti,
            },
            SubAudio::Dcs {
                code: rc,
                inverted: ri,
            },
        ) if tc == rc && ti == ri => "DTCS",
        (SubAudio::None, SubAudio::Dcs { .. }) => "DTCS-R",
        (SubAudio::None, SubAudio::Ctcss(_)) => "TSQL-R",
        _ => "Cross",
    }
}

fn draw_mode_line<D>(lcd: &mut D, app: &app::App, i: usize, baseline_y: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let modulation = match app.side_modulation(i) {
        Modulation::Fm => "FM",
        Modulation::Am => "AM",
        Modulation::Usb => "USB",
        // Unreachable app-side (CW out of scope for this v1); kept only
        // because `Modulation` is shared with `drivers::fd6818b`.
        Modulation::Cw => "CW",
        Modulation::Cwf => "CWF",
    };
    let power = match app.side_power(i) {
        Power::Low => "LOW",
        Power::Mid => "MID",
        Power::High => "HIGH",
    };
    let dir = if app.side_offset_hz(i) == 0 {
        ""
    } else {
        match app.side_freq_dir(i) {
            1 => "+",
            2 => "-",
            _ => "",
        }
    };

    let fields = [
        (modulation, DIM),
        (power, FG),
        (
            tone_mode_label(app.side_subaudio_tx(i), app.side_subaudio_rx(i)),
            ACCENT,
        ),
        (dir, DIM),
        (if app.side_wide_band(i) { "WIDE" } else { "NAR" }, DIM),
        (if app.side_reversed(i) { "R" } else { "" }, ALERT),
    ];

    let mut x = MARGIN;
    for (field, color) in fields {
        if field.is_empty() {
            continue;
        }
        text(lcd, field, &FONT_5X8, x, baseline_y, color);
        x += (field.len() as i32 + 1) * TINY_W;
    }
}

fn dtmf_char(v: u8) -> char {
    match v {
        0..=9 => (b'0' + v) as char,
        10..=13 => (b'A' + (v - 10)) as char,
        14 => '*',
        15 => '#',
        _ => '?',
    }
}

// bottom meter

const SEG_PITCH: i32 = 5;
const SEG_W: i32 = 4;
const SEG_MAX_H: i32 = 10;
const S_METER_SEGS: u8 = 13;
const MIC_BAR_SEGS: u8 = 18;
const S_METER_BAR_X: i32 =
    SCREEN_W - RIGHT_MARGIN - S_METER_SEGS as i32 * SEG_PITCH + 1;
const MIC_BAR_X: i32 = MARGIN + 22;

fn draw_seg<D>(lcd: &mut D, x: i32, base_y: i32, i: u8, fixed: Option<Rgb565>)
where
    D: DrawTarget<Color = Rgb565>,
{
    let h = (i as i32 + 1).min(SEG_MAX_H);
    let color = fixed.unwrap_or(if i < 9 {
        GREEN
    } else if i < 12 {
        AMBER
    } else {
        ALERT
    });
    fill(
        lcd,
        x + i as i32 * SEG_PITCH,
        base_y - h + 1,
        SEG_W,
        h,
        color,
    );
}

fn draw_bar<D>(
    lcd: &mut D,
    x: i32,
    base_y: i32,
    level: u8,
    total: u8,
    fixed: Option<Rgb565>,
) where
    D: DrawTarget<Color = Rgb565>,
{
    for i in 0..total {
        if i < level {
            draw_seg(lcd, x, base_y, i, fixed);
        } else {
            let h = (i as i32 + 1).min(SEG_MAX_H);
            fill(
                lcd,
                x + i as i32 * SEG_PITCH,
                base_y - h + 1,
                SEG_W,
                h,
                HAIR,
            );
        }
    }
}

fn meter_state(app: &app::App) -> MeterState {
    if app.is_transmitting() {
        let level = ((app.mic_level() as u16 * MIC_BAR_SEGS as u16 + 127) / 255)
            .min(MIC_BAR_SEGS as u16) as u8;
        return MeterState {
            tx: true,
            level,
            live: true,
            reading: false,
            side: None,
        };
    }

    let dual = app.dual_standby_enabled();
    if app.audio_open() {
        MeterState {
            tx: false,
            level: app.s_meter_level(),
            live: true,
            reading: true,
            side: dual.then(|| app.watching_index() as u8),
        }
    } else {
        match app.last_signal_peak() {
            Some((side, dbm)) => MeterState {
                tx: false,
                level: app::s_meter_level_of(dbm),
                live: false,
                reading: true,
                side: dual.then_some(side as u8),
            },
            None => MeterState {
                tx: false,
                level: 0,
                live: false,
                reading: false,
                side: None,
            },
        }
    }
}

/// While receiving, the live meter redraws only when the S step changes, and
/// at most this often (100us units): every screen update is heard as a click
/// in the receive audio.
const METER_RX_INTERVAL: u32 = 50_000;

fn draw_meter<D>(
    lcd: &mut D,
    app: &app::App,
    last: &mut Option<MeterState>,
    last_at: &mut u32,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let state = meter_state(app);
    let prev = *last;
    if !force && prev == Some(state) {
        return;
    }
    let live_rx = |s: &MeterState| s.live && !s.tx;
    let now = crate::hal::uptime::now32();
    if !force
        && live_rx(&state)
        && prev.is_some_and(|p| live_rx(&p))
        && now.wrapping_sub(*last_at) < METER_RX_INTERVAL
    {
        return;
    }
    if live_rx(&state) {
        *last_at = now;
    }
    *last = Some(state);

    let mode_changed = force || prev.map_or(true, |p| p.tx != state.tx);
    let text_changed = mode_changed
        || prev.map_or(true, |p| {
            (p.level, p.reading, p.live, p.side)
                != (state.level, state.reading, state.live, state.side)
        });
    let level_changed = mode_changed
        || prev
            .map_or(true, |p| (p.level, p.live) != (state.level, state.live));

    if mode_changed {
        fill(lcd, 0, METER_TOP, SCREEN_W, METER_H, BG);
    }
    let base_y = METER_TOP + METER_H - 2;
    let baseline = METER_TOP + FONT_5X8.baseline as i32 + 3;

    if state.tx {
        if text_changed {
            fill(lcd, 0, METER_TOP, MIC_BAR_X - 2, METER_H, BG);
            text(lcd, "MIC", &FONT_5X8, MARGIN, baseline, ALERT);
        }
        if level_changed {
            draw_bar(
                lcd,
                MIC_BAR_X,
                base_y,
                state.level,
                MIC_BAR_SEGS,
                Some(ALERT),
            );
        }
        return;
    }

    if text_changed {
        fill(lcd, 0, METER_TOP, S_METER_BAR_X - 3, METER_H, BG);
        let mut line: TextBuf<20> = TextBuf::new();
        if !state.live {
            line.s("LAST ");
        }
        if let Some(side) = state.side {
            line.s(if side == 0 { "A " } else { "B " });
        }
        if !state.reading {
            line.s("--");
        } else if state.level <= 9 {
            line.s("S").u(state.level as u32);
        } else {
            line.s("S9+").u((state.level - 9) as u32 * 10);
        }
        text(
            lcd,
            line.as_str(),
            &FONT_5X8,
            MARGIN,
            baseline,
            if state.live { FG } else { DIM },
        );
    }
    if level_changed {
        if state.live {
            draw_bar(
                lcd,
                S_METER_BAR_X,
                base_y,
                state.level,
                S_METER_SEGS,
                None,
            );
        } else {
            draw_bar(lcd, S_METER_BAR_X, base_y, 0, S_METER_SEGS, None);
            if state.level > 0 {
                draw_seg(lcd, S_METER_BAR_X, base_y, state.level - 1, None);
            }
        }
    }
}

// Spectrum mode: the lower half of the screen shows one bar per channel.

const SPEC_LABEL_TOP: i32 = BAND_TOP1;
const SPEC_LABEL_H: i32 = 11;
/// Bottom row of the bars, 3 px above the bottom of the screen.
const SPEC_BASE_Y: i32 = SCREEN_H - 4;
const SPEC_BAR_H: i32 = SPEC_BASE_Y - (SPEC_LABEL_TOP + SPEC_LABEL_H);
/// Raw RSSI (dBm + 170) at the bottom of the bars, and the dB range shown:
/// below -120 dBm shows as -120, above -60 as -60.
const SPEC_FLOOR_RAW: i32 = 50; // -120 dBm
const SPEC_RANGE_DB: i32 = 60; // up to -60 dBm
const YELLOW: Rgb565 = Rgb565::new(31, 63, 0);
const SPEC_HOT: u8 = 0x80;
const SPEC_BAR_DIM: Rgb565 = Rgb565::new(0, 30, 4);

pub(super) struct SpectrumCache {
    /// Drawn height of each bar, `SPEC_HOT` set when drawn at or above the
    /// opening level.
    bars: [u8; app::spectrum::BARS],
    /// Opening level the dotted line was drawn at.
    level: Option<u8>,
    /// (listening, opening level) the label line shows.
    label: Option<(u8, u8)>,
}

impl SpectrumCache {
    const fn new() -> Self {
        SpectrumCache {
            bars: [0; app::spectrum::BARS],
            level: None,
            label: None,
        }
    }
}

fn spec_height(raw: u8) -> i32 {
    (raw as i32 - SPEC_FLOOR_RAW).clamp(0, SPEC_RANGE_DB) * SPEC_BAR_H
        / SPEC_RANGE_DB
}

fn push_mhz(t: &mut TextBuf<16>, hz: u32) {
    t.u(hz / 1_000_000).s(".").u0(hz / 100 % 10_000, 4);
}

fn draw_spectrum<D>(
    lcd: &mut D,
    app: &app::App,
    cache: &mut SpectrumCache,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    use app::spectrum::{BARS, LISTEN_MAIN, LISTEN_NONE};
    let sp = app.spectrum();
    if force {
        *cache = SpectrumCache::new();
    }

    // Label line: band edges, and the opening level or what is heard.
    // Redrawn only when it changes: every screen update is a click in the
    // audio.
    let label = (sp.listening, sp.open_level);
    if cache.label != Some(label) {
        cache.label = Some(label);
        fill(lcd, 0, SPEC_LABEL_TOP, SCREEN_W, SPEC_LABEL_H, BG);
        let baseline = SPEC_LABEL_TOP + FONT_6X10.baseline as i32 + 1;
        let mut t: TextBuf<16> = TextBuf::new();
        push_mhz(&mut t, sp.start_hz);
        text(lcd, t.as_str(), &FONT_5X8, 0, baseline, DIM);
        let mut t: TextBuf<16> = TextBuf::new();
        push_mhz(&mut t, sp.freq_of(BARS as u8 - 1));
        text_right(lcd, t.as_str(), &FONT_5X8, baseline, DIM);
        // In the middle: the opening level, or in yellow the frequency
        // being heard.
        let mut t: TextBuf<16> = TextBuf::new();
        let (font, color) = if sp.listening == LISTEN_NONE {
            t.s("SQ").i(sp.open_level as i32 - 170);
            (&FONT_5X8, AMBER)
        } else {
            let hz = if sp.listening == LISTEN_MAIN {
                app.side_freq_hz(app.master_index())
            } else {
                sp.freq_of(sp.listening)
            };
            push_mhz(&mut t, hz);
            (&FONT_6X10, YELLOW)
        };
        let w = t.as_str().len() as i32 * font.character_size.width as i32;
        text(lcd, t.as_str(), font, (SCREEN_W - w) / 2, baseline, color);
    }

    // The bars stay frozen while audio is open.
    if sp.listening != LISTEN_NONE {
        return;
    }

    let level_y = SPEC_BASE_Y - spec_height(sp.open_level);
    if cache.level != Some(sp.open_level) {
        // Dotted opening level in the gaps between bars.
        let old_y = cache
            .level
            .map(|l| SPEC_BASE_Y - spec_height(l));
        for i in 0..BARS as i32 {
            let x = 2 * i + 1;
            if let Some(y) = old_y {
                fill(lcd, x, y, 1, 1, BG);
            }
            fill(lcd, x, level_y, 1, 1, ALERT);
        }
        cache.level = Some(sp.open_level);
        cache.bars = [SPEC_HOT | 0x7F; BARS]; // recolour every bar
    }

    let master_freq = app.side_freq_hz(app.master_index());
    for i in 0..BARS {
        let raw = sp.bars[i];
        let h = spec_height(raw);
        let hot = raw >= sp.open_level;
        let code = h as u8 | if hot { SPEC_HOT } else { 0 };
        if cache.bars[i] == code {
            continue;
        }
        cache.bars[i] = code;
        let x = 2 * i as i32;
        let color = if sp.freq_of(i as u8) == master_freq {
            AMBER
        } else if hot {
            GREEN
        } else {
            SPEC_BAR_DIM
        };
        fill(lcd, x, SPEC_BASE_Y - SPEC_BAR_H + 1, 1, SPEC_BAR_H - h, BG);
        fill(lcd, x, SPEC_BASE_Y - h + 1, 1, h, color);
    }
}
