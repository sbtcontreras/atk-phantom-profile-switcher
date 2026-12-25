//! The protocol of the ATK Phantom Ultimate (BITMOUSE firmware), as ATK HUB uses it: how each
//! request is built and how its answer is read. No I/O, so it is tested with real answers, but for
//! commands 37 and 190, taken from ATK HUB's code.
//!
//! Each request is report 8, 63 bytes long:
//!
//! ```text
//! [checksum] [0x72] [parameter length] [sequence] [route] [command] [length] [data…]
//! ```
//!
//! The checksum is the sum of bytes 1 to 62. The route is 0 for the wired mouse and 1 for the
//! mouse through its receiver: with 0, the receiver answers for itself, all zeros. The answer
//! (without the report number) repeats the command in byte 4 and carries its data from byte 6;
//! the receiver first sends a wait notice (`72 02 …`) that does not repeat it. Byte 1 says how it
//! went: `ff` is a refusal, and its data means nothing.

use super::Connection;

pub const REPORT_ID: u8 = 8;
pub const PACKET_LEN: usize = 63;

const HEADER: u8 = 0x72;
/// Where an answer's data starts.
const DATA: usize = 6;
/// What byte 1 of an answer says when the mouse refuses the request.
const REFUSED: u8 = 0xFF;

/// Where the DPI table is in the active profile's memory: the active level, a byte this app does
/// not read (8 on the tested mouse) and, per level, 8 bytes (16-bit horizontal and vertical DPI,
/// and its color).
pub const DPI_TABLE: u16 = 1;
/// Where the active profile's sensor mode ("Sensor Sampling Rate" in ATK HUB) is.
pub const SENSOR_MODE: u16 = 74;
/// Bit of the mouse's features: its MAX mode can be 13K or 20K (firmware 1.1.8), and then the
/// sensor mode is read with `Request::Performance`, not at `SENSOR_MODE`.
pub const FEATURE_FPS_13K: u8 = 8;
/// Bit of the mouse's features: it has ApexShark Sync (firmware 1.1.9), which `Request::Sync` reads.
pub const FEATURE_SYNC: u8 = 128;

/// One of the mouse's 4 profiles: 1 to 4, as in ATK HUB (0 to 3 in the mouse).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot(u8);

impl Slot {
    pub const ALL: [Slot; 4] = [Slot(1), Slot(2), Slot(3), Slot(4)];

    pub fn new(number: u8) -> Option<Slot> {
        Slot::from_index(number.checked_sub(1)?)
    }

    fn from_index(index: u8) -> Option<Slot> {
        Slot::ALL.get(usize::from(index)).copied()
    }

    pub fn number(self) -> u8 {
        self.0
    }

    pub fn index(self) -> usize {
        usize::from(self.0 - 1)
    }
}

/// What the mouse can be asked. Everything is a read, but `Activate`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    /// The active profile and its polling rate.
    Active,
    Activate(Slot),
    Battery,
    Charging,
    Features,
    /// The sensor mode of a mouse with `FEATURE_FPS_13K`.
    Performance,
    /// Whether ApexShark Sync is on, in a mouse with `FEATURE_SYNC`.
    Sync,
    /// Up to 10 bytes of the active profile's memory.
    Memory {
        address: u16,
        len: u8,
    },
}

impl Request {
    fn command(self) -> u8 {
        match self {
            Request::Battery => 7,
            Request::Active => 9,
            Request::Activate(_) => 10,
            Request::Charging => 15,
            Request::Memory { .. } => 23,
            Request::Performance => 37,
            Request::Features => 177,
            Request::Sync => 190,
        }
    }

    /// Parameter length, command length and data, as ATK HUB builds them.
    fn parameters(self) -> (u8, u8, Vec<u8>) {
        match self {
            Request::Active => (20, 18, vec![]),
            Request::Activate(slot) => (3, 1, vec![slot.0 - 1]),
            Request::Battery | Request::Charging => (2, 1, vec![]),
            Request::Features => (3, 1, vec![]),
            // These two commands also write: the first byte of their data is 0 to read, 1 to write.
            Request::Performance => (5, 3, vec![0]),
            Request::Sync => (3, 1, vec![0]),
            Request::Memory { address, len } => {
                let [low, high] = address.to_le_bytes();
                (10, 13, vec![low, high, len])
            }
        }
    }

    /// The request, without the report number.
    pub fn packet(self, connection: Connection) -> [u8; PACKET_LEN] {
        let (param_len, cmd_len, data) = self.parameters();
        let mut p = [0u8; PACKET_LEN];
        p[1] = HEADER;
        p[2] = param_len;
        p[4] = match connection {
            Connection::Wired => 0,
            Connection::Wireless => 1,
        };
        p[5] = self.command();
        p[6] = cmd_len;
        p[7..7 + data.len()].copy_from_slice(&data);
        p[0] = p[1..].iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
        p
    }

