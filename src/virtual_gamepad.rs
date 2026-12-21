use std::collections::HashMap;
use std::io::{Error, ErrorKind};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode,
    UinputAbsSetup, uinput::VirtualDevice,
};
use evdev::{EventSummary, FFEffectCode, FFEffectKind, UInputCode};
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};

use crate::common::{DS_PID, DS_VID};
use crate::dualsense::{
    DS_FEATURE_REPORT_FIRMWARE_INFO, DS_INPUT_REPORT_USB, DS_INPUT_REPORT_USB_SIZE,
    DS_OUTPUT_REPORT_USB, DualSense,
};
use crate::inputs::{
    BTN_CIRCLE, BTN_CREATE, BTN_CROSS, BTN_FN_L, BTN_FN_R, BTN_L1, BTN_L2, BTN_L3, BTN_LPADDLE,
    BTN_MUTE, BTN_OPTIONS, BTN_PS, BTN_R1, BTN_R2, BTN_R3, BTN_RPADDLE, BTN_SQUARE, BTN_TOUCHPAD,
    BTN_TRIANGLE, ControllerState, DPAD_E, DPAD_N, DPAD_NE, DPAD_NEUTRAL, DPAD_NW, DPAD_S, DPAD_SE,
    DPAD_SW, DPAD_W,
};
use crate::uhid::{BUS_USB, EIO, UhidConfig, UhidDevice, UhidEvent};

const TAG: &str = "[ds4u daemon]";

const DS_EVDEV_VERSION: u16 = 0x8111;
const FF_MAX_EFFECTS: u32 = 16;
const FF_GAIN_FULL: u32 = 0xffff;

const DESCRIPTOR_HEX: &str = "05010905A1018501093009310932093509330934150026FF007508950681020600FF09209501810205010939150025073500463B016514750495018142650005091901290F150025017501950F81020600FF0921950D81020600FF0922150026FF0075089534810285020923952F9102850509339528B10285080934952FB102850909249513B102850A0925951AB102850B09419529B102850C09429529B10285200926953FB102852109279504B10285220940953FB10285800928953FB10285810929953FB1028582092A9509B1028583092B953FB1028584092C953FB1028585092D9502B10285A0092E9501B10285E0092F953FB10285F00930953FB10285F10931953FB10285F20932950FB10285F40935953FB10285F509369503B102C0";

// fallback
const FIRMWARE_HEX: &str = "204A756C202034203230323531303A31303A333203000400130300002A001001410A00000000000000000000300600002A0001000A0002000600000000000000";

const FEATURE_CALIBRATION: u8 = 0x05;
const FEATURE_PAIRING: u8 = 0x09;
const CALIBRATION_LEN: usize = 41;
const PAIRING_LEN: usize = 20;
const FIRMWARE_LEN: usize = 64;

const UHID_OUTPUT_REPORT: u8 = 1;
const UHID_FEATURE_REPORT: u8 = 0;

const OUTPUT_QUIET_PERIOD: Duration = Duration::from_millis(1500);
const PROBE_WARNING_AFTER: Duration = Duration::from_secs(3);
const MAX_LOGGED_EVENTS: u32 = 40;

const KEYS: [KeyCode; 17] = [
    KeyCode::BTN_SOUTH,
    KeyCode::BTN_EAST,
    KeyCode::BTN_NORTH,
    KeyCode::BTN_WEST,
    KeyCode::BTN_TL,
    KeyCode::BTN_TR,
    KeyCode::BTN_TL2,
    KeyCode::BTN_TR2,
    KeyCode::BTN_SELECT,
    KeyCode::BTN_START,
    KeyCode::BTN_MODE,
    KeyCode::BTN_THUMBL,
    KeyCode::BTN_THUMBR,
    // Dualsense Edge btns
    KeyCode::BTN_TRIGGER_HAPPY1,
    KeyCode::BTN_TRIGGER_HAPPY2,
    KeyCode::BTN_TRIGGER_HAPPY3,
    KeyCode::BTN_TRIGGER_HAPPY4,
];

