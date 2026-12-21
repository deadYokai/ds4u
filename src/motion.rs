use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use evdev::{
    AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, uinput::VirtualDevice,
};
use serde::{Deserialize, Serialize};

use crate::{
    common::TouchpadMode,
    inputs::{BTN_L1, BTN_L2, BTN_R1, BTN_R2, BTN_TOUCHPAD, ControllerState},
    transform::InputTransform,
};

const TAG: &str = "[ds4u daemon]";

const GYRO_LSB_PER_DPS: f32 = 16.4;
const MOUSE_PX_PER_DEG: f32 = 8.0;
const STICK_FULL_DPS: f32 = 120.0;
const REST_THRESHOLD: f32 = 120.0;
const REST_FRAMES: u32 = 120;
const BIAS_RATE: f32 = 0.01;

const POINTER_GAIN: f32 = 1.5;
const SCROLL_STEP: f32 = 60.0;
const TAP_MAX: Duration = Duration::from_millis(220);
const TAP_SLOP: f32 = 90.0;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum GyroAimTarget {
    #[default]
    Off,
    RightStick,
    Mouse,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum GyroActivation {
    #[default]
    Always,
    HoldL1,
    HoldR1,
    HoldL2,
    HoldR2,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct GyroAim {
    pub target: GyroAimTarget,
    pub activation: GyroActivation,
    pub sensitivity_x: f32,
    pub sensitivity_y: f32,
    pub invert_x: bool,
    pub invert_y: bool,
    pub deadzone: f32,
}

impl Default for GyroAim {
    fn default() -> Self {
        Self {
            target: GyroAimTarget::Off,
            activation: GyroActivation::Always,
            sensitivity_x: 1.0,
            sensitivity_y: 1.0,
            invert_x: false,
            invert_y: false,
            deadzone: 0.5,
        }
    }
}

#[derive(Default)]
struct MouseOut {
    dx: i32,
    dy: i32,
    wheel: i32,
    hwheel: i32,
    buttons: Vec<(KeyCode, bool)>,
}

struct VirtualMouse {
    dev: VirtualDevice,
    out: Vec<InputEvent>,
}

impl VirtualMouse {
    fn new() -> Result<Self> {
        let mut keys = AttributeSet::<KeyCode>::new();
        for k in [KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT, KeyCode::BTN_MIDDLE] {
            keys.insert(k);
        }
        let mut rel = AttributeSet::<RelativeAxisCode>::new();
        for a in [
            RelativeAxisCode::REL_X,
            RelativeAxisCode::REL_Y,
            RelativeAxisCode::REL_WHEEL,
            RelativeAxisCode::REL_HWHEEL,
        ] {
            rel.insert(a);
        }

        let dev = VirtualDevice::builder()
            .context("opening /dev/uinput")?
            .name("DS4U Virtual Mouse")
            .with_keys(&keys)
            .context("registering mouse buttons")?
            .with_relative_axes(&rel)
            .context("registering mouse axes")?
            .build()
            .context("creating uinput mouse")?;

        Ok(Self {
            dev,
            out: Vec::with_capacity(4),
        })
    }

    fn send(&mut self, o: &MouseOut) {
        self.out.clear();
        for (axis, v) in [
            (RelativeAxisCode::REL_X, o.dx),
            (RelativeAxisCode::REL_Y, o.dy),
            (RelativeAxisCode::REL_WHEEL, o.wheel),
            (RelativeAxisCode::REL_HWHEEL, o.hwheel),
        ] {
            if v != 0 {
                self.out
                    .push(InputEvent::new(EventType::RELATIVE.0, axis.0, v));
            }
        }
        if !self.out.is_empty() {
            let _ = self.dev.emit(&self.out);
        }
        for &(key, pressed) in &o.buttons {
            let ev = InputEvent::new(EventType::KEY.0, key.0, pressed as i32);
            let _ = self.dev.emit(&[ev]);
        }
    }
}

#[derive(Default)]
struct AimState {
    bias: [f32; 3],
    rest_frames: u32,
    last: Option<Instant>,
    acc: [f32; 2],
}

impl AimState {
    fn step(
        &mut self,
        raw: &ControllerState,
        out: &mut ControllerState,
        cfg: &GyroAim,
        now: Instant,
    ) -> (i32, i32) {
        let dt = self
            .last
            .map_or(0.0, |t| now.duration_since(t).as_secs_f32())
            .min(0.05);
        self.last = Some(now);

        let g = [raw.gyro[0] as f32, raw.gyro[1] as f32, raw.gyro[2] as f32];

        if (0..3).all(|i| (g[i] - self.bias[i]).abs() < REST_THRESHOLD) {
            self.rest_frames = self.rest_frames.saturating_add(1);
            if self.rest_frames > REST_FRAMES {
                for i in 0..3 {
                    self.bias[i] += (g[i] - self.bias[i]) * BIAS_RATE;
                }
            }
        } else {
            self.rest_frames = 0;
        }

        let active = match cfg.activation {
            GyroActivation::Always => true,
            GyroActivation::HoldL1 => raw.buttons & BTN_L1 != 0,
            GyroActivation::HoldR1 => raw.buttons & BTN_R1 != 0,
            GyroActivation::HoldL2 => raw.buttons & BTN_L2 != 0,
            GyroActivation::HoldR2 => raw.buttons & BTN_R2 != 0,
        };
        if cfg.target == GyroAimTarget::Off || !active {
            self.acc = [0.0; 2];
            return (0, 0);
        }

        let yaw = (g[1] - self.bias[1]) / GYRO_LSB_PER_DPS;
        let pitch = (g[0] - self.bias[0]) / GYRO_LSB_PER_DPS;
        let mut h = -yaw;
        let mut v = pitch;
        if cfg.invert_x {
            h = -h;
        }
        if cfg.invert_y {
            v = -v;
        }
        let dz = cfg.deadzone.max(0.0);
        let dead = |x: f32| {
            if x.abs() < dz {
                0.0
            } else {
                x - x.signum() * dz
            }
        };
        let (h, v) = (dead(h), dead(v));

        match cfg.target {
            GyroAimTarget::Off => (0, 0),
            GyroAimTarget::RightStick => {
                let sx = (h * cfg.sensitivity_x / STICK_FULL_DPS).clamp(-1.0, 1.0);
                let sy = (v * cfg.sensitivity_y / STICK_FULL_DPS).clamp(-1.0, 1.0);
                out.right_x = (out.right_x as f32 + sx * 127.0).round().clamp(0.0, 255.0) as u8;
                out.right_y = (out.right_y as f32 + sy * 127.0).round().clamp(0.0, 255.0) as u8;
                (0, 0)
            }
            GyroAimTarget::Mouse => {
                self.acc[0] += h * cfg.sensitivity_x * MOUSE_PX_PER_DEG * dt;
                self.acc[1] += v * cfg.sensitivity_y * MOUSE_PX_PER_DEG * dt;
                let (ix, iy) = (self.acc[0].trunc(), self.acc[1].trunc());
                self.acc[0] -= ix;
                self.acc[1] -= iy;
                (ix as i32, iy as i32)
            }
        }
    }
}

#[derive(Default)]
struct TouchpadMouse {
    prev: [Option<(u8, u16, u16)>; 2],
    prev_count: u8,
    session_start: Option<Instant>,
    max_fingers: u8,
    travel: f32,
    clicked: bool,
    pointer: [f32; 2],
    scroll: [f32; 2],
    held: Option<KeyCode>,
}

impl TouchpadMouse {
    fn release(&mut self, o: &mut MouseOut) {
        if let Some(k) = self.held.take() {
            o.buttons.push((k, false));
        }
    }

    fn step(
        &mut self,
        raw: &ControllerState,
        mode: TouchpadMode,
        cfg: &InputTransform,
        now: Instant,
        o: &mut MouseOut,
    ) {
        let mouse_mode = mode == TouchpadMode::Mouse;
        if !matches!(mode, TouchpadMode::Mouse | TouchpadMode::GesturesOnly) {
            self.release(o);
            *self = Self::default();
            return;
        }

        let cur: [Option<(u8, u16, u16)>; 2] = std::array::from_fn(|i| {
            let t = raw.touch_points[i];
            t.active.then_some((t.id, t.x, t.y))
        });
        let count = cur.iter().flatten().count() as u8;

        if count != self.prev_count {
            self.pointer = [0.0; 2];
            self.scroll = [0.0; 2];
        }
        if count > 0 && self.prev_count == 0 {
            self.session_start = Some(now);
            self.max_fingers = 0;
            self.travel = 0.0;
            self.clicked = false;
        }
        self.max_fingers = self.max_fingers.max(count);

        let mut deltas: [Option<(f32, f32)>; 2] = [None; 2];
        for i in 0..2 {
            if let (Some(p), Some(c)) = (self.prev[i], cur[i])
                && p.0 == c.0
            {
                deltas[i] = Some((c.1 as f32 - p.1 as f32, c.2 as f32 - p.2 as f32));
            }
        }
        if let Some((dx, dy)) = deltas.iter().flatten().next().copied() {
            self.travel += dx.abs() + dy.abs();
        }

        if count == 1 && self.prev_count == 1 {
            if mouse_mode && let Some((dx, dy)) = deltas.iter().flatten().next().copied() {
                let gain = cfg.touchpad_sensitivity * POINTER_GAIN;
                self.pointer[0] += dx * gain;
                self.pointer[1] += dy * gain;
                let (ix, iy) = (self.pointer[0].trunc(), self.pointer[1].trunc());
                self.pointer[0] -= ix;
                self.pointer[1] -= iy;
                o.dx += ix as i32;
                o.dy += iy as i32;
            }
        } else if count >= 2 && self.prev_count >= 2 {
            let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
            for (dx, dy) in deltas.iter().flatten() {
                sx += dx;
                sy += dy;
                n += 1.0;
            }
            if n > 0.0 {
                self.scroll[0] += sx / n;
                self.scroll[1] += sy / n;
            }
            let natural = cfg.touchpad_natural_scrolling;
            let ny = (self.scroll[1] / SCROLL_STEP).trunc();
            self.scroll[1] -= ny * SCROLL_STEP;
            o.wheel += (if natural { ny } else { -ny }) as i32;
            let nx = (self.scroll[0] / SCROLL_STEP).trunc();
            self.scroll[0] -= nx * SCROLL_STEP;
            o.hwheel += (if natural { -nx } else { nx }) as i32;
        }

        if mouse_mode {
            let pressed = raw.buttons & BTN_TOUCHPAD != 0;
            match (pressed, self.held) {
                (true, None) => {
                    let key = if count >= 2 {
                        KeyCode::BTN_RIGHT
                    } else {
                        KeyCode::BTN_LEFT
                    };
                    o.buttons.push((key, true));
                    self.held = Some(key);
                    self.clicked = true;
                }
                (false, Some(_)) => self.release(o),
                _ => {}
            }
        } else {
            self.release(o);
        }

        if count == 0
            && self.prev_count > 0
            && mouse_mode
            && cfg.touchpad_tap_to_click
            && !self.clicked
            && let Some(t0) = self.session_start
            && now.duration_since(t0) < TAP_MAX
            && self.travel < TAP_SLOP
        {
            let key = if self.max_fingers >= 2 {
                KeyCode::BTN_RIGHT
            } else {
                KeyCode::BTN_LEFT
            };
            o.buttons.push((key, true));
            o.buttons.push((key, false));
        }
        if count == 0 {
            self.session_start = None;
        }

        self.prev = cur;
        self.prev_count = count;
    }
}

#[derive(Default)]
pub struct Motion {
    mouse: Option<VirtualMouse>,
    mouse_failed: bool,
    aim: AimState,
    touchpad: TouchpadMouse,
}

impl Motion {
    pub fn update(
        &mut self,
        raw: &ControllerState,
        out: &mut ControllerState,
        cfg: &InputTransform,
    ) {
        let now = Instant::now();
        let mode = cfg.effective_touchpad_mode();
        let mouse_needed = matches!(mode, TouchpadMode::Mouse | TouchpadMode::GesturesOnly)
            || cfg.gyro_aim.target == GyroAimTarget::Mouse;

        if mouse_needed && self.mouse.is_none() && !self.mouse_failed {
            match VirtualMouse::new() {
                Ok(m) => {
                    println!("{TAG} virtual mouse created");
                    self.mouse = Some(m);
                }
                Err(e) => {
                    eprintln!("{TAG} virtual mouse disabled: {e:#}");
                    self.mouse_failed = true;
                }
            }
        }

        let mut mo = MouseOut::default();
        let (dx, dy) = self.aim.step(raw, out, &cfg.gyro_aim, now);
        mo.dx += dx;
        mo.dy += dy;
        self.touchpad.step(raw, mode, cfg, now, &mut mo);

        if let Some(m) = self.mouse.as_mut() {
            m.send(&mo);
        }
    }

    pub fn wants_touchpad_grab(&self, cfg: &InputTransform) -> bool {
        match cfg.effective_touchpad_mode() {
            TouchpadMode::PassThrough => false,
            TouchpadMode::Disabled => true,
            TouchpadMode::Mouse | TouchpadMode::GesturesOnly => self.mouse.is_some(),
        }
    }
}
