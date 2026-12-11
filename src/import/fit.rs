//! FIT activity files: the decoder and what an activity holds.
//!
//! [`messages`] decodes every message of a FIT file. [`read_activity`] reads
//! the messages an activity import uses (3.0.0 spec section 7; the device
//! settings study, section 1):
//!
//! - `record` (20): time, position, heart rate, power, cadence, speed,
//!   distance, altitude, and temperature. The enhanced speed and altitude are
//!   preferred over the short ones.
//! - `event` (21): timer starts and stops, so a stop is not read as a gap.
//! - `session` (18) and `lap` (19): sport and sub-sport, times, and the
//!   device's totals.
//! - `zones_target` (7), `time_in_zone` (216) for a session, and
//!   `user_profile` (3): the settings the device used.
//! - `weather_conditions` (128), `file_id` (0), and the developer field
//!   descriptions (206).
//!
//! FIT marks an absent value with one reserved value per base type, such as
//! `0x7FFFFFFF` for a 32-bit signed integer. A reserved value is absent, not a
//! coordinate or a zero. A stored zero is a measured zero. A record message
//! without a time is left out, because a missing time is not the FIT epoch.
//!
//! The 2.1.0 decoder read only record messages and four of their fields. It
//! read a `float32` as an integer, lost its place after a definition with
//! developer fields, and refused compressed timestamps. Those three are fixed
//! here. Its error texts are kept.

use std::collections::{BTreeSet, HashMap};

/// A field's value: numbers (one per array element, none when reserved), or text.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Numbers(Vec<Option<f64>>),
    Text(String),
}

impl FieldValue {
    /// The first element, when it is present.
    pub fn number(&self) -> Option<f64> {
        match self {
            FieldValue::Numbers(values) => values.first().copied().flatten(),
            FieldValue::Text(_) => None,
        }
    }
}

/// The raw bytes of one developer field in a data message.
#[derive(Debug, Clone, PartialEq)]
pub struct DeveloperValue {
    pub developer_index: u8,
    pub number: u8,
    pub raw: Vec<u8>,
    pub little_endian: bool,
}

/// One data message.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub global: u16,
    pub fields: Vec<(u8, FieldValue)>,
    pub developer: Vec<DeveloperValue>,
}

impl Message {
    pub fn field(&self, number: u8) -> Option<&FieldValue> {
        self.fields.iter().find(|(field, _)| *field == number).map(|(_, value)| value)
    }

    /// A field's first value, scaled: `value / scale - offset`.
    pub fn scaled(&self, number: u8, scale: f64, offset: f64) -> Option<f64> {
        self.field(number)?.number().map(|value| value / scale - offset)
    }

    pub fn number(&self, number: u8) -> Option<f64> {
        self.scaled(number, 1.0, 0.0)
    }

    pub fn text(&self, number: u8) -> Option<&str> {
        match self.field(number)? {
            FieldValue::Text(text) => Some(text),
            FieldValue::Numbers(_) => None,
        }
    }
}

#[derive(Debug)]
struct FieldDef {
    number: u8,
    size: u8,
    base_type: u8,
}

#[derive(Debug)]
struct DeveloperDef {
    number: u8,
    size: u8,
    developer_index: u8,
}

#[derive(Debug)]
struct Definition {
    global: u16,
    little_endian: bool,
    fields: Vec<FieldDef>,
    developer: Vec<DeveloperDef>,
}

/// The timestamp field number, shared by every message.
pub const TIMESTAMP: u8 = 253;

/// Every data message of a FIT file, in file order, across chained files. The
/// error text for a damaged file is what 2.1.0 reported.
pub fn messages(bytes: &[u8]) -> Result<Vec<Message>, String> {
    if bytes.len() < 12 {
        return Err("FIT file is too short".into());
    }
    let mut out = Vec::new();
    let mut start = 0;
    // A file may hold several FIT files one after another, each with its
    // header and its two-byte check value.
    while start < bytes.len() {
        let rest = &bytes[start..];
        if start > 0 && (rest.len() < 12 || &rest[8..12] != b".FIT") {
            break;
        }
        let end = read_one(rest, &mut out)?;
        start += end + 2;
    }
    Ok(out)
}