// (axis, min, max, flat)
const AXES: [(AbsoluteAxisCode, i32, i32, i32); 8] = [
    (AbsoluteAxisCode::ABS_X, -32768, 32767, 1000),
    (AbsoluteAxisCode::ABS_Y, -32768, 32767, 1000),
    (AbsoluteAxisCode::ABS_RX, -32768, 32767, 1000),
    (AbsoluteAxisCode::ABS_RY, -32768, 32767, 1000),
    (AbsoluteAxisCode::ABS_Z, 0, 255, 0),
    (AbsoluteAxisCode::ABS_RZ, 0, 255, 0),
    (AbsoluteAxisCode::ABS_HAT0X, -1, 1, 0),
    (AbsoluteAxisCode::ABS_HAT0Y, -1, 1, 0),
];

fn decode_hex(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks(2)
        .map(|c| {
            std::str::from_utf8(c)
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .unwrap_or(0)
        })
        .collect()
}

#[derive(Default)]
pub struct RealFeatures {
    pub calibration: Option<Vec<u8>>,
    pub firmware: Option<Vec<u8>>,
    pub pairing: Option<Vec<u8>>,
}

impl RealFeatures {
    pub fn read(ds: &DualSense) -> Self {
        let get = |id: u8, len: usize| ds.get_feature(id, len).ok();
        Self {
            calibration: get(FEATURE_CALIBRATION, CALIBRATION_LEN),
            firmware: get(DS_FEATURE_REPORT_FIRMWARE_INFO, FIRMWARE_LEN),
            pairing: get(FEATURE_PAIRING, PAIRING_LEN),
        }
    }
}

fn neutral_calibration() -> Vec<u8> {
    const NEUTRAL: [i16; 17] = [
        0, 0, 0, 8850, -8850, 8850, -8850, 8850, -8850, 540, 540, 8192, -8192, 8192, -8192, 8192,
        -8192,
    ];
    let mut r = vec![0u8; CALIBRATION_LEN];
    r[0] = FEATURE_CALIBRATION;
    for (i, v) in NEUTRAL.iter().enumerate() {
        r[1 + 2 * i..3 + 2 * i].copy_from_slice(&v.to_le_bytes());
    }
    r
}

pub fn calibration_report(real: Option<&[u8]>) -> Vec<u8> {
    match real {
        Some(r) if r.len() >= 37 && r[0] == FEATURE_CALIBRATION => {
            let mut v = vec![0u8; CALIBRATION_LEN];
            v[..37].copy_from_slice(&r[..37]);
            v
        }
        _ => neutral_calibration(),
    }
}

pub fn firmware_report(real: Option<&[u8]>) -> Vec<u8> {
    match real {
        Some(r) if r.len() >= FIRMWARE_LEN && r[0] == DS_FEATURE_REPORT_FIRMWARE_INFO => {
            r[..FIRMWARE_LEN].to_vec()
        }
        _ => decode_hex(FIRMWARE_HEX),
    }
}

pub fn pairing_report(real: Option<&[u8]>, slot: usize) -> (Vec<u8>, String) {
    let mut r = vec![0u8; PAIRING_LEN];
    r[0] = FEATURE_PAIRING;
    match real.filter(|s| s.len() >= 7 && s[0] == FEATURE_PAIRING) {
        Some(src) => {
            let n = src.len().min(PAIRING_LEN);
            r[..n].copy_from_slice(&src[..n]);
            r[6] ^= 0x02;
        }
        None => {
            let mac = [
                0x02,
                0x4b,
                0x50,
                0x52,
                0x55,
                0x01u8.wrapping_add(slot as u8),
            ];
            for i in 0..6 {
                r[1 + i] = mac[5 - i];
            }
        }
    }
    let text = (0..6)
        .map(|i| format!("{:02x}", r[6 - i]))
        .collect::<Vec<_>>()
        .join(":");
    (r, text)
}

