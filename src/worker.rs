//! The thread that talks to the mouse. It is the only one that touches it: it takes jobs from the
//! interface, does them one at a time and sends each reply back as a message to the interface's
//! window.

use std::sync::mpsc::{Receiver, Sender, channel};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::device::{self, Active, Battery, Connection, Disconnected, Phantom, Search, Slot, Snapshot};

/// What the interface asks of the mouse.
#[derive(Clone, Copy, Debug)]
pub enum Job {
    /// Look for it again, whichever way it is connected now, and read what it has.
    Refresh,
    /// Read what it has, to open the menu.
    Menu,
    /// Go back to the profile used before the active one.
    Back(History),
    Activate(Slot),
    /// Only the battery, and only through the receiver: without the mouse already found, nothing.
    Battery,
}

impl Job {
    pub fn switches(self) -> bool {
        matches!(self, Job::Back(_) | Job::Activate(_))
    }
}

/// What comes back from a job.
#[derive(Debug)]
pub struct Reply {
    pub job: Job,
    pub outcome: Outcome,
}

#[derive(Debug)]
pub enum Outcome {
    /// No Phantom is connected (or it was disconnected).
    NotFound,
    /// It is connected, but it did not answer.
    NoAnswer,
    /// What was read, and the switch made before reading it, if there was one.
    Read {
        connection: Connection,
        snapshot: Snapshot,
        switch: Option<Switch>,
    },
    Battery(Battery),
}

#[derive(Clone, Copy, Debug)]
pub struct Switch {
    /// The profile that was active.
    pub from: Slot,
    /// Whether the one asked for is active now.
    pub done: bool,
}

/// The interface's end of the thread.
pub struct Worker {
    jobs: Sender<Job>,
}

impl Worker {
    /// Starts the thread; its replies reach `window` as message `message`, with a `Box<Reply>` in
    /// `lParam` (see `take_reply`).
    pub fn spawn(window: HWND, message: u32) -> Worker {
        let (jobs, receiver) = channel();
        let window = window as isize;
        std::thread::spawn(move || run(&receiver, window, message));
        Worker { jobs }
    }

    pub fn send(&self, job: Job) {
        // The thread lives as long as the program: a send cannot fail while there is a window.
        let _ = self.jobs.send(job);
    }
}

/// The `Reply` that came in the `lParam` of the replies message.
///
/// # Safety
/// `lparam` must be that of a message sent by this thread, and be taken only once.
pub unsafe fn take_reply(lparam: isize) -> Box<Reply> {
    // SAFETY: by contract, a `Box<Reply>` handed over with `Box::into_raw`.
    unsafe { Box::from_raw(lparam as *mut Reply) }
}

fn run(receiver: &Receiver<Job>, window: isize, message: u32) {
    let mut mouse: Option<Phantom> = None;
    for job in receiver {
        let outcome = match job {
            Job::Battery => battery(&mut mouse),
            Job::Refresh | Job::Menu | Job::Back(_) | Job::Activate(_) => Some(read(&mut mouse, job)),
        };
        let Some(outcome) = outcome else { continue };
        let reply = Box::into_raw(Box::new(Reply { job, outcome }));
        // SAFETY: the window lives while the program runs; if the message is not delivered, the
        // `Reply` is taken back here and dropped.
        if unsafe { PostMessageW(window as HWND, message, 0, reply as isize) } == 0 {
            // SAFETY: `reply` comes from `Box::into_raw` and nobody else received it.
            drop(unsafe { Box::from_raw(reply) });
        }
    }
}

/// The battery, through the receiver of a mouse already found; `None` when there is nothing to
/// tell.
fn battery(mouse: &mut Option<Phantom>) -> Option<Outcome> {
    let phantom = mouse.as_mut().filter(|m| m.connection() == Connection::Wireless)?;
    match phantom.battery() {
        Ok(battery) => battery.map(Outcome::Battery),
        Err(Disconnected) => {
            *mouse = None;
            Some(Outcome::NotFound)
        }
    }
}

/// Reaches the mouse, switches if `job` asks for it, then reads what the mouse has.
fn read(mouse: &mut Option<Phantom>, job: Job) -> Outcome {
    if matches!(job, Job::Refresh) {
        *mouse = None;
    }
    let (phantom, active) = match reach(mouse.take()) {
        Search::Found(phantom, active) => (mouse.insert(phantom), active),
        Search::Silent => return Outcome::NoAnswer,
        Search::Absent => return Outcome::NotFound,
    };
    match switch_and_read(phantom, active, job) {
        Ok(outcome) => outcome,
        Err(Disconnected) => {
            *mouse = None;
            Outcome::NotFound
        }
    }
}