/// Read one FIT file at the start of `bytes`; returns where its data ends.
fn read_one(bytes: &[u8], out: &mut Vec<Message>) -> Result<usize, String> {
    let header_len = bytes[0] as usize;
    if header_len < 12 || bytes.len() < header_len.max(12) || &bytes[8..12] != b".FIT" {
        return Err("FIT header is not readable".into());
    }
    let data_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let data_end = header_len + data_size;
    if bytes.len() < data_end {
        return Err("FIT data is shorter than the header says".into());
    }
    let mut cursor = header_len;
    let mut definitions: [Option<Definition>; 16] = Default::default();
    let mut last_timestamp: Option<u32> = None;
    while cursor < data_end {
        let header = bytes[cursor];
        cursor += 1;
        let (local, compressed_time) = if header & 0x80 != 0 {
            // A compressed timestamp header: local type in bits 5–6, and the
            // low five bits of the time in bits 0–4.
            let Some(last) = last_timestamp else {
                return Err("a compressed FIT timestamp comes before any full timestamp".into());
            };
            let offset = u32::from(header & 0x1f);
            let mut time = (last & !0x1f) + offset;
            if offset < (last & 0x1f) {
                time += 0x20;
            }
            last_timestamp = Some(time);
            (((header >> 5) & 0x03) as usize, Some(time))
        } else {
            ((header & 0x0f) as usize, None)
        };
        if compressed_time.is_none() && header & 0x40 != 0 {
            if cursor + 5 > data_end {
                return Err("FIT definition is cut off".into());
            }
            let architecture = bytes[cursor + 1];
            let global = if architecture == 0 {
                u16::from_le_bytes([bytes[cursor + 2], bytes[cursor + 3]])
            } else {
                u16::from_be_bytes([bytes[cursor + 2], bytes[cursor + 3]])
            };
            let count = bytes[cursor + 4] as usize;
            cursor += 5;
            if cursor + count * 3 > data_end {
                return Err("FIT field list is cut off".into());
            }
            let mut fields = Vec::with_capacity(count);
            for _ in 0..count {
                fields.push(FieldDef { number: bytes[cursor], size: bytes[cursor + 1], base_type: bytes[cursor + 2] });
                cursor += 3;
            }
            let mut developer = Vec::new();
            if header & 0x20 != 0 {
                if cursor + 1 > data_end {
                    return Err("FIT field list is cut off".into());
                }
                let count = bytes[cursor] as usize;
                cursor += 1;
                if cursor + count * 3 > data_end {
                    return Err("FIT field list is cut off".into());
                }
                for _ in 0..count {
                    developer.push(DeveloperDef {
                        number: bytes[cursor],
                        size: bytes[cursor + 1],
                        developer_index: bytes[cursor + 2],
                    });
                    cursor += 3;
                }
            }
            definitions[local] = Some(Definition { global, little_endian: architecture == 0, fields, developer });
            continue;
        }
        let Some(definition) = definitions[local].as_ref() else {
            return Err("FIT data message has no definition".into());
        };
        let mut message = Message { global: definition.global, fields: Vec::new(), developer: Vec::new() };
        for field in &definition.fields {
            if cursor + field.size as usize > data_end {
                return Err("FIT field is cut off".into());
            }
            let raw = &bytes[cursor..cursor + field.size as usize];
            cursor += field.size as usize;
            let value = decode(raw, field.base_type, definition.little_endian);
            if field.number == TIMESTAMP {
                if let Some(seconds) = value.number() {
                    last_timestamp = Some(seconds as u32);
                }
            }
            message.fields.push((field.number, value));
        }
        for field in &definition.developer {
            if cursor + field.size as usize > data_end {
                return Err("FIT field is cut off".into());
            }
            message.developer.push(DeveloperValue {
                developer_index: field.developer_index,
                number: field.number,
                raw: bytes[cursor..cursor + field.size as usize].to_vec(),
                little_endian: definition.little_endian,
            });
            cursor += field.size as usize;
        }
        if let Some(time) = compressed_time {
            if message.field(TIMESTAMP).is_none() {
                message.fields.push((TIMESTAMP, FieldValue::Numbers(vec![Some(f64::from(time))])));
            }
        }
        out.push(message);
    }
    Ok(data_end)
}

