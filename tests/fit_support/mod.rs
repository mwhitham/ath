//! A writer for synthetic FIT activity files. Every value is invented.
//!
//! `message` writes one data message and, when its layout changed, the
//! definition before it. Each value names its base type, so a test can write
//! any field the FIT profile defines, a reserved value, or a developer field.

#![allow(dead_code)]

/// FIT counts seconds from 1989-12-31T00:00:00Z.
pub const FIT_EPOCH_UNIX: i64 = 631_065_600;

/// FIT seconds for a UTC timestamp such as `2026-06-01T07:00:00Z`.
pub fn fit_time(text: &str) -> u32 {
    let unix = chrono::DateTime::parse_from_rfc3339(text).unwrap().timestamp();
    (unix - FIT_EPOCH_UNIX) as u32
}

/// One field value with its base type.
#[derive(Debug, Clone, Copy)]
pub enum V<'a> {
    Enum(u8),
    U8(u8),
    S8(i8),
    U16(u16),
    S16(i16),
    U32(u32),
    S32(i32),
    F32(f32),
    U64(u64),
    Text(&'a str, u8),
    /// The reserved value of a base type: absent.
    Reserved(u8),
}

impl V<'_> {
    fn base_type(self) -> u8 {
        match self {
            V::Enum(_) => 0x00,
            V::S8(_) => 0x01,
            V::U8(_) => 0x02,
            V::S16(_) => 0x83,
            V::U16(_) => 0x84,
            V::S32(_) => 0x85,
            V::U32(_) => 0x86,
            V::F32(_) => 0x88,
            V::U64(_) => 0x8F,
            V::Text(..) => 0x07,
            V::Reserved(base) => base,
        }
    }

    fn bytes(self) -> Vec<u8> {
        match self {
            V::Enum(value) | V::U8(value) => vec![value],
            V::S8(value) => value.to_le_bytes().to_vec(),
            V::U16(value) => value.to_le_bytes().to_vec(),
            V::S16(value) => value.to_le_bytes().to_vec(),
            V::U32(value) => value.to_le_bytes().to_vec(),
            V::S32(value) => value.to_le_bytes().to_vec(),
            V::F32(value) => value.to_le_bytes().to_vec(),
            V::U64(value) => value.to_le_bytes().to_vec(),
            V::Text(text, size) => {
                let mut bytes = text.as_bytes().to_vec();
                bytes.resize(size as usize, 0);
                bytes
            }
            V::Reserved(base) => match base {
                0x00 | 0x02 | 0x0D => vec![0xff],
                0x01 => vec![0x7f],
                0x83 => i16::MAX.to_le_bytes().to_vec(),
                0x84 => vec![0xff, 0xff],
                0x85 => i32::MAX.to_le_bytes().to_vec(),
                0x86 | 0x88 => vec![0xff; 4],
                0x8B => vec![0, 0],
                _ => panic!("no reserved value written for base type {base:#x}"),
            },
        }
    }
}

/// A developer field in a data message: its number, developer index, and bytes.
#[derive(Debug, Clone)]
pub struct Dev {
    pub number: u8,
    pub developer_index: u8,
    pub bytes: Vec<u8>,
}

/// A message layout: its global number, its fields as (number, size, base
/// type), and its developer fields as (number, size, developer index).
type Layout = (u16, Vec<(u8, u8, u8)>, Vec<(u8, u8, u8)>);

#[derive(Default)]
pub struct FitWriter {
    data: Vec<u8>,
    layouts: Vec<Layout>,
}

impl FitWriter {
    pub fn new() -> FitWriter {
        FitWriter::default()
    }

    fn local_for(&mut self, global: u16, fields: Vec<(u8, u8, u8)>, developer: Vec<(u8, u8, u8)>) -> (u8, bool) {
        let layout = (global, fields, developer);
        if let Some(index) = self.layouts.iter().position(|known| *known == layout) {
            return (index as u8, false);
        }
        assert!(self.layouts.len() < 16, "a test file uses at most 16 layouts");
        self.layouts.push(layout);
        ((self.layouts.len() - 1) as u8, true)
    }