/// The mouse with its active profile, through the connection in use or, when it no longer
/// answers (the cable was plugged in or out), another. Nothing has been written yet, so trying
/// again never switches twice.
fn reach(mouse: Option<Phantom>) -> Search {
    let Some(mut phantom) = mouse else { return Phantom::find(None) };
    match phantom.active() {
        Ok(Some(active)) => Search::Found(phantom, active),
        Ok(None) => Phantom::find(Some(&phantom)),
        Err(Disconnected) => Phantom::find(None),
    }
}

fn switch_and_read(phantom: &mut Phantom, active: Active, job: Job) -> device::Result<Outcome> {
    let from = active.slot;
    let (active, switch) = match target(job, from) {
        Some(slot) => {
            phantom.activate(slot)?;
            let Some(now) = phantom.active()? else { return Ok(Outcome::NoAnswer) };
            (now, Some(Switch { from, done: now.slot == slot }))
        }
        None => (active, None),
    };
    Ok(Outcome::Read { connection: phantom.connection(), snapshot: phantom.snapshot(active)?, switch })
}

/// The profile `job` switches to from `active`; none when it is already active: the mouse is not
/// written what it already has.
fn target(job: Job, active: Slot) -> Option<Slot> {
    match job {
        Job::Activate(slot) => Some(slot).filter(|slot| *slot != active),
        Job::Back(history) => Some(history.back_from(active)),
        Job::Refresh | Job::Menu | Job::Battery => None,
    }
}

/// The profiles used, for the click to go back to the one before.
#[derive(Clone, Copy, Default, Debug)]
pub struct History {
    /// The last one known to be active; it stays while the mouse does not answer.
    last: Option<Slot>,
    /// The one used before it.
    previous: Option<Slot>,
}

impl History {
    /// `active` is active now, whoever switched to it: this app, ATK HUB or the mouse itself.
    pub fn saw(&mut self, active: Slot) {
        if self.last != Some(active) {
            self.previous = self.last;
            self.last = Some(active);
        }
    }

    /// Where the click goes from `active`: the one used before, or the 1 or the 2 while there is
    /// none.
    pub fn back_from(mut self, active: Slot) -> Slot {
        self.saw(active);
        let [first, second, ..] = Slot::ALL;
        self.previous.unwrap_or(if active == first { second } else { first })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(number: u8) -> Slot {
        Slot::ALL[usize::from(number - 1)]
    }

    /// The history of having seen these profiles, in order.
    fn used(numbers: &[u8]) -> History {
        let mut history = History::default();
        numbers.iter().for_each(|number| history.saw(slot(*number)));
        history
    }

    #[test]
    fn only_a_switch_to_another_profile_writes() {
        assert_eq!(target(Job::Activate(slot(2)), slot(1)), Some(slot(2)));
        assert_eq!(target(Job::Activate(slot(2)), slot(2)), None);
        assert_eq!(target(Job::Back(used(&[4, 3])), slot(3)), Some(slot(4)));
        assert_eq!(target(Job::Refresh, slot(1)), None);
        assert_eq!(target(Job::Menu, slot(1)), None);
    }

    #[test]
    fn the_click_goes_back_to_the_one_used_before() {
        assert_eq!(used(&[1, 2]).back_from(slot(2)), slot(1));
        assert_eq!(used(&[3, 1]).back_from(slot(1)), slot(3));
        assert_eq!(used(&[3, 4, 4]).back_from(slot(4)), slot(3));
        // Contact was lost with the 4 active, and a click went to the 3: the next one goes back.
        assert_eq!(used(&[3, 4, 4, 3]).back_from(slot(3)), slot(4));
        // ATK HUB switched from the 4 to the 1, and the app had not seen it.
        assert_eq!(used(&[3, 4]).back_from(slot(1)), slot(4));
    }

    #[test]
    fn without_one_before_it_alternates_the_first_two() {
        assert_eq!(History::default().back_from(slot(1)), slot(2));
        assert_eq!(History::default().back_from(slot(2)), slot(1));
        assert_eq!(History::default().back_from(slot(4)), slot(1));
        assert_eq!(used(&[2]).back_from(slot(2)), slot(1));
    }
}