/// The size in bytes of one value of a base type.
fn base_size(base: u8) -> usize {
    match base {
        0 | 1 | 2 | 7 | 10 | 13 => 1,
        3 | 4 | 11 => 2,
        5 | 6 | 8 | 12 => 4,
        9 | 14 | 15 | 16 => 8,
        _ => 1,
    }
}

/// Decode a field: text for a string, otherwise one number per element. A
/// field whose size is not a whole number of elements has no values.
pub fn decode(bytes: &[u8], base_type: u8, little_endian: bool) -> FieldValue {
    let base = base_type & 0x1f;
    if base == 7 {
        let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
        return FieldValue::Text(String::from_utf8_lossy(&bytes[..end]).into_owned());
    }
    let size = base_size(base);
    if bytes.is_empty() || !bytes.len().is_multiple_of(size) {
        return FieldValue::Numbers(Vec::new());
    }
    FieldValue::Numbers(bytes.chunks(size).map(|chunk| element(chunk, base, little_endian)).collect())
}

fn element(bytes: &[u8], base: u8, little_endian: bool) -> Option<f64> {
    let mut ordered = bytes.to_vec();
    if !little_endian {
        ordered.reverse();
    }
    let unsigned = ordered.iter().rev().fold(0u64, |total, byte| (total << 8) | u64::from(*byte));
    let all_set = ordered.iter().all(|byte| *byte == 0xff);
    let value = match base {
        0 | 2 | 13 => (unsigned != 0xff).then_some(unsigned as f64)?,
        10..=12 | 16 => (unsigned != 0).then_some(unsigned as f64)?,
        1 => {
            let value = unsigned as u8 as i8;
            (value != i8::MAX).then_some(f64::from(value))?
        }
        3 => {
            let value = unsigned as u16 as i16;
            (value != i16::MAX).then_some(f64::from(value))?
        }
        4 => (unsigned != 0xffff).then_some(unsigned as f64)?,
        5 => {
            let value = unsigned as u32 as i32;
            (value != i32::MAX).then_some(f64::from(value))?
        }
        6 => (unsigned != 0xffff_ffff).then_some(unsigned as f64)?,
        8 => {
            if all_set {
                return None;
            }
            f64::from(f32::from_bits(unsigned as u32))
        }
        9 => {
            if all_set {
                return None;
            }
            f64::from_bits(unsigned)
        }
        14 => {
            let value = unsigned as i64;
            (value != i64::MAX).then_some(value as f64)?
        }
        15 => (unsigned != u64::MAX).then_some(unsigned as f64)?,
        _ => return None,
    };
    value.is_finite().then_some(value)
}

/// FIT counts seconds from 1989-12-31T00:00:00Z.
pub fn fit_timestamp_ms(seconds: f64) -> i64 {
    const FIT_EPOCH_UNIX: i64 = 631_065_600;
    (FIT_EPOCH_UNIX + seconds as i64) * 1000
}

fn semicircles_to_degrees(value: Option<f64>) -> Option<f64> {
    Some(value? as i32 as f64 * (180.0 / 2_147_483_648.0))
}

// ---- What an activity holds ----------------------------------------------

/// One record message with a time. Cadence is as the file wrote it, with its
/// fraction added: strides per minute for running, not steps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitRecord {
    /// Milliseconds since 1970.
    pub at_ms: i64,
    pub latitude_deg: Option<f64>,
    pub longitude_deg: Option<f64>,
    pub heart_rate: Option<f64>,
    pub power: Option<f64>,
    pub cadence: Option<f64>,
    pub speed: Option<f64>,
    pub distance: Option<f64>,
    pub altitude: Option<f64>,
    pub temperature: Option<f64>,
}

/// A timer start or stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Start,
    Stop,
}