pub fn encode_input_report(
    st: &ControllerState,
    seq: u8,
    status: u8,
    touchpad: bool,
) -> [u8; DS_INPUT_REPORT_USB_SIZE] {
    let mut r = [0u8; DS_INPUT_REPORT_USB_SIZE];
    r[0] = DS_INPUT_REPORT_USB;
    let d = &mut r[1..];

    d[0] = st.left_x;
    d[1] = st.left_y;
    d[2] = st.right_x;
    d[3] = st.right_y;
    d[4] = st.l2;
    d[5] = st.r2;
    d[6] = seq;

    let pressed = |mask: u32| st.buttons & mask != 0;
    let mut b0 = (if st.dpad > 8 { DPAD_NEUTRAL } else { st.dpad }) & 0x0f;
    for (mask, bit) in [
        (BTN_SQUARE, 0x10u8),
        (BTN_CROSS, 0x20),
        (BTN_CIRCLE, 0x40),
        (BTN_TRIANGLE, 0x80),
    ] {
        if pressed(mask) {
            b0 |= bit;
        }
    }
    let mut b1 = 0u8;
    for (mask, bit) in [
        (BTN_L1, 0x01u8),
        (BTN_R1, 0x02),
        (BTN_L2, 0x04),
        (BTN_R2, 0x08),
        (BTN_CREATE, 0x10),
        (BTN_OPTIONS, 0x20),
        (BTN_L3, 0x40),
        (BTN_R3, 0x80),
    ] {
        if pressed(mask) {
            b1 |= bit;
        }
    }
    let mut b2 = 0u8;
    if pressed(BTN_PS) {
        b2 |= 0x01;
    }
    if touchpad && pressed(BTN_TOUCHPAD) {
        b2 |= 0x02;
    }
    if pressed(BTN_MUTE) {
        b2 |= 0x04;
    }
    d[7] = b0;
    d[8] = b1;
    d[9] = b2;

    for (i, g) in st.gyro.iter().enumerate() {
        d[15 + 2 * i..17 + 2 * i].copy_from_slice(&g.to_le_bytes());
    }
    for (i, a) in st.accel.iter().enumerate() {
        d[21 + 2 * i..23 + 2 * i].copy_from_slice(&a.to_le_bytes());
    }
    d[27..31].copy_from_slice(&st.sensor_timestamp.to_le_bytes());

    for (i, tp) in st.touch_points.iter().enumerate() {
        let base = 32 + i * 4;
        if touchpad && tp.active {
            d[base] = tp.id & 0x7f;
            d[base + 1] = (tp.x & 0xff) as u8;
            d[base + 2] = (((tp.x >> 8) & 0x0f) as u8) | (((tp.y & 0x0f) as u8) << 4);
            d[base + 3] = ((tp.y >> 4) & 0xff) as u8;
        } else {
            d[base] = 0x80; // no contact
        }
    }

    d[52] = status;
    r
}

pub struct VirtualDualSense {
    dev: UhidDevice,
    features: HashMap<u8, Vec<u8>>,
    seq: u8,
    created: Instant,
    saw_get_report: bool,
    warned: bool,
    logged: u32,
}

impl VirtualDualSense {
    pub fn new(slot: usize, real: &RealFeatures) -> Result<Self> {
        let (pairing, uniq) = pairing_report(real.pairing.as_deref(), slot);
        let mut features = HashMap::new();
        features.insert(
            FEATURE_CALIBRATION,
            calibration_report(real.calibration.as_deref()),
        );
        features.insert(FEATURE_PAIRING, pairing);
        features.insert(
            DS_FEATURE_REPORT_FIRMWARE_INFO,
            firmware_report(real.firmware.as_deref()),
        );

        let descriptor = decode_hex(DESCRIPTOR_HEX);
        let phys = format!("ds4u/{slot}");
        let dev = UhidDevice::create(&UhidConfig {
            name: "DualSense Wireless Controller",
            phys: &phys,
            uniq: &uniq,
            bus: BUS_USB,
            vendor: DS_VID as u32,
            product: DS_PID as u32,
            version: 0x0100,
            country: 0,
            descriptor: &descriptor,
        })
        .context("creating the UHID device (is /dev/uhid accessible?)")?;

        println!("{TAG} uhid: virtual DualSense {uniq} created, waiting for the kernel driver");
        Ok(Self {
            dev,
            features,
            seq: 0,
            created: Instant::now(),
            saw_get_report: false,
            warned: false,
            logged: 0,
        })
    }

