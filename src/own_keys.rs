//! Tells the user's input from the keys that this server sends to switch
//! windows on GNOME, so that a switch stops when the user types. GNOME reports
//! only the time since any input.

use crate::remote_desktop::KeyPace;
use std::{
    future::Future,
    pin::Pin,
    sync::Weak,
    time::{Duration, Instant},
};
use zbus::Connection;

/// The user is done when nothing was touched for this long.
const QUIET: Duration = Duration::from_millis(1000);
const LONGEST_WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);
const READ_TIMEOUT: Duration = Duration::from_millis(500);

async fn idle_time(connection: &Connection) -> Option<Duration> {
    let read = async {
        let reply = connection
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "GetIdletime",
                &(),
            )
            .await
            .ok()?;
        reply.body().deserialize::<u64>().ok()
    };
    let millis = tokio::time::timeout(READ_TIMEOUT, read).await.ok()??;
    Some(Duration::from_millis(millis))
}

// Each ends in what to do next: the caller adds which window is active.
const IN_USE: &str = "the user is using the mouse or keyboard, so try again when they stop";
const UNKNOWN: &str = "GNOME did not say whether the user is using the mouse or keyboard, so it may be busy: try again in a few seconds";
const SLOW: &str =
    "GNOME takes too long to handle keys, so it may be busy: try again in a few seconds";

/// Waits until nothing was touched for a moment, since the keys would do harm
/// mixed with the user's. This server's own last input counts too: GNOME does
/// not say whose it was.
pub(crate) async fn quiet() -> anyhow::Result<()> {
    let Ok(connection) = Connection::session().await else {
        anyhow::bail!("No keys were sent to switch windows: {UNKNOWN}.");
    };
    let started = Instant::now();
    loop {
        let reason = match idle_time(&connection).await {
            Some(idle) if idle >= QUIET => return Ok(()),
            Some(_) => IN_USE,
            None => UNKNOWN,
        };
        if started.elapsed() >= LONGEST_WAIT {
            anyhow::bail!("No keys were sent to switch windows: {reason}.");
        }
        tokio::time::sleep(POLL).await;
    }
}

/// When the last input came, as exact as the time the question took allows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct InputTime {
    earliest: Instant,
    latest: Instant,
}

/// GNOME reports whole milliseconds.
const ROUNDING: Duration = Duration::from_millis(2);

impl InputTime {
    fn new(asked: Instant, answered: Instant, idle: Duration) -> Option<Self> {
        Some(Self {
            earliest: asked.checked_sub(idle)?,
            latest: answered.checked_sub(idle)?,
        })
    }

    fn is_after(self, other: Self) -> bool {
        self.earliest > other.latest + ROUNDING
    }
}

async fn last_input(connection: &Connection) -> Option<InputTime> {
    let asked = Instant::now();
    let idle = idle_time(connection).await?;
    InputTime::new(asked, Instant::now(), idle)
}

/// How long GNOME may take to handle a key before the switch is given up. A
/// loaded machine took 130 ms to open the switcher.
const HANDLED_TIMEOUT: Duration = Duration::from_millis(1500);
const HANDLED_POLL: Duration = Duration::from_millis(1);
/// Between two keys, so that their times can be told apart.
const KEY_GAP: Duration = Duration::from_millis(4);
/// How long after Alt the input method may send it back. The longest seen was
/// 149 ms, at a load average of 28.
const COMES_BACK: Duration = Duration::from_millis(200);
/// How long a tapped key stays down, with room to spare.
const KEY_HELD: Duration = Duration::from_millis(150);
/// Often enough to see a key go down and up as two inputs.
const WATCH_POLL: Duration = Duration::from_millis(10);

type Read = Box<dyn FnMut() -> Pin<Box<dyn Future<Output = Option<InputTime>> + Send>> + Send>;

