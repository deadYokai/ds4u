use std::{
    ffi::CString,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use crc::{CRC_32_ISO_HDLC, Crc};
use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};

use crate::{common::*, inputs::*};

pub const COMMON_LEN: usize = 47;

const OUTPUT_CRC32_SEED: u8 = 0xa2;

pub const DS_INPUT_REPORT_USB: u8 = 0x01;
pub const DS_INPUT_REPORT_USB_SIZE: usize = 64;
const DS_INPUT_REPORT_BT: u8 = 0x31;
const DS_INPUT_REPORT_BT_SIZE: usize = 78;

pub const DS_OUTPUT_REPORT_USB: u8 = 0x02;
const DS_OUTPUT_REPORT_BT: u8 = 0x31;
const DS_OUTPUT_REPORT_BT_SIZE: usize = 78;
const DS_OUTPUT_TAG: u8 = 0x10;

const DS_OUTPUT_VALID_FLAG0_COMPATIBLE_VIBRATION: u8 = 1 << 0;
#[allow(dead_code)]
const DS_OUTPUT_VALID_FLAG0_HAPTICS_SELECT: u8 = 1 << 1;
const DS_OUTPUT_VALID_FLAG0_RIGHT_TRIGGER_MOTOR_ENABLE: u8 = 1 << 2;
const DS_OUTPUT_VALID_FLAG0_LEFT_TRIGGER_MOTOR_ENABLE: u8 = 1 << 3;
const DS_OUTPUT_VALID_FLAG0_HEADPHONE_VOLUME_ENABLE: u8 = 1 << 4;
const DS_OUTPUT_VALID_FLAG0_SPEAKER_VOLUME_ENABLE: u8 = 1 << 5;
#[allow(dead_code)]
const DS_OUTPUT_VALID_FLAG0_MICROPHONE_VOLUME_ENABLE: u8 = 1 << 6;
const DS_OUTPUT_VALID_FLAG0_AUDIO_CONTROL_ENABLE: u8 = 1 << 7;

const DS_OUTPUT_VALID_FLAG1_MIC_MUTE_LED_CONTROL_ENABLE: u8 = 1 << 0;
const DS_OUTPUT_VALID_FLAG1_POWER_SAVE_CONTROL_ENABLE: u8 = 1 << 1;
const DS_OUTPUT_VALID_FLAG1_LIGHTBAR_CONTROL_ENABLE: u8 = 1 << 2;
#[allow(dead_code)]
const DS_OUTPUT_VALID_FLAG1_RELEASE_LEDS: u8 = 1 << 3;
const DS_OUTPUT_VALID_FLAG1_PLAYER_INDICATOR_CONTROL_ENABLE: u8 = 1 << 4;
#[allow(dead_code)]
const DS_OUTPUT_VALID_FLAG1_HAPTIC_LOW_PASS_FILTER: u8 = 1 << 5;
const DS_OUTPUT_VALID_FLAG1_VIBRATION_ATTENUATION_ENABLE: u8 = 1 << 6;
#[allow(dead_code)]
const DS_OUTPUT_VALID_FLAG1_AUDIO_CONTROL2_ENABLE: u8 = 1 << 7;

#[allow(dead_code)]
const DS_OUTPUT_VALID_FLAG2_LED_BRIGHTNESS_CONTROL_ENABLE: u8 = 1 << 0;
const DS_OUTPUT_VALID_FLAG2_LIGHTBAR_SETUP_CONTROL_ENABLE: u8 = 1 << 1;
const DS_OUTPUT_FLAG2_ENABLE_IMPROVED_RUMBLE_EMULATION: u8 = 1 << 2;

const DS_OUTPUT_POWER_SAVE_CONTROL_AUDIO: u8 = 1 << 3;
const DS_OUTPUT_POWER_SAVE_CONTROL_MIC_MUTE: u8 = 1 << 4;

const DS_OUTPUT_LIGHTBAR_SETUP_LIGHT_ON: u8 = 1 << 0;
const DS_OUTPUT_LIGHTBAR_SETUP_LIGHT_OFF: u8 = 1 << 1;

const DS_OUTPUT_AUDIO_OUTPUT_PATH_SHIFT: u8 = 4;

const DS_STATUS_BATTERY_CAPACITY: u8 = 0x0f;
const DS_STATUS_CHARGING: u8 = 0xf0;
const DS_STATUS_CHARGING_SHIFT: u8 = 4;

const DS_FEATURE_REPORT_FW: u8 = 0xf4;
const DS_FEATURE_REPORT_FW_STATUS: u8 = 0xf5;
const DS_BATTERY_THRESHOLD: u8 = 10;