/// A device total, scaled to its unit, under the FIT profile's name.
pub type Totals = Vec<(&'static str, f64)>;

/// A session (18) or lap (19).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitPeriod {
    pub sport: Option<u8>,
    pub sub_sport: Option<u8>,
    pub start_ms: Option<i64>,
    /// The message's own time: when the period ended.
    pub end_ms: Option<i64>,
    pub elapsed_s: Option<f64>,
    pub totals: Totals,
    /// A lap's `intensity` and `lap_trigger`, or a session's `sport_profile_name`.
    pub labels: Vec<(&'static str, String)>,
    /// `session.threshold_power` (45): the threshold the device used for scores.
    pub threshold_power: Option<f64>,
}

/// Settings the device used: `zones_target` (7), a session's `time_in_zone`
/// (216), or `user_profile` (3).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitSettings {
    pub threshold_power: Option<f64>,
    pub threshold_heart_rate: Option<f64>,
    pub max_heart_rate: Option<f64>,
    pub resting_heart_rate: Option<f64>,
    /// How heart-rate zones are built: `custom`, `percent_max_hr`, `percent_hrr`, `percent_lthr`.
    pub hr_calc_type: Option<&'static str>,
    /// How power zones are built: `custom`, `percent_ftp`.
    pub pwr_calc_type: Option<&'static str>,
}

/// `user_profile` maximum heart rate settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitProfile {
    pub max_heart_rate: Option<f64>,
    pub max_running_heart_rate: Option<f64>,
    pub max_cycling_heart_rate: Option<f64>,
    pub resting_heart_rate: Option<f64>,
}

/// Everything an activity import reads from one FIT file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitActivity {
    pub manufacturer: Option<u16>,
    pub product: Option<u16>,
    pub serial_number: Option<f64>,
    pub records: Vec<FitRecord>,
    pub timers: Vec<(i64, Timer)>,
    pub sessions: Vec<FitPeriod>,
    pub laps: Vec<FitPeriod>,
    pub zones_target: Option<FitSettings>,
    /// The `time_in_zone` settings for each session, by session index.
    pub session_zones: HashMap<usize, FitSettings>,
    pub profile: Option<FitProfile>,
    pub weather_temperature_c: Option<f64>,
    pub weather_humidity_pct: Option<f64>,
    /// What the file held that the import does not read, by name.
    pub left_out: BTreeSet<String>,
    /// Developer fields that stand for a standard record field, by name.
    pub developer_fields: BTreeSet<String>,
}

/// Manufacturer numbers the import uses (FIT profile `manufacturer`).
pub const CONCEPT2: u16 = 40;
pub const ZWIFT: u16 = 260;

/// A developer field description (206).
#[derive(Debug, Clone)]
struct DeveloperField {
    name: String,
    base_type: u8,
    scale: f64,
    offset: f64,
    native_message: Option<u16>,
    native_field: Option<u8>,
}

