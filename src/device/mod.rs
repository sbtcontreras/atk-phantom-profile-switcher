//! The ATK Phantom Ultimate: finding it, reading what it has and switching profiles. All it is
//! asked is a read, but `Phantom::activate`.

mod hid;
mod protocol;

use std::time::Duration;

pub use protocol::{Active, Sensor, Slot};
use protocol::{FEATURE_FPS_13K, FEATURE_SYNC, REPORT_ID, Request};

/// Vendors of ATK's interfaces.
const VENDORS: [u16; 2] = [0x373B, 0x3554];
/// The command interface of BITMOUSE mice: usage page and usage.
const INTERFACE: (u16, u16) = (0xFF05, 1);
/// The wired Phantom; any other product with that interface is a receiver.
const WIRED: [u16; 3] = [0x12CE, 0x1312, 0x137E];
/// How long an answer is waited for (the receiver takes longer than the cable).
const ANSWER_WAIT: Duration = Duration::from_millis(1500);

/// The mouse's connection stopped answering: it was unplugged or its receiver went away.
#[derive(Debug)]
pub struct Disconnected;

pub type Result<T> = std::result::Result<T, Disconnected>;

/// How the mouse is reached: by its cable, or through its receiver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Connection {
    Wired,
    Wireless,
}

impl Connection {
    fn of(product: u16) -> Connection {
        if WIRED.contains(&product) { Connection::Wired } else { Connection::Wireless }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// What a profile has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Profile {
    pub polling_hz: Option<u32>,
    /// Horizontal and vertical DPI of the active level.
    pub dpi: Option<(u16, u16)>,
    pub sensor: Option<Sensor>,
}

/// What is read from the mouse at one moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Snapshot {
    pub slot: Slot,
    pub profile: Profile,
    pub battery: Option<Battery>,
}

pub struct Phantom {
    /// The interface it is reached through.
    path: Vec<u16>,
    link: hid::Link,
    connection: Connection,
    /// The mouse's features, asked once per connection.
    features: Option<u8>,
}

/// What looking for the mouse found.
pub enum Search {
    Found(Phantom, Active),
    /// The mouse or its receiver is connected, but the mouse does not answer.
    Silent,
    /// Neither is connected.
    Absent,
}

impl Phantom {
    /// The first ATK interface that answers which profile is active, the cable's before a
    /// receiver's. `silent` just did not answer: it is not waited for again.
    pub fn find(silent: Option<&Phantom>) -> Search {
        let mut interfaces = hid::interfaces();
        interfaces.retain(|i| {
            VENDORS.contains(&i.vendor)
                && (i.usage_page, i.usage) == INTERFACE
                && i.output_len > protocol::PACKET_LEN
        });
        interfaces.sort_by_key(|i| Connection::of(i.product) == Connection::Wireless);
        let mut search = Search::Absent;
        for interface in interfaces {
            if silent.is_some_and(|phantom| phantom.path == interface.path) {
                search = Search::Silent;
                continue;
            }
            let Some(link) = hid::Link::open(&interface) else { continue };
            let connection = Connection::of(interface.product);
            let mut phantom = Phantom { path: interface.path, link, connection, features: None };
            match phantom.active() {
                Ok(Some(active)) => return Search::Found(phantom, active),
                Ok(None) => search = Search::Silent,
                Err(Disconnected) => {}
            }
        }
        search
    }

    pub fn connection(&self) -> Connection {
        self.connection
    }

    /// The active profile, or `None` if the mouse did not answer.
    pub fn active(&mut self) -> Result<Option<Active>> {
        Ok(self.ask(Request::Active)?.and_then(|data| protocol::active(&data)))
    }

    /// Activates `slot`. Whether it did is known by reading the active profile again: the answer
    /// may be lost.
    pub fn activate(&mut self, slot: Slot) -> Result<()> {
        self.ask(Request::Activate(slot))?;
        Ok(())
    }

    /// What the active profile, just read, has, and the battery.
    pub fn snapshot(&mut self, active: Active) -> Result<Snapshot> {
        let profile = Profile { polling_hz: active.polling_hz, dpi: self.dpi()?, sensor: self.sensor()? };
        Ok(Snapshot { slot: active.slot, profile, battery: self.battery()? })
    }

    /// The battery, or `None` if the mouse did not answer.
    pub fn battery(&mut self) -> Result<Option<Battery>> {
        let Some(percent) = self.ask(Request::Battery)?.and_then(|data| data.first().copied()) else {
            return Ok(None);
        };
        let charging = self.ask(Request::Charging)?.is_some_and(|data| data.first() == Some(&1));
        Ok(Some(Battery { percent, charging }))
    }

    /// The DPI of the active level: the level in the table, then only its entry.
    fn dpi(&mut self) -> Result<Option<(u16, u16)>> {
        let Some(level) = self.read_memory(protocol::DPI_TABLE, 1)? else { return Ok(None) };
        Ok(self.read_memory(protocol::dpi_entry(level[0]), 4)?.and_then(|entry| protocol::dpi(&entry)))
    }

    /// The sensor mode, asked where this mouse's firmware keeps it.
    fn sensor(&mut self) -> Result<Option<Sensor>> {
        if self.features.is_none() {
            self.features = self.ask(Request::Features)?.and_then(|data| data.first().copied());
        }
        let Some(features) = self.features else { return Ok(None) };
        if features & FEATURE_SYNC != 0 && self.ask(Request::Sync)?.is_some_and(|data| protocol::sync(&data))
        {
            return Ok(Some(Sensor::Sync));
        }
        if features & FEATURE_FPS_13K != 0 {
            return Ok(self.ask(Request::Performance)?.and_then(|data| protocol::performance(&data)));
        }
        Ok(self.read_memory(protocol::SENSOR_MODE, 1)?.and_then(|mode| protocol::sensor(mode[0])))
    }

    fn read_memory(&mut self, address: u16, len: u8) -> Result<Option<Vec<u8>>> {
        let data = self.ask(Request::Memory { address, len })?;
        Ok(data.and_then(|data| protocol::memory(&data, len).map(<[u8]>::to_vec)))
    }

    /// Makes a request and returns its answer's data.
    fn ask(&mut self, request: Request) -> Result<Option<Vec<u8>>> {
        let packet = request.packet(self.connection);
        self.link
            .exchange(REPORT_ID, &packet, ANSWER_WAIT, |report| request.answer(report).map(<[u8]>::to_vec))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_cable_from_a_receiver() {
        // Every "ATK PHANTOM ULTIMATE" of ATK HUB 3.2.38, then two of its receivers.
        for product in [4814, 4882, 4990] {
            assert_eq!(Connection::of(product), Connection::Wired);
        }
        for product in [4437, 4842] {
            assert_eq!(Connection::of(product), Connection::Wireless);
        }
    }
}