const DS_OUTPUT_REPORT_BT_HAPTICS: u8 = 0x32;
const DS_OUTPUT_REPORT_BT_HAPTICS_SIZE: usize = 142;

const DS_HAPTICS_SUB_PACKET_SIZED: u8 = 1 << 7;
const DS_HAPTICS_SUB_PACKET_0X11: u8 = 0x11 | DS_HAPTICS_SUB_PACKET_SIZED;
const DS_HAPTICS_SUB_PACKET_0X12: u8 = 0x12 | DS_HAPTICS_SUB_PACKET_SIZED;
const DS_HAPTICS_SUB_PACKET_0X11_LEN: u8 = 7;
const DS_HAPTICS_SUB_PACKET_0X12_LEN: u8 = 64;
pub const HAPTICS_SAMPLE_RATE: u32 = 3000;
pub const HAPTICS_PACKET_FRAMES: usize = 32;
pub const HAPTICS_PACKET_SAMPLES: usize = HAPTICS_PACKET_FRAMES * 2;

pub const DS_FEATURE_REPORT_FIRMWARE_INFO: u8 = 0x20;

const CRC32: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);

#[repr(C, packed)]
struct DualSenseInputReport {
    x: u8,
    y: u8,
    rx: u8,
    ry: u8,
    z: u8,
    rz: u8,
    buttons: [u8; 4],
    gyro: [i16; 3],
    accel: [i16; 3],
    sensor_timestamp: u32,
    touch: [[u8; 4]; 2],
}

impl DualSenseInputReport {
    const MIN_LEN: usize = 40;

    fn parse(d: &[u8]) -> Option<Self> {
        if d.len() < Self::MIN_LEN {
            return None;
        }
        let i16le = |o: usize| i16::from_le_bytes([d[o], d[o + 1]]);
        Some(Self {
            x: d[0],
            y: d[1],
            rx: d[2],
            ry: d[3],
            z: d[4],
            rz: d[5],
            buttons: [d[7], d[8], d[9], d[10]],
            gyro: [i16le(15), i16le(17), i16le(19)],
            accel: [i16le(21), i16le(23), i16le(25)],
            sensor_timestamp: u32::from_le_bytes([d[27], d[28], d[29], d[30]]),
            touch: [[d[32], d[33], d[34], d[35]], [d[36], d[37], d[38], d[39]]],
        })
    }
}

pub struct PolledInput {
    pub state: ControllerState,
    pub status_byte: u8,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BatteryInfo {
    pub capacity: u8,
    pub status: String,
}

pub struct DualSense {
    device: HidDevice,
    is_bt: bool,
    output_seq: u8,
    haptics_output_seq: u8,
    haptics_packet_counter: u8,
    product_id: u16,
    vendor_id: u16,
    serial: String,
    path: String,
    update_mode: Arc<AtomicBool>,
}

impl DualSense {
    pub fn new(api: &HidApi, serial: Option<&str>) -> Result<Self> {
        let mut list = discover(api);
        let desc = match serial {
            Some(s) => list
                .into_iter()
                .find(|d| d.id == s || d.serial == s)
                .ok_or_else(|| {
                    anyhow!(
                        "DualSense controller '{}' not found.\nCheck connection and try refreshing",
                        s
                    )
                })?,
            None => {
                if list.is_empty() {
                    bail!(
                        "No DualSense controller found.\nPlease connect your controller via USB or Bluetooth."
                    );
                }
                list.remove(0)
            }
        };
        Self::open_desc(api, &desc)
    }