    fn define(&mut self, local: u8) {
        let (global, fields, developer) = self.layouts[local as usize].clone();
        let header = 0x40 | local | if developer.is_empty() { 0 } else { 0x20 };
        self.data.extend_from_slice(&[header, 0, 0]);
        self.data.extend_from_slice(&global.to_le_bytes());
        self.data.push(fields.len() as u8);
        for (number, size, base) in fields {
            self.data.extend_from_slice(&[number, size, base]);
        }
        if !developer.is_empty() {
            self.data.push(developer.len() as u8);
            for (number, size, index) in developer {
                self.data.extend_from_slice(&[number, size, index]);
            }
        }
    }

    /// One data message, with its definition first when its layout is new.
    pub fn message(&mut self, global: u16, fields: &[(u8, V<'_>)]) -> &mut FitWriter {
        self.message_with_developer(global, fields, &[])
    }

    pub fn message_with_developer(&mut self, global: u16, fields: &[(u8, V<'_>)], developer: &[Dev]) -> &mut FitWriter {
        let layout: Vec<(u8, u8, u8)> =
            fields.iter().map(|(number, value)| (*number, value.bytes().len() as u8, value.base_type())).collect();
        let dev_layout: Vec<(u8, u8, u8)> =
            developer.iter().map(|dev| (dev.number, dev.bytes.len() as u8, dev.developer_index)).collect();
        let (local, new) = self.local_for(global, layout, dev_layout);
        if new {
            self.define(local);
        }
        self.data.push(local);
        for (_, value) in fields {
            self.data.extend(value.bytes());
        }
        for dev in developer {
            self.data.extend_from_slice(&dev.bytes);
        }
        self
    }

    /// A data message with a compressed timestamp header: the low five bits
    /// of its time. Its layout must already be defined at local type 0–3.
    pub fn compressed(&mut self, global: u16, fields: &[(u8, V<'_>)], time_low_bits: u8) -> &mut FitWriter {
        let layout: Vec<(u8, u8, u8)> =
            fields.iter().map(|(number, value)| (*number, value.bytes().len() as u8, value.base_type())).collect();
        let (local, new) = self.local_for(global, layout, Vec::new());
        assert!(!new && local < 4, "define the layout first, at one of the first four local types");
        self.data.push(0x80 | (local << 5) | (time_low_bits & 0x1f));
        for (_, value) in fields {
            self.data.extend(value.bytes());
        }
        self
    }

    /// The finished file: a 14-byte header with its check value, the data,
    /// and the file's check value.
    pub fn finish(&self) -> Vec<u8> {
        let mut bytes = vec![14, 0x20, 0x54, 0x08];
        bytes.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b".FIT");
        let header_crc = crc(&bytes);
        bytes.extend_from_slice(&header_crc.to_le_bytes());
        bytes.extend_from_slice(&self.data);
        let file_crc = crc(&bytes);
        bytes.extend_from_slice(&file_crc.to_le_bytes());
        bytes
    }
}

/// The FIT check value (the SDK's CRC-16).
pub fn crc(bytes: &[u8]) -> u16 {
    const TABLE: [u16; 16] = [
        0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800, 0xB401, 0x5000, 0x9C01,
        0x8801, 0x4400,
    ];
    let mut crc: u16 = 0;
    for byte in bytes {
        let mut tmp = TABLE[(crc & 0xF) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc = crc ^ tmp ^ TABLE[(byte & 0xF) as usize];
        tmp = TABLE[(crc & 0xF) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc = crc ^ tmp ^ TABLE[((byte >> 4) & 0xF) as usize];
    }
    crc
}

/// Degrees as FIT semicircles.
pub fn semicircles(degrees: f64) -> i32 {
    (degrees * 2_147_483_648.0 / 180.0).round() as i32
}