/// Read an activity's messages. The error text for a damaged file is what
/// 2.1.0 reported.
pub fn read_activity(bytes: &[u8]) -> Result<FitActivity, String> {
    let messages = messages(bytes)?;
    let mut activity = FitActivity::default();
    let mut developer_fields: HashMap<(u8, u8), DeveloperField> = HashMap::new();
    let mut zones: Vec<(Option<u16>, Option<usize>, FitSettings)> = Vec::new();
    for message in &messages {
        match message.global {
            0 => {
                activity.manufacturer = message.number(1).map(|value| value as u16);
                activity.product = message.number(2).map(|value| value as u16);
                activity.serial_number = message.number(3);
            }
            3 => {
                activity.profile = Some(FitProfile {
                    max_heart_rate: message.number(11),
                    max_running_heart_rate: message.number(9),
                    max_cycling_heart_rate: message.number(10),
                    resting_heart_rate: message.number(8),
                })
            }
            7 => activity.zones_target = Some(settings(message, 3, 2, 1, None, 5, 7)),
            18 => activity.sessions.push(period(message, true)),
            19 => activity.laps.push(period(message, false)),
            20 => {
                if let Some(record) = record(message, &developer_fields, &mut activity) {
                    activity.records.push(record);
                }
            }
            21 => {
                // event: timer (0); event_type start (0), stop (1), stop_all (4).
                let (Some(event), Some(kind), Some(time)) =
                    (message.number(0), message.number(1), message.number(TIMESTAMP))
                else {
                    continue;
                };
                if event == 0.0 {
                    let timer = match kind as u8 {
                        0 => Timer::Start,
                        1 | 4 => Timer::Stop,
                        _ => continue,
                    };
                    activity.timers.push((fit_timestamp_ms(time), timer));
                }
            }
            78 => {
                activity.left_out.insert("hrv: beat-to-beat times are not read in this version".into());
            }
            128 => {
                activity.weather_temperature_c = message.number(1);
                activity.weather_humidity_pct = message.number(7).filter(|value| *value <= 100.0);
            }
            206 => {
                let (Some(index), Some(number), Some(base_type)) =
                    (message.number(0), message.number(1), message.number(2))
                else {
                    continue;
                };
                developer_fields.insert(
                    (index as u8, number as u8),
                    DeveloperField {
                        name: message.text(3).unwrap_or_default().to_string(),
                        base_type: base_type as u8,
                        scale: message.number(6).filter(|scale| *scale != 0.0).unwrap_or(1.0),
                        offset: message.number(7).unwrap_or(0.0),
                        native_message: message.number(14).map(|value| value as u16),
                        native_field: message.number(15).map(|value| value as u8),
                    },
                );
            }
            216 => {
                let reference_message = message.number(0).map(|value| value as u16);
                let reference_index = message.number(1).map(|value| value as usize);
                zones.push((reference_message, reference_index, settings(message, 15, 13, 11, Some(12), 10, 14)));
            }
            _ => {}
        }
    }
    for (reference_message, reference_index, settings) in zones {
        if reference_message == Some(18) {
            activity.session_zones.insert(reference_index.unwrap_or(0), settings);
        }
    }
    Ok(activity)
}

fn settings(
    message: &Message,
    power: u8,
    threshold_hr: u8,
    max_hr: u8,
    resting_hr: Option<u8>,
    hr_calc: u8,
    pwr_calc: u8,
) -> FitSettings {
    let positive = |value: Option<f64>| value.filter(|value| *value > 0.0);
    FitSettings {
        threshold_power: positive(message.number(power)),
        threshold_heart_rate: positive(message.number(threshold_hr)),
        max_heart_rate: positive(message.number(max_hr)),
        resting_heart_rate: resting_hr.and_then(|field| positive(message.number(field))),
        hr_calc_type: message.number(hr_calc).and_then(|value| match value as u8 {
            0 => Some("custom"),
            1 => Some("percent_max_hr"),
            2 => Some("percent_hrr"),
            3 => Some("percent_lthr"),
            _ => None,
        }),
        pwr_calc_type: message.number(pwr_calc).and_then(|value| match value as u8 {
            0 => Some("custom"),
            1 => Some("percent_ftp"),
            _ => None,
        }),
    }
}

/// One record message. Developer fields that declare the standard field they
/// stand for fill it when the standard field is absent (D323, rule 9).
fn record(
    message: &Message,
    developer_fields: &HashMap<(u8, u8), DeveloperField>,
    activity: &mut FitActivity,
) -> Option<FitRecord> {
    let time = message.number(TIMESTAMP)?;
    let mut standard: HashMap<u8, f64> = HashMap::new();
    for (number, value) in &message.fields {
        if let Some(value) = value.number() {
            standard.insert(*number, value);
        }
    }
    for value in &message.developer {
        let Some(field) = developer_fields.get(&(value.developer_index, value.number)) else {
            activity.left_out.insert("a developer field with no description".into());
            continue;
        };
        let native = match (field.native_message, field.native_field) {
            (Some(20), Some(native)) => Some(native),
            _ => None,
        };
        let Some(native) = native else {
            let name = if field.name.is_empty() { format!("field {}", value.number) } else { field.name.clone() };
            activity.left_out.insert(format!("developer field '{name}': it does not say which standard field it is"));
            continue;
        };
        let Some(number) = decode(&value.raw, field.base_type, value.little_endian).number() else { continue };
        if let std::collections::hash_map::Entry::Vacant(entry) = standard.entry(native) {
            // The developer value is in the developer field's own scale; turn
            // it into the standard field's stored form.
            let real = number / field.scale - field.offset;
            let (scale, offset) = record_scale(native);
            entry.insert((real + offset) * scale);
            activity.developer_fields.insert(field.name.clone());
        }
    }
    let get = |number: u8| standard.get(&number).copied();
    let scaled = |number: u8| {
        let (scale, offset) = record_scale(number);
        get(number).map(|value| value / scale - offset)
    };
    let cadence = match (get(4), get(52)) {
        (Some(whole), _) => Some(whole + get(53).map_or(0.0, |fraction| fraction / 128.0)),
        (None, Some(precise)) => Some(precise / 256.0),
        (None, None) => None,
    };
    if [39u8, 40, 41, 83, 84, 85, 30, 43, 44].iter().any(|number| get(*number).is_some()) {
        activity.left_out.insert("record: running and pedalling form readings are not read in this version".into());
    }
    if [9u8, 32, 10].iter().any(|number| get(*number).is_some()) {
        activity
            .left_out
            .insert("record: grade, vertical speed, and trainer resistance are not read in this version".into());
    }
    Some(FitRecord {
        at_ms: fit_timestamp_ms(time),
        latitude_deg: semicircles_to_degrees(get(0)),
        longitude_deg: semicircles_to_degrees(get(1)),
        heart_rate: get(3),
        power: get(7),
        cadence,
        speed: scaled(73).or_else(|| scaled(6)),
        distance: scaled(5),
        altitude: scaled(78).or_else(|| scaled(2)),
        temperature: get(13),
    })
}