    pub fn open_desc(api: &HidApi, d: &DeviceDesc) -> Result<Self> {
        let cpath = CString::new(d.path.as_bytes()).context("invalid hid path")?;
        let device = api.open_path(&cpath)?;
        Ok(DualSense {
            device,
            is_bt: d.is_bt,
            output_seq: 0,
            haptics_output_seq: 0,
            haptics_packet_counter: 0,
            product_id: d.product_id,
            vendor_id: d.vendor_id,
            serial: d.id.clone(),
            path: d.path.clone(),
            update_mode: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn hid_path(&self) -> &str {
        &self.path
    }

    pub fn update_mode_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.update_mode)
    }

    pub fn set_update_mode(&self, active: bool) {
        self.update_mode.store(active, Ordering::SeqCst);
        if active {
            sleep(Duration::from_millis(1100));
        }
    }

    #[inline]
    fn is_updating(&self) -> bool {
        self.update_mode.load(Ordering::Relaxed)
    }

    fn report_status_byte(&mut self, buf: &[u8], size: usize) -> Option<u8> {
        let (id, len, off) = if self.is_bt {
            (DS_INPUT_REPORT_BT, DS_INPUT_REPORT_BT_SIZE, 54)
        } else {
            (DS_INPUT_REPORT_USB, DS_INPUT_REPORT_USB_SIZE, 53)
        };
        (buf[0] == id && size == len).then(|| buf[off])
    }

    pub fn battery_from_status(status_byte: u8) -> BatteryInfo {
        let bat_data = status_byte & DS_STATUS_BATTERY_CAPACITY;
        let charging_status = (status_byte & DS_STATUS_CHARGING) >> DS_STATUS_CHARGING_SHIFT;
        let (capacity, status) = match charging_status {
            0x0 => ((bat_data * 10 + 5).min(100), "Discharging"),
            0x1 => ((bat_data * 10 + 5).min(100), "Charging"),
            0x2 => ((bat_data * 10 + 5).min(100), "Full"),
            0xa | 0xb => (0, "Not charging"),
            _ => (0, "Unknown"),
        };
        BatteryInfo {
            capacity,
            status: status.to_string(),
        }
    }

    pub fn poll_latest_input(&mut self) -> Result<Option<PolledInput>> {
        if self.is_updating() {
            return Ok(None);
        }

        let mut buf = [0u8; DS_INPUT_REPORT_BT_SIZE];
        let mut newest: Option<([u8; DS_INPUT_REPORT_BT_SIZE], usize)> = None;
        loop {
            let n = self.device.read_timeout(&mut buf, 0)?;
            if n == 0 {
                break;
            }
            if self.report_status_byte(&buf, n).is_some() {
                newest = Some((buf, n));
            }
        }
        let Some((raw, n)) = newest else {
            return Ok(None);
        };
        Ok(Some(PolledInput {
            state: self.parse_input_report(&raw, n)?,
            status_byte: self.report_status_byte(&raw, n).unwrap_or(0),
        }))
    }

    pub fn vendor_id(&self) -> u16 {
        self.vendor_id
    }

    fn parse_input_report(&mut self, buf: &[u8], size: usize) -> Result<ControllerState> {
        let (id, expected_size, offset) = if self.is_bt {
            (DS_INPUT_REPORT_BT, DS_INPUT_REPORT_BT_SIZE, 2)
        } else {
            (DS_INPUT_REPORT_USB, DS_INPUT_REPORT_USB_SIZE, 1)
        };

        if buf[0] != id || size != expected_size {
            bail!(
                "Unexpected input report: id=0x{:02X} size={} (expected id=0x{:02X} size={})",
                buf[0],
                size,
                id,
                expected_size
            );
        }

        let r = DualSenseInputReport::parse(&buf[offset..size])
            .ok_or_else(|| anyhow!("Input report too short: {size} bytes"))?;

        let (left_x, left_y, right_x, right_y) = (r.x, r.y, r.rx, r.ry);
        let (l2, r2) = (r.z, r.rz);
        let [b0, b1, b2, _] = r.buttons;
        let dpad = b0 & 0xf;

        let buttons = {
            let mut b: u32 = 0;

            if b0 & 0x10 != 0 {
                b |= BTN_SQUARE;
            }
            if b0 & 0x20 != 0 {
                b |= BTN_CROSS;
            }
            if b0 & 0x40 != 0 {
                b |= BTN_CIRCLE;
            }
            if b0 & 0x80 != 0 {
                b |= BTN_TRIANGLE;
            }
            if b1 & 0x01 != 0 {
                b |= BTN_L1;
            }
            if b1 & 0x02 != 0 {
                b |= BTN_R1;
            }
            if b1 & 0x04 != 0 {
                b |= BTN_L2;
            }
            if b1 & 0x08 != 0 {
                b |= BTN_R2;
            }
            if b1 & 0x10 != 0 {
                b |= BTN_CREATE;
            }
            if b1 & 0x20 != 0 {
                b |= BTN_OPTIONS;
            }
            if b1 & 0x40 != 0 {
                b |= BTN_L3;
            }
            if b1 & 0x80 != 0 {
                b |= BTN_R3;
            }
            if b2 & 0x01 != 0 {
                b |= BTN_PS;
            }
            if b2 & 0x02 != 0 {
                b |= BTN_TOUCHPAD;
            }
            if b2 & 0x04 != 0 {
                b |= BTN_MUTE;
            }

            if self.product_id == DSE_PID {
                if b2 & 0x10 != 0 {
                    b |= BTN_FN_L;
                }
                if b2 & 0x20 != 0 {
                    b |= BTN_FN_R;
                }
                if b2 & 0x40 != 0 {
                    b |= BTN_LPADDLE;
                }
                if b2 & 0x80 != 0 {
                    b |= BTN_RPADDLE;
                }
            }

            b
        };

        let (gyro, accel, sensor_timestamp) = (r.gyro, r.accel, r.sensor_timestamp);

        let mut touch_points = [TouchPoint::default(), TouchPoint::default()];
        let mut touch_count: u8 = 0;

        for (i, tp) in touch_points.iter_mut().enumerate() {
            let t = r.touch[i];
            if (t[0] & 0x80) == 0 {
                let x = (t[1] as u16) | (((t[2] & 0x0f) as u16) << 8);
                let y = ((t[2] >> 4) as u16) | ((t[3] as u16) << 4);
                *tp = TouchPoint {
                    active: true,
                    id: t[0] & 0x7f,
                    x: x.min(TOUCHPAD_MAX_X - 1),
                    y: y.min(TOUCHPAD_MAX_Y - 1),
                };
                touch_count += 1;
            }
        }

        Ok(ControllerState {
            left_x,
            left_y,
            right_x,
            right_y,
            l2,
            r2,
            buttons,
            dpad,
            gyro,
            accel,
            sensor_timestamp,
            touch_count,
            touch_points,
        })
    }

    pub fn get_input_state(&mut self) -> Result<ControllerState> {
        if self.is_updating() {
            bail!("");
        }
        let mut buf = vec![0u8; DS_INPUT_REPORT_BT_SIZE];
        let size = self.device.read_timeout(&mut buf, 16)?;
        if size == 0 {
            bail!("Timeout reading input state");
        }
        self.parse_input_report(&buf, size)
    }

    pub fn get_firmware_info(&self) -> Result<(u16, String, String)> {
        let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
        buf[0] = DS_FEATURE_REPORT_FIRMWARE_INFO;

        let size = self
            .device
            .get_feature_report(&mut buf)
            .context("Failed to read firmware version")?;

        if size < 50 {
            bail!("Feature report too short: {} bytes", size);
        }

        let update_version = u16::from_le_bytes([buf[44], buf[45]]);

        let build_date = String::from_utf8_lossy(&buf[1..12])
            .trim_end_matches('\0')
            .to_string();

        let build_time = String::from_utf8_lossy(&buf[12..20])
            .trim_end_matches('\0')
            .to_string();

        Ok((update_version, build_date, build_time))
    }

    pub fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; len];
        buf[0] = id;
        let size = self
            .device
            .get_feature_report(&mut buf)
            .with_context(|| format!("Failed to read feature report 0x{id:02X}"))?;
        buf.truncate(size);
        Ok(buf)
    }