    pub fn update(&mut self, st: &ControllerState, status: u8, touchpad: bool) -> Result<()> {
        self.seq = self.seq.wrapping_add(1);
        let report = encode_input_report(st, self.seq, status, touchpad);
        self.dev
            .input(&report)
            .context("writing the UHID input report")
    }

    fn log(&mut self, msg: String) {
        if self.logged < MAX_LOGGED_EVENTS {
            self.logged += 1;
            println!("{TAG} uhid: {msg}");
        }
    }

    pub fn service(&mut self) -> Vec<Vec<u8>> {
        let events = match self.dev.poll() {
            Ok(e) => e,
            Err(e) => {
                self.log(format!("reading events failed: {e}"));
                Vec::new()
            }
        };

        let mut forward = Vec::new();
        for ev in events {
            match ev {
                UhidEvent::GetReport { id, rnum, rtype } => {
                    self.saw_get_report = true;
                    let reply = if rtype == UHID_FEATURE_REPORT {
                        self.features.get(&rnum).cloned()
                    } else {
                        None
                    };
                    let result = match &reply {
                        Some(data) => self.dev.reply_get_report(id, 0, data),
                        None => self.dev.reply_get_report(id, EIO, &[]),
                    };
                    self.log(format!(
                        "feature 0x{rnum:02x} {}",
                        if reply.is_some() {
                            "answered"
                        } else {
                            "refused"
                        }
                    ));
                    if let Err(e) = result {
                        self.log(format!("reply failed: {e}"));
                    }
                }
                UhidEvent::SetReport { id, rnum, .. } => {
                    self.log(format!("set feature 0x{rnum:02x} ignored"));
                    let _ = self.dev.reply_set_report(id, 0);
                }
                UhidEvent::Output { rtype, data } => {
                    if rtype == UHID_OUTPUT_REPORT
                        && data.first() == Some(&DS_INPUT_REPORT_USB)
                        && self.created.elapsed() >= OUTPUT_QUIET_PERIOD
                    {
                        let end = data.len().min(1 + DS_OUTPUT_REPORT_USB as usize);
                        forward.push(data[1..end].to_vec());
                    }
                }
                UhidEvent::Start => self.log("kernel driver bound".into()),
                UhidEvent::Stop => self.log("kernel driver unbound".into()),
                UhidEvent::Open => self.log("opened".into()),
                UhidEvent::Close => self.log("closed".into()),
                UhidEvent::Other(kind) => self.log(format!("unhandled event {kind}")),
            }
        }

        if !self.saw_get_report && !self.warned && self.created.elapsed() >= PROBE_WARNING_AFTER {
            self.warned = true;
            eprintln!(
                "{TAG} uhid: the kernel never asked for a feature report; is hid-playstation \
                 (hid_playstation) loaded?"
            );
        }
        forward
    }
}

pub enum PadOutput {
    Rumble(u8, u8),
    Common(Vec<u8>),
}

pub enum VirtualPad {
    Uinput(VirtualGamepad),
    Uhid(Box<VirtualDualSense>),
}

impl VirtualPad {
    pub fn is_uhid(&self) -> bool {
        matches!(self, VirtualPad::Uhid(_))
    }

    pub fn update(&mut self, st: &ControllerState, status: u8, touchpad: bool) -> Result<()> {
        match self {
            VirtualPad::Uinput(p) => p.update(st),
            VirtualPad::Uhid(p) => p.update(st, status, touchpad),
        }
    }

    pub fn service(&mut self) -> Vec<PadOutput> {
        match self {
            VirtualPad::Uinput(p) => p
                .poll_ff()
                .map(|(strong, weak)| vec![PadOutput::Rumble(strong, weak)])
                .unwrap_or_default(),
            VirtualPad::Uhid(p) => p.service().into_iter().map(PadOutput::Common).collect(),
        }
    }
}

struct RumbleEffect {
    strong: u16,
    weak: u16,
    delay: Duration,
    length: Duration,
    play: Option<(Instant, u32)>,
}

impl RumbleEffect {
    fn is_active(&self, now: Instant) -> bool {
        let Some((start, repeat)) = self.play else {
            return false;
        };

        let Some(since) = now.checked_duration_since(start + self.delay) else {
            return false;
        };

        self.length.is_zero() || since < self.length * repeat.max(1)
    }
}

