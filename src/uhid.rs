use std::{
    fs::{File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
};

use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};

const UHID_DESTROY: u32 = 1;
const UHID_START: u32 = 2;
const UHID_STOP: u32 = 3;
const UHID_OPEN: u32 = 4;
const UHID_CLOSE: u32 = 5;
const UHID_OUTPUT: u32 = 6;
const UHID_GET_REPORT: u32 = 9;
const UHID_GET_REPORT_REPLY: u32 = 10;
const UHID_CREATE2: u32 = 11;
const UHID_INPUT2: u32 = 12;
const UHID_SET_REPORT: u32 = 13;
const UHID_SET_REPORT_REPLY: u32 = 14;

const DATA_MAX: usize = 4096;
const EVENT_SIZE: usize = 4 + 128 + 64 + 64 + 2 + 2 + 4 * 4 + DATA_MAX;
const MAX_EVENTS_PER_POLL: usize = 64;

pub const BUS_USB: u16 = 3;
pub const EIO: u16 = 5;

pub struct UhidConfig<'a> {
    pub name: &'a str,
    pub phys: &'a str,
    pub uniq: &'a str,
    pub bus: u16,
    pub vendor: u32,
    pub product: u32,
    pub version: u32,
    pub country: u32,
    pub descriptor: &'a [u8],
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UhidEvent {
    Start,
    Stop,
    Open,
    Close,
    Output {
        rtype: u8,
        data: Vec<u8>,
    },
    GetReport {
        id: u32,
        rnum: u8,
        rtype: u8,
    },
    SetReport {
        id: u32,
        rnum: u8,
        rtype: u8,
        data: Vec<u8>,
    },
    Other(u32),
}

pub struct UhidDevice {
    file: File,
    buf: Vec<u8>,
}

fn put_str(dst: &mut [u8], s: &str) {
    let bytes = s.as_bytes();
    let n = bytes.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&bytes[..n]);
}

fn new_event(kind: u32) -> Vec<u8> {
    let mut e = vec![0u8; EVENT_SIZE];
    e[0..4].copy_from_slice(&kind.to_le_bytes());
    e
}

fn create2_event(cfg: &UhidConfig) -> io::Result<Vec<u8>> {
    if cfg.descriptor.len() > DATA_MAX {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "report descriptor too large",
        ));
    }
    let mut e = new_event(UHID_CREATE2);
    let u = &mut e[4..];
    put_str(&mut u[0..128], cfg.name);
    put_str(&mut u[128..192], cfg.phys);
    put_str(&mut u[192..256], cfg.uniq);
    u[256..258].copy_from_slice(&(cfg.descriptor.len() as u16).to_le_bytes());
    u[258..260].copy_from_slice(&cfg.bus.to_le_bytes());
    u[260..264].copy_from_slice(&cfg.vendor.to_le_bytes());
    u[264..268].copy_from_slice(&cfg.product.to_le_bytes());
    u[268..272].copy_from_slice(&cfg.version.to_le_bytes());
    u[272..276].copy_from_slice(&cfg.country.to_le_bytes());
    u[276..276 + cfg.descriptor.len()].copy_from_slice(cfg.descriptor);
    Ok(e)
}

fn input2_event(report: &[u8]) -> io::Result<Vec<u8>> {
    if report.len() > DATA_MAX {
        return Err(io::Error::new(ErrorKind::InvalidInput, "report too large"));
    }
    let mut e = new_event(UHID_INPUT2);
    e[4..6].copy_from_slice(&(report.len() as u16).to_le_bytes());
    e[6..6 + report.len()].copy_from_slice(report);
    Ok(e)
}

fn get_report_reply_event(id: u32, err: u16, data: &[u8]) -> Vec<u8> {
    let data = &data[..data.len().min(DATA_MAX)];
    let mut e = new_event(UHID_GET_REPORT_REPLY);
    e[4..8].copy_from_slice(&id.to_le_bytes());
    e[8..10].copy_from_slice(&err.to_le_bytes());
    e[10..12].copy_from_slice(&(data.len() as u16).to_le_bytes());
    e[12..12 + data.len()].copy_from_slice(data);
    e
}

fn set_report_reply_event(id: u32, err: u16) -> Vec<u8> {
    let mut e = new_event(UHID_SET_REPORT_REPLY);
    e[4..8].copy_from_slice(&id.to_le_bytes());
    e[8..10].copy_from_slice(&err.to_le_bytes());
    e
}

fn le_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

fn parse_event(buf: &[u8]) -> Option<UhidEvent> {
    let kind = le_u32(buf, 0)?;
    let u = buf.get(4..)?;
    Some(match kind {
        UHID_START => UhidEvent::Start,
        UHID_STOP => UhidEvent::Stop,
        UHID_OPEN => UhidEvent::Open,
        UHID_CLOSE => UhidEvent::Close,
        UHID_OUTPUT => {
            let size = le_u16(u, DATA_MAX)? as usize;
            let rtype = *u.get(DATA_MAX + 2)?;
            UhidEvent::Output {
                rtype,
                data: u.get(..size.min(DATA_MAX))?.to_vec(),
            }
        }
        UHID_GET_REPORT => UhidEvent::GetReport {
            id: le_u32(u, 0)?,
            rnum: *u.get(4)?,
            rtype: *u.get(5)?,
        },
        UHID_SET_REPORT => {
            let size = le_u16(u, 6)? as usize;
            UhidEvent::SetReport {
                id: le_u32(u, 0)?,
                rnum: *u.get(4)?,
                rtype: *u.get(5)?,
                data: u.get(8..8 + size.min(DATA_MAX))?.to_vec(),
            }
        }
        other => UhidEvent::Other(other),
    })
}

impl UhidDevice {
    pub fn create(cfg: &UhidConfig) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/uhid")?;
        let flags = fcntl_getfl(&file).map_err(io::Error::from)?;
        fcntl_setfl(&file, flags | OFlags::NONBLOCK).map_err(io::Error::from)?;

        let mut dev = Self {
            file,
            buf: vec![0u8; EVENT_SIZE * 2],
        };
        dev.file.write_all(&create2_event(cfg)?)?;
        Ok(dev)
    }

    pub fn input(&mut self, report: &[u8]) -> io::Result<()> {
        self.file.write_all(&input2_event(report)?)
    }

    pub fn reply_get_report(&mut self, id: u32, err: u16, data: &[u8]) -> io::Result<()> {
        self.file.write_all(&get_report_reply_event(id, err, data))
    }

    pub fn reply_set_report(&mut self, id: u32, err: u16) -> io::Result<()> {
        self.file.write_all(&set_report_reply_event(id, err))
    }

    pub fn poll(&mut self) -> io::Result<Vec<UhidEvent>> {
        let mut events = Vec::new();
        while events.len() < MAX_EVENTS_PER_POLL {
            match self.file.read(&mut self.buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(ev) = parse_event(&self.buf[..n]) {
                        events.push(ev);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(events)
    }
}

impl Drop for UhidDevice {
    fn drop(&mut self) {
        let _ = self.file.write_all(&new_event(UHID_DESTROY));
    }
}
