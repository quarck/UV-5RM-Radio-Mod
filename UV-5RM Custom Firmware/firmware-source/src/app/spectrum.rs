//! Spectrum on the main screen (long A/B): 80 bars of one channel width
//! each, the master VFO at bar 39, or 145.000-145.9875 MHz in 12.5 kHz bars
//! when the VFO is in that part of 2 m. Audio opens on any probe at or
//! above the opening level (UP/DOWN), and the master VFO itself is probed
//! once every 10 bars.

use super::{App, Mode};
use crate::device::keypad::{KeyEvent, KeyEventKind, KeyId};
use crate::hal::uptime;
use cortex_m::peripheral::SYST;

pub const BARS: usize = 80;
const VFO_BAR: u32 = 39;
const BAND_2M_FM_LO_HZ: u32 = 145_000_000;
const BAND_2M_FM_HI_HZ: u32 = 146_000_000;
const NARROW_STEP_HZ: u32 = 12_500;
const WIDE_STEP_HZ: u32 = 25_000;
const BARS_PER_MAIN_PROBE: u8 = 10;

/// Settle time after each retune before the RSSI read (100 us units).
const DWELL_100US: u32 = 30;
/// Longest a single poll() may spend probing (100 us units), so keys and
/// the rest of the main loop stay responsive.
const POLL_BUDGET_100US: u32 = 150;
/// Audio stays open while the signal is within this many dB of the opening
/// level, and closes once it has been below that for `HANG_100US`.
const CLOSE_HYSTERESIS: u8 = 6;
const HANG_100US: u32 = 5_000;

/// Opening level in raw RSSI units (dBm + 170); used at squelch 0.
const OPEN_DEFAULT: u8 = 55; // -115 dBm
const OPEN_MIN: u8 = 30; // -140 dBm
const OPEN_MAX: u8 = 130; // -40 dBm
const OPEN_STEP: u8 = 5;

/// `listening` value when probing the master VFO rather than a bar.
pub const LISTEN_MAIN: u8 = 0xFE;
/// `listening` value when not listening.
pub const LISTEN_NONE: u8 = 0xFF;

pub struct SpectrumState {
    pub bars: [u8; BARS],
    pub start_hz: u32,
    pub step_hz: u32,
    pub open_level: u8,
    pub listening: u8,
    pos: u8,
    since_main: u8,
    below_since: u32,
}

impl SpectrumState {
    pub(super) const fn new() -> Self {
        SpectrumState {
            bars: [0; BARS],
            start_hz: 0,
            step_hz: NARROW_STEP_HZ,
            open_level: OPEN_DEFAULT,
            listening: LISTEN_NONE,
            pos: 0,
            since_main: 0,
            below_since: 0,
        }
    }

    pub fn freq_of(&self, bar: u8) -> u32 {
        self.start_hz + bar as u32 * self.step_hz
    }
}

pub(super) fn enter(app: &mut App, syst: &mut SYST) {
    let s = &app.sides[app.master];
    let freq = s.cfg.freq_hz;
    let sp = &mut app.spectrum;
    if (BAND_2M_FM_LO_HZ..BAND_2M_FM_HI_HZ).contains(&freq) {
        sp.step_hz = NARROW_STEP_HZ;
        sp.start_hz = BAND_2M_FM_LO_HZ;
    } else {
        sp.step_hz = if s.cfg.wide_band {
            WIDE_STEP_HZ
        } else {
            NARROW_STEP_HZ
        };
        sp.start_hz = freq.saturating_sub(VFO_BAR * sp.step_hz);
    }
    // Start at the level the squelch setting opens at on this frequency, as
    // the chip squelch would; squelch 0 (always open) gets a fixed level.
    sp.open_level = app
        .radio
        .squelch_open_rssi(freq)
        .map_or(OPEN_DEFAULT, |l| l.clamp(OPEN_MIN, OPEN_MAX));
    sp.bars = [0; BARS];
    sp.listening = LISTEN_NONE;
    sp.pos = 0;
    sp.since_main = 0;
    app.mode = Mode::Spectrum;
    app.input.clear();
    app.sync_watching_to_master(syst);
}

pub(super) fn exit(app: &mut App, syst: &mut SYST) {
    app.mode = Mode::Standby;
    app.reset_key_idle();
    // Back to the master VFO's own frequency, squelch and tones.
    app.sync_watching_to_master(syst);
}

fn stop_listening(app: &mut App, syst: &mut SYST) {
    app.spectrum.listening = LISTEN_NONE;
    app.radio.app_af_out(syst, false);
}

pub(super) fn poll(app: &mut App, syst: &mut SYST) {
    if app.mode != Mode::Spectrum || app.transmitting {
        return;
    }
    let now = uptime::now32();

    if app.spectrum.listening != LISTEN_NONE {
        let rssi = app.radio.rssi(syst) as u8;
        let sp = &mut app.spectrum;
        if rssi.saturating_add(CLOSE_HYSTERESIS) >= sp.open_level {
            sp.below_since = now;
        } else if now.wrapping_sub(sp.below_since) >= HANG_100US {
            stop_listening(app, syst);
        }
        return;
    }

    let master_freq = app.sides[app.master].cfg.freq_hz;
    let master_wide = app.sides[app.master].cfg.wide_band;
    loop {
        let sp = &mut app.spectrum;
        let (target, freq, wide) = if sp.since_main >= BARS_PER_MAIN_PROBE {
            sp.since_main = 0;
            (LISTEN_MAIN, master_freq, master_wide)
        } else {
            let bar = sp.pos;
            sp.pos = if bar as usize + 1 >= BARS { 0 } else { bar + 1 };
            sp.since_main += 1;
            (bar, sp.freq_of(bar), sp.step_hz == WIDE_STEP_HZ)
        };

        app.radio.retune_rx(syst, freq, wide);
        let t0 = uptime::now32();
        while uptime::now32().wrapping_sub(t0) < DWELL_100US {}
        let rssi = app.radio.rssi(syst).min(255) as u8;

        let sp = &mut app.spectrum;
        if target != LISTEN_MAIN {
            sp.bars[target as usize] = rssi;
        }
        if rssi >= sp.open_level {
            sp.listening = target;
            sp.below_since = uptime::now32();
            app.radio.app_af_out(syst, true);
            return;
        }
        if uptime::now32().wrapping_sub(now) >= POLL_BUDGET_100US {
            return;
        }
    }
}

pub(super) fn dispatch(app: &mut App, syst: &mut SYST, ev: KeyEvent) {
    let single_or_repeat =
        matches!(ev.kind, KeyEventKind::Single | KeyEventKind::Repeat);
    let sp = &mut app.spectrum;
    match ev.key {
        KeyId::Up if single_or_repeat => {
            sp.open_level = (sp.open_level + OPEN_STEP).min(OPEN_MAX);
        }
        KeyId::Down if single_or_repeat => {
            sp.open_level = (sp.open_level - OPEN_STEP).max(OPEN_MIN);
        }
        KeyId::Exit if ev.kind == KeyEventKind::Single => {
            stop_listening(app, syst);
            exit(app, syst);
        }
        KeyId::Ab if ev.kind == KeyEventKind::Long => {
            stop_listening(app, syst);
            exit(app, syst);
        }
        _ => {}
    }
}