/// Follows the keys that this server sends one at a time, so that every other
/// input is the user's. GNOME says when it handled the last input, not when it
/// was sent: with two keys on the way, the first could pass for the second.
///
/// In a text field the input method gets Alt and sends it back, and GNOME
/// counts that as one more input. So the first other input soon after Alt says
/// nothing, but the next does: a user's key makes two, down and up.
pub(crate) struct OwnKeys {
    read: Read,
    /// When GNOME handled the last of them, or why there must be no other.
    last: Result<InputTime, String>,
    /// The next key is the Alt of a chord.
    starts_chord: bool,
    /// Until when that Alt may come back, when it has not yet.
    comes_back_until: Option<Instant>,
    /// When input came that could be that Alt or the user's.
    doubtful_since: Option<Instant>,
}

impl OwnKeys {
    /// For keys sent from now on.
    pub(crate) async fn new() -> Self {
        let connection = Connection::session().await.ok();
        let mut read: Read = Box::new(move || {
            let connection = connection.clone();
            Box::pin(async move { last_input(&connection?).await })
        });
        let last = read().await.ok_or_else(|| UNKNOWN.to_string());
        Self {
            read,
            last,
            starts_chord: false,
            comes_back_until: None,
            doubtful_since: None,
        }
    }

    pub(crate) fn start_chord(&mut self) {
        self.starts_chord = true;
    }

    /// Why no other key must be sent.
    pub(crate) async fn refusal(&mut self) -> Option<String> {
        loop {
            if !self.look().await {
                return Some(UNKNOWN.to_string());
            }
            // A key of the user that went down comes up before the next chord.
            let waited = |since: &Instant| since.elapsed() >= KEY_HELD;
            if self.last.is_err() || self.doubtful_since.as_ref().is_none_or(waited) {
                self.doubtful_since = None;
                return self.last.clone().err();
            }
            tokio::time::sleep(WATCH_POLL).await;
        }
    }

    /// Looks for input between the chords for as long as someone else holds
    /// `keys`.
    pub(crate) async fn watch(keys: Weak<tokio::sync::Mutex<Self>>) {
        while let Some(keys) = keys.upgrade() {
            keys.lock().await.look().await;
            drop(keys);
            tokio::time::sleep(WATCH_POLL).await;
        }
    }

    /// Takes note of newer input. False when GNOME does not answer.
    async fn look(&mut self) -> bool {
        let Some(now) = (self.read)().await else {
            return false;
        };
        if self.last.as_ref().is_ok_and(|last| now.is_after(*last)) {
            let came_back = self
                .comes_back_until
                .take()
                .is_some_and(|until| now.earliest <= until);
            self.doubtful_since = came_back.then(Instant::now);
            self.last = came_back.then_some(now).ok_or_else(|| IN_USE.to_string());
        }
        true
    }

    async fn follow(&mut self) -> Result<InputTime, String> {
        let before = self.last.clone()?;
        let started = Instant::now();
        loop {
            if let Some(now) = (self.read)().await.filter(|now| now.is_after(before)) {
                return Ok(now);
            }
            if started.elapsed() >= HANDLED_TIMEOUT {
                return Err(SLOW.to_string());
            }
            tokio::time::sleep(HANDLED_POLL).await;
        }
    }
}