pub struct VirtualGamepad {
    dev: VirtualDevice,
    last: HashMap<(u16, u16), i32>,
    out: Vec<InputEvent>,
    effects: HashMap<i16, RumbleEffect>,
    ff_gain: u32,
    last_rumble: (u8, u8),
}

impl VirtualGamepad {
    pub fn new(vendor: u16, product: u16, name: &str) -> Result<Self> {
        let mut keys = AttributeSet::<KeyCode>::new();
        for k in KEYS {
            keys.insert(k);
        }

        let mut builder = VirtualDevice::builder()
            .context(
                "opening /dev/uinput (is the uinput kernel module loaded, \
                 and do you have write permission on it?)",
            )?
            .name(name)
            .input_id(InputId::new(
                BusType::BUS_USB,
                vendor,
                product,
                DS_EVDEV_VERSION,
            ))
            .with_keys(&keys)
            .context("registering buttons")?;

        let mut ff = AttributeSet::<FFEffectCode>::new();
        ff.insert(FFEffectCode::FF_RUMBLE);
        ff.insert(FFEffectCode::FF_GAIN);

        builder = builder
            .with_ff(&ff)
            .context("registering force feedback")?
            .with_ff_effects_max(FF_MAX_EFFECTS);

        for (axis, min, max, flat) in AXES {
            let setup = UinputAbsSetup::new(axis, AbsInfo::new(0, min, max, 0, flat, 0));
            builder = builder
                .with_absolute_axis(&setup)
                .context("registering axes")?;
        }

        let dev = builder.build().context("creating uinput device")?;

        let flags = fcntl_getfl(&dev).map_err(Error::from)?;
        fcntl_setfl(&dev, flags | OFlags::NONBLOCK).map_err(Error::from)?;

        Ok(Self {
            dev,
            last: HashMap::new(),
            out: Vec::with_capacity(24),
            effects: HashMap::new(),
            ff_gain: FF_GAIN_FULL,
            last_rumble: (0, 0),
        })
    }

    fn emit_abs(&mut self, axis: AbsoluteAxisCode, value: i32) {
        self.emit(EventType::ABSOLUTE, axis.0, value);
    }

    fn emit_key(&mut self, key: KeyCode, pressed: bool) {
        self.emit(EventType::KEY, key.0, pressed as i32);
    }

    fn emit(&mut self, kind: EventType, code: u16, value: i32) {
        if self.last.insert((kind.0, code), value) != Some(value) {
            self.out.push(InputEvent::new(kind.0, code, value));
        }
    }

    fn axis(raw: u8) -> i32 {
        (((raw as i32) - 128) * 256).clamp(-32768, 32767)
    }