/// The scale and offset of a record field (FIT profile).
fn record_scale(number: u8) -> (f64, f64) {
    match number {
        5 => (100.0, 0.0),
        6 | 73 => (1000.0, 0.0),
        2 | 78 => (5.0, 500.0),
        _ => (1.0, 0.0),
    }
}

/// A session (18) or lap (19) with its device totals (study section 1.7).
fn period(message: &Message, session: bool) -> FitPeriod {
    // (name, session field, lap field, scale, offset)
    const TOTALS: [(&str, u8, u8, f64, f64); 24] = [
        ("total_elapsed_time", 7, 7, 1000.0, 0.0),
        ("total_timer_time", 8, 8, 1000.0, 0.0),
        ("total_distance", 9, 9, 100.0, 0.0),
        ("total_calories", 11, 11, 1.0, 0.0),
        ("avg_heart_rate", 16, 15, 1.0, 0.0),
        ("max_heart_rate", 17, 16, 1.0, 0.0),
        ("min_heart_rate", 64, 63, 1.0, 0.0),
        ("avg_cadence", 18, 17, 1.0, 0.0),
        ("max_cadence", 19, 18, 1.0, 0.0),
        ("avg_fractional_cadence", 92, 80, 128.0, 0.0),
        ("max_fractional_cadence", 93, 81, 128.0, 0.0),
        ("avg_power", 20, 19, 1.0, 0.0),
        ("max_power", 21, 20, 1.0, 0.0),
        ("total_ascent", 22, 21, 1.0, 0.0),
        ("total_descent", 23, 22, 1.0, 0.0),
        ("total_work", 48, 41, 1.0, 0.0),
        ("total_moving_time", 59, 52, 1000.0, 0.0),
        ("avg_temperature", 57, 50, 1.0, 0.0),
        ("max_temperature", 58, 51, 1.0, 0.0),
        ("min_temperature", 150, 124, 1.0, 0.0),
        ("enhanced_avg_altitude", 126, 112, 5.0, 500.0),
        ("enhanced_min_altitude", 127, 113, 5.0, 500.0),
        ("enhanced_max_altitude", 128, 114, 5.0, 500.0),
        ("normalized_power", 34, 33, 1.0, 0.0),
    ];
    let mut totals: Totals = Vec::new();
    for (name, session_field, lap_field, scale, offset) in TOTALS {
        let field = if session { session_field } else { lap_field };
        if let Some(value) = message.scaled(field, scale, offset) {
            totals.push((name, value));
        }
    }
    let speed = |enhanced: u8, short: u8| message.scaled(enhanced, 1000.0, 0.0).or(message.scaled(short, 1000.0, 0.0));
    let (avg_speed, max_speed) =
        if session { (speed(124, 14), speed(125, 15)) } else { (speed(110, 13), speed(111, 14)) };
    if let Some(value) = avg_speed {
        totals.push(("avg_speed", value));
    }
    if let Some(value) = max_speed {
        totals.push(("max_speed", value));
    }
    if session {
        for (name, field, scale) in [("training_stress_score", 35, 10.0), ("intensity_factor", 36, 1000.0)] {
            if let Some(value) = message.scaled(field, scale, 0.0) {
                totals.push((name, value));
            }
        }
    }
    let mut labels = Vec::new();
    if session {
        if let Some(name) = message.text(110).filter(|name| !name.is_empty()) {
            labels.push(("sport_profile_name", name.to_string()));
        }
    } else {
        if let Some(intensity) = message.number(23).and_then(|value| lap_intensity(value as u8)) {
            labels.push(("intensity", intensity.to_string()));
        }
        if let Some(trigger) = message.number(24).and_then(|value| lap_trigger(value as u8)) {
            labels.push(("lap_trigger", trigger.to_string()));
        }
    }
    let (sport_field, sub_sport_field) = if session { (5, 6) } else { (25, 39) };
    FitPeriod {
        sport: message.number(sport_field).map(|value| value as u8),
        sub_sport: message.number(sub_sport_field).map(|value| value as u8),
        start_ms: message.number(2).map(fit_timestamp_ms),
        end_ms: message.number(TIMESTAMP).map(fit_timestamp_ms),
        elapsed_s: message.scaled(7, 1000.0, 0.0),
        totals,
        labels,
        threshold_power: if session { message.number(45).filter(|value| *value > 0.0) } else { None },
    }
}