    /// The data of `report` (without the report number) if it answers this request; none of it if
    /// the mouse refused.
    pub fn answer(self, report: &[u8]) -> Option<&[u8]> {
        if report.len() <= DATA || report[4] != self.command() {
            return None;
        }
        if report[1] == REFUSED {
            return Some(&[]);
        }
        let data = &report[DATA..];
        // A read of memory repeats where it read: a late answer to another one is not this one's.
        let (.., asked) = self.parameters();
        let mine = !matches!(self, Request::Memory { .. }) || data.starts_with(&asked);
        mine.then_some(data)
    }
}

/// The active profile and its polling rate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Active {
    pub slot: Slot,
    pub polling_hz: Option<u32>,
}

/// The active profile, from the answer to `Request::Active`.
pub fn active(data: &[u8]) -> Option<Active> {
    let slot = Slot::from_index(*data.first()?)?;
    let polling_hz = data.get(2).and_then(|code| match code {
        0 => Some(1000),
        1 => Some(500),
        2 => Some(250),
        3 => Some(125),
        4 => Some(8000),
        5 => Some(4000),
        6 => Some(2000),
        _ => None,
    });
    Some(Active { slot, polling_hz })
}

/// The bytes read from memory, from the answer to `Request::Memory`.
pub fn memory(data: &[u8], len: u8) -> Option<&[u8]> {
    data.get(3..3 + usize::from(len))
}

/// Where, in the DPI table, the DPI of level `level` is.
pub fn dpi_entry(level: u8) -> u16 {
    DPI_TABLE + 2 + 8 * u16::from(level)
}

/// Horizontal and vertical DPI from the first 4 bytes of a level of the table.
pub fn dpi(entry: &[u8]) -> Option<(u16, u16)> {
    match entry {
        [x0, x1, y0, y1, ..] => Some((u16::from_le_bytes([*x0, *x1]), u16::from_le_bytes([*y0, *y1]))),
        _ => None,
    }
}

/// The sensor mode, as ATK HUB names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sensor {
    /// "Basic Mode": low power.
    Basic,
    /// "ATK ApexShark Competitive Firmware".
    Competitive,
    /// "ATK ApexShark Competitive Firmware MAX".
    Max,
    /// The MAX mode at 13,000 readings per second.
    Max13K,
    /// The MAX mode at 20,000 readings per second.
    Max20K,
    /// "ApexShark Sync", which takes the place of the others while it is on.
    Sync,
}

/// The sensor mode stored at `SENSOR_MODE`.
pub fn sensor(mode: u8) -> Option<Sensor> {
    match mode {
        0 => Some(Sensor::Basic),
        4 => Some(Sensor::Competitive),
        5 => Some(Sensor::Max),
        _ => None,
    }
}

/// The sensor mode, from the answer to `Request::Performance`.
pub fn performance(data: &[u8]) -> Option<Sensor> {
    match data {
        [_, 0, ..] => Some(Sensor::Basic),
        [_, 1, ..] => Some(Sensor::Competitive),
        [_, 2, 0, ..] => Some(Sensor::Max13K),
        [_, 2, ..] => Some(Sensor::Max20K),
        _ => None,
    }
}