    pub fn send_common_output(&mut self, common: &[u8]) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };
        let n = common.len().min(COMMON_LEN);
        buf[offset..offset + n].copy_from_slice(&common[..n]);
        self.send_output_report(&mut buf)
    }

    pub fn is_bluetooth(&self) -> bool {
        self.is_bt
    }

    pub fn product_id(&self) -> u16 {
        self.product_id
    }

    pub fn serial(&self) -> &str {
        &self.serial
    }

    fn send_output_report(&mut self, data: &mut [u8]) -> Result<()> {
        if self.is_updating() {
            return Ok(());
        }

        if self.is_bt {
            let len = data.len();
            let crc = self.calc_crc32(data);
            data[len - 4..len].copy_from_slice(&crc.to_le_bytes());
        }

        self.device.write(data)?;
        Ok(())
    }

    fn calc_crc32(&self, data: &[u8]) -> u32 {
        let mut digest = CRC32.digest();
        digest.update(&[OUTPUT_CRC32_SEED]);
        digest.update(&data[0..data.len() - 4]);
        digest.finalize()
    }

    fn init_output_report(&mut self) -> Vec<u8> {
        if self.is_bt {
            let mut buf = vec![0u8; DS_OUTPUT_REPORT_BT_SIZE];
            buf[0] = DS_OUTPUT_REPORT_BT;
            buf[1] = self.output_seq << 4;
            buf[2] = DS_OUTPUT_TAG;

            self.output_seq = (self.output_seq + 1) % 16;
            buf
        } else {
            let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE - 1];
            buf[0] = DS_OUTPUT_REPORT_USB;
            buf
        }
    }

    pub fn set_lightbar(&mut self, r: u8, g: u8, b: u8, brightness: u8) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset + 1] = DS_OUTPUT_VALID_FLAG1_LIGHTBAR_CONTROL_ENABLE;

        let max_brightness = 255u16;

        buf[offset + 44] = ((brightness as u16 * r as u16) / max_brightness) as u8;
        buf[offset + 45] = ((brightness as u16 * g as u16) / max_brightness) as u8;
        buf[offset + 46] = ((brightness as u16 * b as u16) / max_brightness) as u8;

        self.send_output_report(&mut buf)
    }

    pub fn set_lightbar_enabled(&mut self, enabled: bool) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset + 38] = DS_OUTPUT_VALID_FLAG2_LIGHTBAR_SETUP_CONTROL_ENABLE;
        buf[offset + 41] = if enabled {
            DS_OUTPUT_LIGHTBAR_SETUP_LIGHT_ON
        } else {
            DS_OUTPUT_LIGHTBAR_SETUP_LIGHT_OFF
        };

        self.send_output_report(&mut buf)
    }

    pub fn set_player_leds(&mut self, n: u8) -> Result<()> {
        const PLAYER_LED_PATTERNS: [u8; 8] = [
            0b00000, 0b00100, 0b01010, 0b10101, 0b11011, 0b11111, 0b10001, 0b01110,
        ];

        let n = n.min(7);

        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset + 1] = DS_OUTPUT_VALID_FLAG1_PLAYER_INDICATOR_CONTROL_ENABLE;
        buf[offset + 43] = PLAYER_LED_PATTERNS[n as usize];

        self.send_output_report(&mut buf)
    }

    pub fn set_speaker(&mut self, mode: &str) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset] = DS_OUTPUT_VALID_FLAG0_AUDIO_CONTROL_ENABLE;

        buf[offset + 7] = match mode {
            "internal" => 3 << DS_OUTPUT_AUDIO_OUTPUT_PATH_SHIFT,
            "headphone" => 0,
            "both" => 2 << DS_OUTPUT_AUDIO_OUTPUT_PATH_SHIFT,
            _ => 0,
        };

        self.send_output_report(&mut buf)
    }

    pub fn set_volume(&mut self, volume: u8) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        let max_volume = 255u16;

        buf[offset] = DS_OUTPUT_VALID_FLAG0_HEADPHONE_VOLUME_ENABLE;
        buf[offset + 4] = (volume as u16 * 0x7f / max_volume) as u8;

        buf[offset] |= DS_OUTPUT_VALID_FLAG0_SPEAKER_VOLUME_ENABLE;
        buf[offset + 5] = (volume as u16 * 0x64 / max_volume) as u8;

        self.send_output_report(&mut buf)
    }

    pub fn set_vibration(&mut self, rumble: u8, trigger: u8) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset + 1] = DS_OUTPUT_VALID_FLAG1_VIBRATION_ATTENUATION_ENABLE;
        buf[offset + 36] = (trigger & 0x07) | ((rumble & 0x07) << 4);

        self.send_output_report(&mut buf)
    }

    pub fn set_rumble(&mut self, left: u8, right: u8) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset] |= DS_OUTPUT_VALID_FLAG0_COMPATIBLE_VIBRATION;
        buf[offset + 2] = right;
        buf[offset + 3] = left;
        buf[offset + 38] |= DS_OUTPUT_FLAG2_ENABLE_IMPROVED_RUMBLE_EMULATION;

        self.send_output_report(&mut buf)
    }

    pub fn set_haptics(&mut self, samples: &[i8; HAPTICS_PACKET_SAMPLES]) -> Result<()> {
        if !self.is_bt {
            bail!("Haptics output requires a Bluetooth connection");
        }

        let mut buf = vec![0u8; DS_OUTPUT_REPORT_BT_HAPTICS_SIZE];

        buf[0] = DS_OUTPUT_REPORT_BT_HAPTICS;
        buf[1] = self.haptics_output_seq << 4;
        self.haptics_output_seq = (self.haptics_output_seq + 1) & 0x0f;

        buf[2] = DS_HAPTICS_SUB_PACKET_0X11;
        buf[3] = DS_HAPTICS_SUB_PACKET_0X11_LEN;
        buf[4] = 0xfe;
        buf[9] = 0xff;
        buf[10] = self.haptics_packet_counter;
        self.haptics_packet_counter = self.haptics_packet_counter.wrapping_add(1);

        buf[11] = DS_HAPTICS_SUB_PACKET_0X12;
        buf[12] = DS_HAPTICS_SUB_PACKET_0X12_LEN;
        for (i, &s) in samples.iter().enumerate() {
            buf[13 + i] = s as u8;
        }

        self.send_output_report(&mut buf)
    }

    pub fn set_mic(&mut self, enabled: bool) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset + 1] = DS_OUTPUT_VALID_FLAG1_POWER_SAVE_CONTROL_ENABLE;
        if enabled {
            buf[offset + 9] &= !DS_OUTPUT_POWER_SAVE_CONTROL_MIC_MUTE;
            buf[offset + 9] &= !DS_OUTPUT_POWER_SAVE_CONTROL_AUDIO;
        } else {
            buf[offset + 9] |= DS_OUTPUT_POWER_SAVE_CONTROL_MIC_MUTE;
        }

        self.send_output_report(&mut buf)
    }

    pub fn set_mic_led(&mut self, state: MicLedState) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        buf[offset + 1] = DS_OUTPUT_VALID_FLAG1_MIC_MUTE_LED_CONTROL_ENABLE;
        buf[offset + 8] = match state {
            MicLedState::Off => 0,
            MicLedState::On => 1,
            MicLedState::Pulse => 2,
        };

        self.send_output_report(&mut buf)
    }

    pub fn set_trigger_effect(
        &mut self,
        left: bool,
        right: bool,
        mode: u8,
        params: &[u8],
    ) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        if right {
            buf[offset] |= DS_OUTPUT_VALID_FLAG0_RIGHT_TRIGGER_MOTOR_ENABLE;
        }

        if left {
            buf[offset] |= DS_OUTPUT_VALID_FLAG0_LEFT_TRIGGER_MOTOR_ENABLE;
        }

        buf[offset + 10] = mode;
        for (i, &p) in params.iter().enumerate().take(10) {
            buf[offset + 11 + i] = p;
        }

        buf[offset + 21] = mode;
        for (i, &p) in params.iter().enumerate().take(10) {
            buf[offset + 22 + i] = p;
        }

        self.send_output_report(&mut buf)
    }

    pub fn set_trigger_effects(
        &mut self,
        left: Option<(u8, [u8; 10])>,
        right: Option<(u8, [u8; 10])>,
    ) -> Result<()> {
        let mut buf = self.init_output_report();
        let offset = if self.is_bt { 3 } else { 1 };

        if let Some((mode, params)) = right {
            buf[offset] |= DS_OUTPUT_VALID_FLAG0_RIGHT_TRIGGER_MOTOR_ENABLE;
            buf[offset + 10] = mode;
            for (i, &p) in params.iter().enumerate().take(10) {
                buf[offset + 11 + i] = p;
            }
        }

        if let Some((mode, params)) = left {
            buf[offset] |= DS_OUTPUT_VALID_FLAG0_LEFT_TRIGGER_MOTOR_ENABLE;
            buf[offset + 21] = mode;
            for (i, &p) in params.iter().enumerate().take(10) {
                buf[offset + 22 + i] = p;
            }
        }

        if left.is_none() && right.is_none() {
            return Ok(());
        }

        self.send_output_report(&mut buf)
    }

    pub fn set_trigger_off(&mut self) -> Result<()> {
        self.set_trigger_effect(true, true, DS_TRIGGER_EFFECT_OFF, &[0; 10])
    }

    pub fn get_battery(&mut self) -> Result<BatteryInfo> {
        if self.is_updating() {
            bail!("");
        }

        let mut buf = vec![0u8; DS_INPUT_REPORT_BT_SIZE];
        let size = self.device.read_timeout(&mut buf, 1000)?;

        if size == 0 {
            bail!("Timeout");
        }

        let (report, report_size, status_offset) = if self.is_bt {
            (DS_INPUT_REPORT_BT, DS_INPUT_REPORT_BT_SIZE, 54)
        } else {
            (DS_INPUT_REPORT_USB, DS_INPUT_REPORT_USB_SIZE, 53)
        };

        if buf[0] != report || size != report_size {
            bail!("Invalid report received");
        }

        let status_byte = buf[status_offset];

        Ok(DualSense::battery_from_status(status_byte))
    }

    pub fn update_firmware(
        &mut self,
        firmware_data: &[u8],
        progress_callback: impl Fn(u32) + Send + 'static,
    ) -> Result<()> {
        if self.is_bt {
            bail!("Firmware update not supported over Bluetooth.");
        }

        if firmware_data.len() != FIRMWARE_SIZE {
            bail!(
                "Invalid firmware size: {} bytes (expected {})",
                firmware_data.len(),
                FIRMWARE_SIZE
            );
        }

        let battery = self.get_battery()?;
        if battery.capacity < DS_BATTERY_THRESHOLD {
            bail!(
                "Battery too low: {}% (need at least {}%)",
                battery.capacity,
                DS_BATTERY_THRESHOLD
            );
        }

        self.check_firmware_compatibility(firmware_data)?;

        progress_callback(0);

        self.firmware_start(firmware_data)?;

        progress_callback(5);

        self.firmware_write(firmware_data, &progress_callback)?;

        progress_callback(95);

        self.firmware_verify()?;

        progress_callback(98);

        self.firmware_finale()?;

        progress_callback(100);
        Ok(())
    }

    fn check_firmware_compatibility(&self, firmware_data: &[u8]) -> Result<()> {
        if firmware_data.len() < 0x80 {
            bail!("Firmware file too small");
        }

        let fw_product_id = u16::from_le_bytes([firmware_data[0x62], firmware_data[0x63]]);
        let fw_version = u16::from_le_bytes([firmware_data[0x78], firmware_data[0x79]]);

        if fw_product_id != self.product_id {
            bail!(
                "Firmware incompatible. Firmware device: 0x{:04X}, Connected device: 0x{:04X}",
                fw_product_id,
                self.product_id
            );
        }

        let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
        buf[0] = 0x20;

        match self.device.get_feature_report(&mut buf) {
            Ok(DS_INPUT_REPORT_USB_SIZE) => {
                let current_version = u16::from_le_bytes([buf[44], buf[45]]);
                println!(
                    "Updating firmware for {} from 0x{:04X} to 0x{:04X}",
                    if self.product_id == DS_PID {
                        "DualSense"
                    } else {
                        "DualSense Edge"
                    },
                    current_version,
                    fw_version
                );
            }
            _ => {
                eprintln!("Warning: Could not read current firmware version");
            }
        }

        Ok(())
    }

    fn send_firmware_feature(&self, buf: &[u8]) -> Result<()> {
        if self.is_bt {
            bail!("Please connect to USB.");
        }
        self.device.send_feature_report(buf).map_err(|e| {
            anyhow!(
                "Failed to send firmware data: {}.
                    Controller may have disconnected.",
                e
            )
        })
    }

    fn firmware_wait_status(&self, expected: u8) -> Result<()> {
        let start = Instant::now();
        loop {
            if start.elapsed() > Duration::from_secs(120) {
                bail!("Firmware update timeout");
            }

            let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
            buf[0] = DS_FEATURE_REPORT_FW_STATUS;

            self.device.get_feature_report(&mut buf)?;

            let phase = buf[1];
            let status = buf[2];

            if phase != expected {
                bail!(
                    "Unexpected phase: 0x{:02x} (expected 0x{:02x})",
                    phase,
                    expected
                );
            }

            match expected {
                0x00 => match status {
                    0x00 => return Ok(()),
                    0x04 | 0x10 => {
                        sleep(Duration::from_millis(10));
                        continue;
                    }
                    0x01 => bail!("Start error 0x01: CMAC check error"),
                    0x02 => bail!("Start error 0x02: Version check error"),
                    0x03 => bail!("Start error 0x03: Capability info error"),
                    0x05 => bail!("Start error 0x05: Flash/erase error"),
                    0x06 => bail!("Start error 0x06: Info not received"),
                    0x11 => bail!("Start error 0x11: Common param error"),
                    0xFF => bail!("Start error 0xFF: Internal error"),
                    _ => bail!("Start unknown status: 0x{:02x}", status),
                },

                0x01 => match status {
                    0x00 | 0x03 => return Ok(()),
                    0x01 | 0x10 => {
                        sleep(Duration::from_millis(10));
                        continue;
                    }
                    0x02 => bail!("Write error 0x02: Image flash/write error"),
                    0x04 => bail!("Write error 0x04: Update not started"),
                    0x11 => bail!("Write error 0x11: Common param error"),
                    0xFF => bail!("Write error 0xFF: Internal error"),
                    _ => bail!("Write unknown status: 0x{:02x}", status),
                },

                0x02 => match status {
                    0x00 => return Ok(()),
                    0x10 => {
                        sleep(Duration::from_millis(10));
                        continue;
                    }
                    0x01 => bail!("Verify error 0x01: CMAC check error"),
                    0x02 => bail!("Verify error 0x02: Version check error"),
                    0x03 => bail!("Verify error 0x03: Capability info error"),
                    0x04 => bail!("Verify error 0x04: Firmware body CMAC check error"),
                    0x11 => bail!("Verify error 0x11: Common param error"),
                    0xFF => bail!("Verify error 0xFF: Internal error"),
                    _ => bail!("Verify unknown status: 0x{:02x}", status),
                },

                _ => bail!("Unknown phase: 0x{:02x}", expected),
            }
        }
    }

    fn firmware_start(&mut self, firmware_data: &[u8]) -> Result<()> {
        for offset in (0..256).step_by(57) {
            let remaining = 256 - offset;
            let chunk_size = remaining.min(57);

            let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
            buf[0] = DS_FEATURE_REPORT_FW;
            buf[2] = chunk_size as u8;
            buf[3..3 + chunk_size].copy_from_slice(&firmware_data[offset..offset + chunk_size]);

            self.send_firmware_feature(&buf)?;

            if offset == 0 {
                sleep(Duration::from_millis(50));
            }
        }

        self.firmware_wait_status(0x0)
    }

    fn firmware_write(
        &mut self,
        firmware_data: &[u8],
        progress_callback: impl Fn(u32),
    ) -> Result<()> {
        let total_size = firmware_data.len();

        let write_len = total_size - 256;

        for offset in (256..total_size).step_by(0x8000) {
            for chunk_offset in (0..0x8000).step_by(57) {
                let global_offset = offset + chunk_offset;

                if global_offset >= total_size {
                    break;
                }

                let remaining = 0x8000 - chunk_offset;
                let packet_size = remaining.min(57);
                let actual_size = (total_size - global_offset).min(packet_size);

                let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
                buf[0] = DS_FEATURE_REPORT_FW;
                buf[1] = 0x01;
                buf[2] = actual_size as u8;
                buf[3..3 + actual_size]
                    .copy_from_slice(&firmware_data[global_offset..global_offset + actual_size]);

                self.send_firmware_feature(&buf)?;
                self.firmware_wait_status(0x01)?;
                sleep(Duration::from_millis(10));

                let written = global_offset - 256 + actual_size;
                let progress = (written * 90 / write_len.max(1) + 5).min(95);

                progress_callback(progress.min(95) as u32);
            }
        }

        Ok(())
    }

    fn firmware_verify(&mut self) -> Result<()> {
        let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
        buf[0] = DS_FEATURE_REPORT_FW;
        buf[1] = 0x02;

        self.send_firmware_feature(&buf)?;
        self.firmware_wait_status(0x02)
    }

    fn firmware_finale(&mut self) -> Result<()> {
        let mut buf = vec![0u8; DS_INPUT_REPORT_USB_SIZE];
        buf[0] = DS_FEATURE_REPORT_FW;
        buf[1] = 0x03;

        self.send_firmware_feature(&buf)
    }
}