fn lap_intensity(value: u8) -> Option<&'static str> {
    Some(match value {
        0 => "active",
        1 => "rest",
        2 => "warmup",
        3 => "cooldown",
        4 => "recovery",
        5 => "interval",
        _ => return None,
    })
}

fn lap_trigger(value: u8) -> Option<&'static str> {
    Some(match value {
        0 => "manual",
        1 => "time",
        2 => "distance",
        3 => "position_start",
        4 => "position_lap",
        5 => "position_waypoint",
        6 => "position_marked",
        7 => "session_end",
        8 => "fitness_equipment",
        _ => return None,
    })
}

/// The FIT profile's name for a sport number, for the workout's activity label.
pub fn sport_name(sport: u8) -> String {
    match sport {
        0 => "generic".into(),
        1 => "running".into(),
        2 => "cycling".into(),
        4 => "fitness_equipment".into(),
        5 => "swimming".into(),
        10 => "training".into(),
        11 => "walking".into(),
        12 => "cross_country_skiing".into(),
        15 => "rowing".into(),
        62 => "hiit".into(),
        other => format!("sport {other}"),
    }
}

/// The FIT profile's name for a sub-sport number.
pub fn sub_sport_name(sub_sport: u8) -> String {
    match sub_sport {
        0 => "generic".into(),
        1 => "treadmill".into(),
        2 => "street".into(),
        3 => "trail".into(),
        4 => "track".into(),
        5 => "spin".into(),
        6 => "indoor_cycling".into(),
        7 => "road".into(),
        8 => "mountain".into(),
        11 => "cyclocross".into(),
        13 => "track_cycling".into(),
        14 => "indoor_rowing".into(),
        15 => "elliptical".into(),
        16 => "stair_climbing".into(),
        17 => "lap_swimming".into(),
        18 => "open_water".into(),
        20 => "strength_training".into(),
        25 => "indoor_skiing".into(),
        27 => "indoor_walking".into(),
        30 => "casual_walking".into(),
        31 => "speed_walking".into(),
        42 => "skate_skiing".into(),
        45 => "indoor_running".into(),
        46 => "gravel_cycling".into(),
        48 => "commuting".into(),
        49 => "mixed_surface".into(),
        58 => "virtual_activity".into(),
        70 => "hiit".into(),
        73 => "amrap".into(),
        74 => "emom".into(),
        75 => "tabata".into(),
        other => format!("sub-sport {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(data: &[u8]) -> Vec<u8> {
        let mut bytes = vec![14, 0x10, 0, 0, 0, 0, 0, 0, b'.', b'F', b'I', b'T', 0, 0];
        bytes.extend_from_slice(data);
        let data_size = data.len() as u32;
        bytes[4..8].copy_from_slice(&data_size.to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes
    }

    #[test]
    fn reads_one_record_message() {
        let mut data = vec![0x40, 0, 0, 20, 0, 3, 253, 4, 0x86, 0, 4, 0x85, 3, 1, 2, 0x00];
        data.extend_from_slice(&1_000_000_000u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.push(120);
        let activity = read_activity(&file(&data)).unwrap();
        assert_eq!(activity.records.len(), 1);
        assert_eq!(activity.records[0].heart_rate, Some(120.0));
        assert_eq!(activity.records[0].latitude_deg, Some(0.0));
    }

    #[test]
    fn a_reserved_position_is_absent_and_a_big_endian_time_is_not_the_fit_epoch() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/exports/garmin/synthetic-position.fit");
        let activity = read_activity(&std::fs::read(path).unwrap()).unwrap();
        let records = &activity.records;
        assert_eq!(records.len(), 2);
        assert!(records[0].latitude_deg.is_none());
        assert!(records[0].longitude_deg.is_none());
        assert_eq!(records[0].heart_rate, Some(120.0));
        assert_eq!(crate::model::time::format_utc_millis(records[0].at_ms), "2026-08-09T15:00:00.000Z");
        assert_eq!(records[1].latitude_deg, Some(0.0));
        assert_eq!(records[1].longitude_deg, Some(0.0));
        assert!(records[1].heart_rate.is_none());
        assert_eq!(records[1].at_ms - records[0].at_ms, 10_000);
    }

    #[test]
    fn short_and_unreadable_files_are_refused_with_the_2_1_0_text() {
        assert_eq!(read_activity(b"short").unwrap_err(), "FIT file is too short");
        assert_eq!(
            read_activity(&[12, 0, 0, 0, 0, 0, 0, 0, b'X', b'F', b'I', b'T', 0, 0, 0, 0]).unwrap_err(),
            "FIT header is not readable"
        );
        assert_eq!(
            read_activity(&file(&[0x80, 0, 0, 0])).unwrap_err(),
            "a compressed FIT timestamp comes before any full timestamp"
        );
        assert_eq!(read_activity(&file(&[0x00])).unwrap_err(), "FIT data message has no definition");
    }

    #[test]
    fn every_base_type_and_its_reserved_value() {
        let le = true;
        assert_eq!(decode(&[0xff], 0x00, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(&[0x7f], 0x01, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(&[0x80], 0x01, le), FieldValue::Numbers(vec![Some(-128.0)]));
        assert_eq!(decode(&[0xff, 0x7f], 0x83, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(&[0x00, 0x80], 0x83, le), FieldValue::Numbers(vec![Some(-32768.0)]));
        assert_eq!(decode(&[0x01, 0x02], 0x84, false), FieldValue::Numbers(vec![Some(258.0)]));
        assert_eq!(decode(&2.5f32.to_le_bytes(), 0x88, le), FieldValue::Numbers(vec![Some(2.5)]));
        assert_eq!(decode(&[0xff; 4], 0x88, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(&(-1.25f64).to_le_bytes(), 0x89, le), FieldValue::Numbers(vec![Some(-1.25)]));
        assert_eq!(decode(&[0, 0], 0x8B, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(&(-5i64).to_le_bytes(), 0x8E, le), FieldValue::Numbers(vec![Some(-5.0)]));
        assert_eq!(decode(&i64::MAX.to_le_bytes(), 0x8E, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(&7u64.to_le_bytes(), 0x8F, le), FieldValue::Numbers(vec![Some(7.0)]));
        assert_eq!(decode(&0u64.to_le_bytes(), 0x90, le), FieldValue::Numbers(vec![None]));
        assert_eq!(decode(b"Ski erg\0\0", 0x07, le), FieldValue::Text("Ski erg".into()));
        // An array keeps a reserved element in its place.
        assert_eq!(
            decode(&[120, 0, 0xff, 0xff, 150, 0], 0x84, le),
            FieldValue::Numbers(vec![Some(120.0), None, Some(150.0)])
        );
    }
}