/// Whether ApexShark Sync is on, from the answer to `Request::Sync`.
pub fn sync(data: &[u8]) -> bool {
    matches!(data, [_, on, ..] if *on != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes captured with hub.atk.pro, as hexadecimal text, filled with zeros to a report's length.
    fn captured(hex: &str) -> Vec<u8> {
        let mut bytes: Vec<u8> =
            hex.split_whitespace().filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
        bytes.resize(PACKET_LEN, 0);
        bytes
    }

    #[test]
    fn packets_are_the_ones_the_mouse_answered() {
        let wired = Request::Active.packet(Connection::Wired);
        assert_eq!(&wired[..8], &[0xA1, 0x72, 20, 0, 0, 9, 18, 0]);
        let receiver = Request::Active.packet(Connection::Wireless);
        assert_eq!(&receiver[..8], &[0xA2, 0x72, 20, 0, 1, 9, 18, 0]);
        assert!(receiver[8..].iter().all(|b| *b == 0));
    }

    #[test]
    fn activating_carries_the_slot_index() {
        let p = Request::Activate(Slot(2)).packet(Connection::Wireless);
        assert_eq!(&p[..8], &[0x82, 0x72, 3, 0, 1, 10, 1, 1]);
    }

    #[test]
    fn reads_the_active_profile_and_its_polling_rate() {
        let first = captured("72 00 14 00 09 12 00 00 00 01 00 05 00 00 00 3c 00 01");
        let second = captured("72 00 14 00 09 12 01 00 05 01 00 05 00 00 00 3c 00 01");
        let data = |r| Request::Active.answer(r).and_then(active);
        assert_eq!(data(&first), Some(Active { slot: Slot(1), polling_hz: Some(1000) }));
        assert_eq!(data(&second), Some(Active { slot: Slot(2), polling_hz: Some(4000) }));
    }

    #[test]
    fn skips_the_receivers_wait_notice() {
        assert_eq!(Request::Active.answer(&captured("72 02 00 00 00 00")), None);
    }

    #[test]
    fn reads_the_battery() {
        let level = captured("72 00 03 00 07 01 5a");
        let charging = captured("72 00 03 00 0f 01 00");
        assert_eq!(Request::Battery.answer(&level).map(|d| d[0]), Some(90));
        assert_eq!(Request::Charging.answer(&charging).map(|d| d[0]), Some(0));
        assert_eq!(Request::Battery.answer(&charging), None);
    }

    #[test]
    fn reads_the_dpi_of_the_active_level() {
        // The DPI table read from the user's mouse: level 0 active, 1600 × 1600.
        let table = captured("00 08 40 06 40 06 ff 00 00 00 00 00 00 00 ff 00");
        let entry = usize::from(dpi_entry(table[0]) - DPI_TABLE);
        assert_eq!(dpi(&table[entry..]), Some((1600, 1600)));
    }

    #[test]
    fn reads_memory_after_its_address_and_length() {
        let answer = captured("72 00 0a 00 17 0d 4a 00 01 04");
        let data = Request::Memory { address: SENSOR_MODE, len: 1 }.answer(&answer);
        assert_eq!(data.and_then(|d| memory(d, 1)), Some(&[4u8][..]));
    }

    #[test]
    fn a_late_answer_about_another_address_is_not_taken() {
        let level = captured("72 00 0a 00 17 0d 01 00 01 00");
        assert_eq!(Request::Memory { address: SENSOR_MODE, len: 1 }.answer(&level), None);
        assert!(Request::Memory { address: DPI_TABLE, len: 1 }.answer(&level).is_some());
    }

    #[test]
    fn a_refusal_carries_no_data() {
        let refused = captured("72 ff 14 00 09 12 01 00 05");
        assert_eq!(Request::Active.answer(&refused), Some(&[][..]));
        assert_eq!(active(&[]), None);
    }

    /// As ATK HUB 3.2.38 builds and reads them: not captured from a mouse.
    #[test]
    fn reads_the_modes_of_firmware_1_1_8_and_later_without_writing() {
        let mode = Request::Performance.packet(Connection::Wired);
        assert_eq!(&mode[1..9], &[0x72, 5, 0, 0, 37, 3, 0, 0]);
        let on = Request::Sync.packet(Connection::Wireless);
        assert_eq!(&on[1..9], &[0x72, 3, 0, 1, 190, 1, 0, 0]);

        let performance = |hex| Request::Performance.answer(&captured(hex)).and_then(performance);
        assert_eq!(performance("72 00 05 00 25 03 00 00 00"), Some(Sensor::Basic));
        assert_eq!(performance("72 00 05 00 25 03 00 01 00"), Some(Sensor::Competitive));
        assert_eq!(performance("72 00 05 00 25 03 00 02 00"), Some(Sensor::Max13K));
        assert_eq!(performance("72 00 05 00 25 03 00 02 01"), Some(Sensor::Max20K));
        assert_eq!(performance("72 ff 05 00 25 03 00 02 01"), None);

        let sync = |hex| Request::Sync.answer(&captured(hex)).map(sync);
        assert_eq!(sync("72 00 03 00 be 03 00 01"), Some(true));
        assert_eq!(sync("72 00 03 00 be 03 00 00"), Some(false));
        assert_eq!(sync("72 ff 03 00 be 03 00 01"), Some(false));
    }

    #[test]
    fn names_the_sensor_modes_atk_hub_has() {
        assert_eq!(sensor(0), Some(Sensor::Basic));
        assert_eq!(sensor(4), Some(Sensor::Competitive));
        assert_eq!(sensor(5), Some(Sensor::Max));
        assert_eq!(sensor(1), None);
    }

    #[test]
    fn slots_are_one_to_four() {
        assert_eq!(Slot::new(0), None);
        assert_eq!(Slot::new(5), None);
        assert_eq!(Slot::from_index(3), Some(Slot(4)));
        assert_eq!(Slot::from_index(255), None);
    }
}