pub fn list_devices(api: &HidApi) -> Vec<String> {
    api.device_list()
        .filter(|info| {
            info.vendor_id() == DS_VID
                && (info.product_id() == DS_PID || info.product_id() == DSE_PID)
        })
        .map(|info| {
            let connection = if info.interface_number() == -1 {
                "Bluetooth"
            } else {
                "USB"
            };
            let serial = info.serial_number().unwrap_or("Unknown");
            format!("{} ({})", serial, connection)
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct DeviceDesc {
    pub id: String,
    pub serial: String,
    pub product_id: u16,
    pub vendor_id: u16,
    pub is_bt: bool,
    pub path: String,
}

impl DeviceDesc {
    pub fn info(&self, index: usize) -> DeviceInfo {
        DeviceInfo {
            id: self.id.clone(),
            serial: self.serial.clone(),
            product_id: self.product_id,
            is_bt: self.is_bt,
            index,
            profile: String::new(),
            battery: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub serial: String,
    pub product_id: u16,
    pub is_bt: bool,
    pub index: usize,
    pub profile: String,
    pub battery: Option<BatteryInfo>,
}

pub fn discover(api: &HidApi) -> Vec<DeviceDesc> {
    let mut out: Vec<DeviceDesc> = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != DS_VID
            || (info.product_id() != DS_PID && info.product_id() != DSE_PID)
        {
            continue;
        }
        let path = info.path().to_string_lossy().into_owned();
        let serial = info
            .serial_number()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let id = serial.clone().unwrap_or_else(|| format!("hidraw:{path}"));
        let desc = DeviceDesc {
            id,
            serial: serial.unwrap_or_else(|| "Unknown".into()),
            product_id: info.product_id(),
            vendor_id: info.vendor_id(),
            is_bt: info.interface_number() == -1,
            path,
        };
        match out.iter().position(|d| d.id == desc.id) {
            Some(i) => {
                if out[i].is_bt && !desc.is_bt {
                    out[i] = desc;
                }
            }
            None => out.push(desc),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}