impl KeyPace for OwnKeys {
    async fn handled(&mut self) -> bool {
        self.last = self.follow().await;
        if let Ok(alt) = self.last {
            if std::mem::take(&mut self.starts_chord) {
                self.comes_back_until = Some(alt.latest + COMES_BACK);
            }
        }
        // Twice, since the first can be the Alt that came back.
        for _ in 0..2 {
            tokio::time::sleep(KEY_GAP).await;
            self.look().await;
        }
        self.last.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_is_newer_only_when_a_slow_answer_cannot_explain_it() {
        let ms = Duration::from_millis;
        let start = Instant::now() + ms(10_000);
        let input = |asked, answered, idle| {
            InputTime::new(start + ms(asked), start + ms(answered), ms(idle)).unwrap()
        };
        // The same key at 100, read fast and then through a busy compositor.
        let own = input(120, 121, 20);
        assert!(!input(300, 480, 380).is_after(own));
        assert!(!input(300, 301, 200).is_after(own));
        // Another key at 250.
        assert!(input(300, 301, 50).is_after(own));
        assert!(input(251, 254, 2).is_after(own));
    }

    /// Answers with these handling times in ms, and then with the last one.
    fn own_keys(before: u64, answers: &[(u64, u64)]) -> OwnKeys {
        let start = Instant::now();
        let input = move |(at, took): (u64, u64)| InputTime {
            earliest: start + Duration::from_millis(at),
            latest: start + Duration::from_millis(at + took),
        };
        let mut answers = answers.to_vec();
        OwnKeys {
            read: Box::new(move || {
                let next = if answers.len() > 1 {
                    answers.remove(0)
                } else {
                    answers[0]
                };
                Box::pin(async move { Some(input(next)) })
            }),
            last: Ok(input((before, 1))),
            starts_chord: true,
            comes_back_until: None,
            doubtful_since: None,
        }
    }

    #[tokio::test]
    async fn a_key_is_handled_only_when_gnome_reports_newer_input() {
        // The input before it, read again, once through a slow answer.
        let mut keys = own_keys(100, &[(100, 1), (60, 90), (120, 1)]);
        assert!(keys.handled().await);
        let last = keys.last.unwrap();
        assert_eq!(last.latest - last.earliest, Duration::from_millis(1));
    }

    #[tokio::test]
    async fn input_beside_the_key_just_sent_is_the_users() {
        let mut keys = own_keys(100, &[(120, 1), (126, 1), (132, 1)]);
        assert!(!keys.handled().await);
        assert!(!keys.handled().await, "and it stays so");
        assert_eq!(keys.last.unwrap_err(), IN_USE);
    }

    #[tokio::test]
    async fn the_input_method_may_send_back_the_alt_of_a_chord() {
        let mut keys = own_keys(100, &[(120, 1), (126, 1)]);
        assert!(keys.handled().await);
        assert_eq!(keys.refusal().await, None);
        assert!(!keys.handled().await, "it does not pass for the next key");
        assert_eq!(keys.last.unwrap_err(), SLOW);
    }

    #[tokio::test]
    async fn a_key_of_the_user_between_two_chords_stops_the_switch() {
        // Down at 200, which could be Alt that comes back, and up at 260.
        let mut keys = own_keys(100, &[(120, 1), (120, 1), (120, 1), (200, 1), (260, 1)]);
        assert!(keys.handled().await);
        assert_eq!(keys.refusal().await.as_deref(), Some(IN_USE));
    }

    #[tokio::test]
    async fn no_answer_while_waiting_for_the_users_key_stops_the_switch() {
        let mut keys = own_keys(100, &[(100, 1)]);
        keys.doubtful_since = Some(Instant::now());
        let mut answers = vec![None, Some(keys.last.clone().unwrap())];
        keys.read = Box::new(move || {
            let next = answers.pop().flatten();
            Box::pin(async move { next })
        });
        assert_eq!(keys.refusal().await.as_deref(), Some(UNKNOWN));
    }

    #[tokio::test]
    async fn input_long_after_alt_is_the_users_at_once() {
        let mut keys = own_keys(100, &[(120, 1), (120, 1), (120, 1), (330, 1)]);
        assert!(keys.handled().await);
        assert_eq!(keys.refusal().await.as_deref(), Some(IN_USE));
    }

    #[tokio::test]
    async fn a_key_that_gnome_does_not_handle_stops_the_switch() {
        let mut keys = own_keys(100, &[(100, 1)]);
        assert!(!keys.handled().await);
        assert_eq!(keys.last.unwrap_err(), SLOW);
    }
}