    pub fn update(&mut self, s: &ControllerState) -> Result<()> {
        self.out.clear();

        self.emit_abs(AbsoluteAxisCode::ABS_X, Self::axis(s.left_x));
        self.emit_abs(AbsoluteAxisCode::ABS_Y, Self::axis(s.left_y));
        self.emit_abs(AbsoluteAxisCode::ABS_RX, Self::axis(s.right_x));
        self.emit_abs(AbsoluteAxisCode::ABS_RY, Self::axis(s.right_y));
        self.emit_abs(AbsoluteAxisCode::ABS_Z, s.l2 as i32);
        self.emit_abs(AbsoluteAxisCode::ABS_RZ, s.r2 as i32);

        let (hx, hy) = match s.dpad {
            DPAD_N => (0, -1),
            DPAD_NE => (1, -1),
            DPAD_E => (1, 0),
            DPAD_SE => (1, 1),
            DPAD_S => (0, 1),
            DPAD_SW => (-1, 1),
            DPAD_W => (-1, 0),
            DPAD_NW => (-1, -1),
            _ => (0, 0),
        };
        self.emit_abs(AbsoluteAxisCode::ABS_HAT0X, hx);
        self.emit_abs(AbsoluteAxisCode::ABS_HAT0Y, hy);

        let b = s.buttons;
        self.emit_key(KeyCode::BTN_SOUTH, b & BTN_CROSS != 0);
        self.emit_key(KeyCode::BTN_EAST, b & BTN_CIRCLE != 0);
        self.emit_key(KeyCode::BTN_WEST, b & BTN_SQUARE != 0);
        self.emit_key(KeyCode::BTN_NORTH, b & BTN_TRIANGLE != 0);
        self.emit_key(KeyCode::BTN_TL, b & BTN_L1 != 0);
        self.emit_key(KeyCode::BTN_TR, b & BTN_R1 != 0);
        self.emit_key(KeyCode::BTN_TL2, b & BTN_L2 != 0);
        self.emit_key(KeyCode::BTN_TR2, b & BTN_R2 != 0);
        self.emit_key(KeyCode::BTN_SELECT, b & BTN_CREATE != 0);
        self.emit_key(KeyCode::BTN_START, b & BTN_OPTIONS != 0);
        self.emit_key(KeyCode::BTN_MODE, b & BTN_PS != 0);
        self.emit_key(KeyCode::BTN_THUMBL, b & BTN_L3 != 0);
        self.emit_key(KeyCode::BTN_THUMBR, b & BTN_R3 != 0);
        self.emit_key(KeyCode::BTN_TRIGGER_HAPPY1, b & BTN_LPADDLE != 0);
        self.emit_key(KeyCode::BTN_TRIGGER_HAPPY2, b & BTN_RPADDLE != 0);
        self.emit_key(KeyCode::BTN_TRIGGER_HAPPY3, b & BTN_FN_L != 0);
        self.emit_key(KeyCode::BTN_TRIGGER_HAPPY4, b & BTN_FN_R != 0);

        if self.out.is_empty() {
            return Ok(());
        }
        self.dev.emit(&self.out)?;
        Ok(())
    }

    pub fn poll_ff(&mut self) -> Option<(u8, u8)> {
        let events: Vec<InputEvent> = match self.dev.fetch_events() {
            Ok(it) => it.collect(),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Vec::new(),
            Err(e) => {
                eprintln!("[ds4u daemon] virtual gamepad: reading FF events failed: {e}");
                Vec::new()
            }
        };

        for ev in events {
            match ev.destructure() {
                EventSummary::UInput(ev, UInputCode::UI_FF_UPLOAD, ..) => {
                    let Ok(mut up) = self.dev.process_ff_upload(ev) else {
                        continue;
                    };
                    let data = up.effect();
                    match data.kind {
                        FFEffectKind::Rumble {
                            strong_magnitude,
                            weak_magnitude,
                        } => {
                            let play = self.effects.get(&up.effect_id()).and_then(|e| e.play);
                            self.effects.insert(
                                up.effect_id(),
                                RumbleEffect {
                                    strong: strong_magnitude,
                                    weak: weak_magnitude,
                                    delay: Duration::from_millis(data.replay.delay as u64),
                                    length: Duration::from_millis(data.replay.length as u64),
                                    play,
                                },
                            );
                            up.set_retval(0);
                        }
                        _ => up.set_retval(-1), // only FF_RUMBLE is advertised
                    }
                }
                EventSummary::UInput(ev, UInputCode::UI_FF_ERASE, ..) => {
                    if let Ok(er) = self.dev.process_ff_erase(ev) {
                        self.effects.remove(&(er.effect_id() as i16));
                    }
                }
                EventSummary::ForceFeedback(_, FFEffectCode(code), value) => {
                    if code == FFEffectCode::FF_GAIN.0 {
                        self.ff_gain = value.clamp(0, FF_GAIN_FULL as i32) as u32;
                    } else if let Some(e) = self.effects.get_mut(&(code as i16)) {
                        e.play = (value > 0).then(|| (Instant::now(), value as u32));
                    }
                }
                _ => {}
            }
        }

        let now = Instant::now();
        let (mut strong, mut weak) = (0u32, 0u32);
        for e in self.effects.values().filter(|e| e.is_active(now)) {
            strong = strong.max(e.strong as u32);
            weak = weak.max(e.weak as u32);
        }
        let gain = self.ff_gain;
        let scale = |m: u32| ((m * gain / FF_GAIN_FULL) >> 8).min(255) as u8;
        let out = (scale(strong), scale(weak));

        (out != self.last_rumble).then(|| {
            self.last_rumble = out;
            out
        })
    }
}
