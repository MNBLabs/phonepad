//! The companion core: two UDP threads, up to [`MAX_PLAYERS`] sessions, and a
//! watchdog over each.
//!
//! Deliberately has no async runtime. The input path is a plain blocking socket
//! on a dedicated OS thread with a short read timeout, which keeps the hot path
//! to `recv_from -> verify -> decode -> apply` and gives the watchdog a
//! guaranteed tick even while packets are pouring in.

use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pp_protocol::crypto::{
    client_commitment, ct_eq32, generate_pairing_code, random_bytes, server_commitment, PairingKeys,
};
use pp_protocol::transfer::{Incoming, Outgoing, Received};
use pp_protocol::*;

use crate::backend::{self, BackendKind, VirtualPad};
use crate::layout::Library;
use crate::log::{Level, Log};
use crate::stats::{RateTracker, Stats};
use crate::store::{self, Config};

/// Idle time after which every control is forced back to neutral. Short enough
/// that a dropped connection never reads as a held button, long enough to
/// survive a couple of missed packets at 120 Hz.
pub const NEUTRAL_AFTER: Duration = Duration::from_millis(120);
/// Idle time after which the session is abandoned entirely.
pub const DROP_AFTER: Duration = Duration::from_secs(2);
/// How often the PC tells the phone what it is seeing.
pub const FEEDBACK_EVERY: Duration = Duration::from_millis(50);
/// Pairing codes stop being accepted after this long.
pub const PAIRING_WINDOW: Duration = Duration::from_secs(120);
/// How many times one pairing session may reveal its proof of a code.
///
/// Each reveal is one guess for whoever is on the other end, and each one
/// consumes the code, so a peer that does not know the code succeeds with
/// probability at most `MAX_PAIRING_ATTEMPTS / 1_000_000`. Someone who mistypes
/// gets a fresh code and a few more tries; after that the user has to click
/// "Pair a phone" again, which nothing on the network can do for them.
pub const MAX_PAIRING_ATTEMPTS: u32 = 5;
/// Attempts in flight at once. Each costs a key agreement and a little memory,
/// and the device id that keys them is chosen by whoever sends the request.
const MAX_PENDING_PAIRS: usize = 8;
/// How long after our reveal the phone has to open its commitment. The phone
/// does it straight away; this only bounds how long an abandoned attempt lingers.
const CONFIRM_WAIT: Duration = Duration::from_secs(5);

/// How long the companion's rumble test buzzes the phone.
pub const RUMBLE_TEST: Duration = Duration::from_millis(900);

const INPUT_READ_TIMEOUT: Duration = Duration::from_millis(15);
const DISCOVERY_READ_TIMEOUT: Duration = Duration::from_millis(200);
const REL: Ordering = Ordering::Relaxed;

// --- shared state ------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub backend_kind: Option<BackendKind>,
    pub backend_label: String,
    pub backend_ready: bool,
    pub backend_error: Option<String>,
    pub user_index: Option<u32>,
    pub discovery_bound: Option<String>,
    /// Who sent the most recent discovery probe, and from where.
    pub last_discovery: Option<String>,
    pub input_bound: Option<String>,
    pub bind_error: Option<String>,
}

/// Everything a player has reached since [`Seen`] was last cleared. The window
/// looks 60 times a second and a tap can be shorter than that, so the input
/// thread remembers what happened in between.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    pub buttons: u16,
    /// Extremes of lx, ly, rx, ry.
    pub min: [i16; 4],
    pub max: [i16; 4],
    pub lt: u8,
    pub rt: u8,
    /// How far each way lx, then rx, went while motion was contributing. Kept
    /// apart because a layout can steer with one and aim with the other.
    pub motion: [(i16, i16); 2],
}

/// What one player is doing right now, for the window to read.
#[derive(Debug, Clone, Default)]
pub struct PlayerLive {
    pub connected: bool,
    pub name: String,
    pub addr: String,
    /// The XInput slot Windows gave this pad.
    pub user_index: Option<u32>,
    pub state: ControllerState,
    /// Tilt or gyro is part of `state`.
    pub motion: bool,
    pub seen: Seen,
}

impl PlayerLive {
    fn record(&mut self, state: &ControllerState, motion: bool) {
        self.state = *state;
        self.motion = motion;
        let seen = &mut self.seen;
        seen.buttons |= state.buttons;
        for (i, v) in [state.lx, state.ly, state.rx, state.ry]
            .into_iter()
            .enumerate()
        {
            seen.min[i] = seen.min[i].min(v);
            seen.max[i] = seen.max[i].max(v);
        }
        seen.lt = seen.lt.max(state.lt);
        seen.rt = seen.rt.max(state.rt);
        if motion {
            for (reach, v) in seen.motion.iter_mut().zip([state.lx, state.rx]) {
                *reach = (reach.0.min(v), reach.1.max(v));
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairOutcome {
    Paired(String),
    /// The phone's proof did not match: a mistyped code, or a guess.
    Refused(String),
    /// A phone running PhonePad 1.0, whose pairing scheme is no longer accepted.
    Outdated(String),
    /// [`MAX_PAIRING_ATTEMPTS`] used up; pairing mode was closed.
    TooManyAttempts,
}

/// One pairing attempt, from PAIR_REQ to PAIR_CONFIRM.
struct PendingPair {
    token: Token,
    name: String,
    server_confirm: [u8; 32],
    server_nonce: [u8; 16],
    expected_client_confirm: [u8; 32],
    /// Which code this attempt's proofs were computed from. Only attempts made
    /// against the code currently on screen may commit.
    epoch: u32,
    /// Set by PAIR_COMMIT. From then on this attempt has consumed its code.
    client_commit: Option<[u8; 32]>,
    expires: Instant,
}

#[derive(Default)]
pub struct PairingState {
    pub active: bool,
    pub code: String,
    pub expires_at: Option<Instant>,
    pub last_outcome: Option<PairOutcome>,
    /// Reveals made in this pairing session. See [`MAX_PAIRING_ATTEMPTS`].
    pub attempts: u32,
    epoch: u32,
    pending: HashMap<DeviceId, PendingPair>,
}

impl PairingState {
    pub fn begin(&mut self) {
        self.active = true;
        self.code = generate_pairing_code();
        self.epoch = self.epoch.wrapping_add(1);
        self.attempts = 0;
        self.expires_at = Some(Instant::now() + PAIRING_WINDOW);
        self.last_outcome = None;
        self.pending.clear();
    }

    pub fn end(&mut self) {
        self.active = false;
        self.code.clear();
        self.expires_at = None;
        self.pending.clear();
    }

    /// Retire the code on screen and show a new one.
    ///
    /// Called the moment a proof of the code is revealed to anyone. The peer
    /// that received it can now test guesses offline, so the code it proves
    /// must never be accepted again, whether this attempt succeeds or not.
    fn rotate_code(&mut self) {
        self.code = generate_pairing_code();
        self.epoch = self.epoch.wrapping_add(1);
    }

    /// Pairing mode expiring is normal, not an error.
    fn expire_if_due(&mut self, now: Instant) {
        if self.active && self.expires_at.is_some_and(|t| now >= t) {
            self.end();
        }

        // A phone that finds our proof wrong stops without revealing its own,
        // which is correct (we might be an impostor) but means we never hear
        // about it. An attempt that saw our reveal and then went quiet is a
        // wrong code, and the PC window should say so.
        let mut abandoned = None;
        self.pending.retain(|_, p| {
            let keep = now < p.expires;
            if !keep && p.client_commit.is_some() {
                abandoned = Some(p.name.clone());
            }
            keep
        });
        if let Some(name) = abandoned {
            if self.active && self.attempts >= MAX_PAIRING_ATTEMPTS {
                self.end();
                self.last_outcome = Some(PairOutcome::TooManyAttempts);
            } else {
                self.last_outcome = Some(PairOutcome::Refused(name));
            }
        }
    }

    pub fn remaining(&self) -> Option<Duration> {
        self.expires_at
            .map(|t| t.saturating_duration_since(Instant::now()))
    }
}

pub struct Shared {
    /// Where `config` is persisted. Injectable so tests never touch the real
    /// `%APPDATA%` file.
    pub config_path: std::path::PathBuf,
    pub config: Mutex<Config>,
    pub stats: Stats,
    pub status: Mutex<Status>,
    pub log: Mutex<Log>,
    pub pairing: Mutex<PairingState>,
    /// One per player, in player order.
    pub live: [Mutex<PlayerLive>; MAX_PLAYERS],
    /// The layouts on each player's phone, as it last described them. Kept
    /// after the phone goes, so the window can still show them.
    pub libraries: Mutex<[Option<Library>; MAX_PLAYERS]>,
    /// Optional CSV capture of accepted input, for tuning the phone's controls.
    pub trace: crate::trace::Trace,
    running: AtomicBool,
}

impl Shared {
    pub fn log(&self, level: Level, text: impl Into<String>) {
        if let Ok(mut l) = self.log.lock() {
            l.push(level, text);
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    fn set_status(&self, f: impl FnOnce(&mut Status)) {
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
    }

    fn with_live(&self, player: usize, f: impl FnOnce(&mut PlayerLive)) {
        if let Ok(mut l) = self.live[player].lock() {
            f(&mut l);
        }
    }

    pub fn player(&self, player: usize) -> PlayerLive {
        self.live[player]
            .lock()
            .map(|l| l.clone())
            .unwrap_or_default()
    }

    /// Forget what a player has pressed so far, to start a test run.
    pub fn clear_seen(&self, player: usize) {
        self.with_live(player, |l| l.seen = Seen::default());
    }

    pub fn status_snapshot(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Persist the current config, reporting failures to the log rather than
    /// dropping them.
    fn persist(&self, cfg: &Config) {
        if let Err(e) = store::save_to(&self.config_path, cfg) {
            self.log(Level::Warn, format!("could not save config: {e}"));
        }
    }
}

#[derive(Debug)]
pub enum Command {
    SetBackend(BackendKind),
    DisconnectPlayer(usize),
    /// Buzz this player's phone for [`RUMBLE_TEST`], to prove rumble arrives.
    TestRumble(usize),
    /// Send a layout document to a player's phone. See `layout.rs`.
    SendLayout {
        player: usize,
        document: Vec<u8>,
        /// A step in a drag: worthless once there is a newer one.
        preview: bool,
    },
    /// Unplug the virtual pad and plug it straight back in.
    ///
    /// Some clients bind a controller to a session only when they observe it
    /// *arrive*. A browser page, for instance, gets `gamepadconnected` on
    /// arrival and nothing at all for a pad that was already present — so a
    /// cloud-gaming stream started before the pad existed can end up with no
    /// controller attached to the game, even though the page itself can read
    /// the pad perfectly well. Re-attaching produces a real arrival event
    /// without touching the phone or the network session.
    ReattachPad,
    Shutdown,
}

// --- the running core --------------------------------------------------------

pub struct Core {
    pub shared: Arc<Shared>,
    cmd_tx: Sender<Command>,
    threads: Vec<JoinHandle<()>>,
}

impl Core {
    pub fn start() -> Self {
        Self::start_at(store::config_path())
    }

    /// Start with an explicit config file. Tests use this with a temporary path
    /// and non-default ports so they never collide with a running companion.
    pub fn start_at(config_path: std::path::PathBuf) -> Self {
        let (config, warning) = store::load_from(&config_path);
        let backend_kind = config.backend;
        let discovery_port = config.discovery_port;
        let input_port = config.input_port;
        let start_paired = !config.devices.is_empty();

        let shared = Arc::new(Shared {
            config: Mutex::new(config),
            config_path: config_path.clone(),
            stats: Stats::default(),
            status: Mutex::new(Status::default()),
            log: Mutex::new(Log::default()),
            pairing: Mutex::new(PairingState::default()),
            live: Default::default(),
            libraries: Mutex::default(),
            trace: crate::trace::Trace::default(),
            running: AtomicBool::new(true),
        });

        if let Some(w) = warning {
            shared.log(Level::Warn, w);
        }
        shared.log(Level::Info, format!("config: {}", config_path.display()));

        // A phone can only connect once it is paired, so on a fresh install
        // open the pairing window immediately rather than making the first run
        // a scavenger hunt.
        if !start_paired {
            if let Ok(mut p) = shared.pairing.lock() {
                p.begin();
                shared.log(
                    Level::Info,
                    format!("no paired phones yet — pairing code {}", p.code),
                );
            }
        }

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let mut threads = Vec::new();

        // Ends by itself when the input thread drops the sending half.
        let (documents, inbox) = mpsc::channel();
        threads.push({
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("pp-layouts".into())
                .spawn(move || layout_thread(shared, inbox))
                .expect("spawn layout thread")
        });

        threads.push({
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("pp-input".into())
                .spawn(move || input_thread(shared, cmd_rx, input_port, backend_kind, documents))
                .expect("spawn input thread")
        });

        threads.push({
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("pp-discovery".into())
                .spawn(move || discovery_thread(shared, discovery_port))
                .expect("spawn discovery thread")
        });

        Self {
            shared,
            cmd_tx,
            threads,
        }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn shutdown(self) {
        self.shared.running.store(false, Ordering::SeqCst);
        let _ = self.cmd_tx.send(Command::Shutdown);
        for t in self.threads {
            let _ = t.join();
        }
    }
}

// --- input thread ------------------------------------------------------------

/// How many phones can play at once. XInput has four slots; two is what has
/// been built and tested. See docs/ADR-002-multiplayer.md.
pub const MAX_PLAYERS: usize = 2;

/// How long a second player's pad stays plugged in after their phone goes, so
/// a dropped connection does not read as "controller disconnected" in the game.
/// The first pad is never unplugged: games expect to find it at start-up.
const PAD_LINGER: Duration = Duration::from_secs(60);

struct Session {
    id: u32,
    key: SessionKey,
    device_id: DeviceId,
    name: String,
    addr: SocketAddr,
    replay: ReplayWindow,
    rates: RateTracker,
    last_packet: Instant,
    last_client_time_ms: u32,
    neutralised: bool,
    /// Highest control sequence accepted. Counted separately from input
    /// sequences so the two streams cannot invalidate each other.
    last_control_seq: u32,
    /// The request that opened this session, and what it was told. See
    /// [`Engine::repeated_request`].
    opened_by: [u8; 16],
    answer: [u8; SESSION_RESP_LEN],

    // Layout documents. A third stream with its own counters, in each direction.
    layout_in: Incoming,
    layout_out: Option<Outgoing>,
    /// Waiting for `layout_out` to finish. `true` marks a preview, which a
    /// newer preview replaces.
    layout_queue: VecDeque<(bool, Vec<u8>)>,
    next_transfer: u32,
}

/// One player's place: a virtual pad, and the phone driving it if there is one.
///
/// Everything the watchdog guarantees is held per slot. One phone dying must
/// release exactly its own controls and nobody else's.
#[derive(Default)]
struct Slot {
    pad: Option<Box<dyn VirtualPad>>,
    session: Option<Session>,
    /// Bumped whenever the pad is asked for or thrown away, so a pad that
    /// finishes plugging in after the decision changed is recognised as stale.
    generation: u32,
    plugging: bool,
    /// Set while the pad is deliberately unplugged mid-re-attach.
    replug_at: Option<Instant>,
    /// Who had this place last, so a reconnecting phone gets its own pad back.
    last_device: Option<DeviceId>,
    vacant_since: Option<Instant>,
    /// The companion's "make the phone buzz" test, overriding the game.
    rumble_test_until: Option<Instant>,
}

struct PlugJob {
    slot: usize,
    generation: u32,
    kind: BackendKind,
}

struct PlugDone {
    slot: usize,
    generation: u32,
    result: Result<(Box<dyn VirtualPad>, Option<u32>), String>,
}

/// Plugs pads in, one at a time and in order.
///
/// Waiting for Windows to finish a plug-in takes long enough to matter: done on
/// the input thread, player 2 arriving would freeze player 1 mid-corner. In
/// order, because Windows hands out the lowest free XInput slot and two pads
/// arriving together could otherwise swap players.
fn plug_thread(jobs: Receiver<PlugJob>, done: Sender<PlugDone>) {
    while let Ok(job) = jobs.recv() {
        let result = backend::create(job.kind).map(|mut pad| {
            let index = pad.user_index();
            (pad, index)
        });
        let sent = done.send(PlugDone {
            slot: job.slot,
            generation: job.generation,
            result,
        });
        if sent.is_err() {
            return;
        }
    }
}

fn bind_udp(port: u16, timeout: Duration) -> Result<UdpSocket, String> {
    let sock = UdpSocket::bind(("0.0.0.0", port)).map_err(|e| {
        format!(
            "cannot bind UDP port {port}: {e}. Another program may be using it, \
             or Windows Firewall may be blocking it."
        )
    })?;
    sock.set_read_timeout(Some(timeout))
        .map_err(|e| format!("cannot set read timeout on port {port}: {e}"))?;
    sock.set_broadcast(true)
        .map_err(|e| format!("cannot enable broadcast on port {port}: {e}"))?;
    Ok(sock)
}

fn is_timeout(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// Windows reports a datagram larger than the buffer as an error rather than
/// truncating it. Nothing PhonePad sends is that big.
fn is_oversized(e: &std::io::Error) -> bool {
    const WSAEMSGSIZE: i32 = 10040;
    e.raw_os_error() == Some(WSAEMSGSIZE)
}

/// How long the pad stays unplugged during a re-attach.
///
/// The gap has to be real: without it the host coalesces the removal and the
/// arrival into no change at all, and the arrival event is the entire point.
const REATTACH_GAP: Duration = Duration::from_millis(400);

fn input_thread(
    shared: Arc<Shared>,
    cmd_rx: Receiver<Command>,
    port: u16,
    initial_backend: BackendKind,
    documents: Sender<(usize, Vec<u8>)>,
) {
    let sock = match bind_udp(port, INPUT_READ_TIMEOUT) {
        Ok(s) => {
            let bound = s.local_addr().map(|a| a.to_string()).ok();
            shared.set_status(|st| st.input_bound = bound.clone());
            shared.log(
                Level::Info,
                format!("input socket listening on {}", bound.unwrap_or_default()),
            );
            s
        }
        Err(e) => {
            shared.set_status(|st| st.bind_error = Some(e.clone()));
            shared.log(Level::Error, e);
            return;
        }
    };

    let (plug_tx, plug_jobs) = mpsc::channel();
    let (plug_done, plugged) = mpsc::channel();
    std::thread::Builder::new()
        .name("pp-plug".into())
        .spawn(move || plug_thread(plug_jobs, plug_done))
        .expect("spawn plug thread");

    let mut engine = Engine {
        shared,
        sock,
        slots: Default::default(),
        backend: initial_backend,
        plug_tx,
        plugged,
        documents,
        started: Instant::now(),
        last_feedback: Instant::now(),
        cloud: crate::cloud::CloudWatch::default(),
    };
    engine.install_first_pad();
    engine.run(cmd_rx);
}

/// The input loop's state. Lives on one thread and is never shared: what the
/// window sees is published into [`Shared`].
struct Engine {
    shared: Arc<Shared>,
    sock: UdpSocket,
    slots: [Slot; MAX_PLAYERS],
    backend: BackendKind,
    plug_tx: Sender<PlugJob>,
    plugged: Receiver<PlugDone>,
    /// Finished layout documents, for the thread that parses them.
    documents: Sender<(usize, Vec<u8>)>,
    started: Instant,
    last_feedback: Instant,
    cloud: crate::cloud::CloudWatch,
}

impl Engine {
    fn run(&mut self, cmd_rx: Receiver<Command>) {
        let mut buf = [0u8; 1500];
        while self.shared.is_running() {
            loop {
                match cmd_rx.try_recv() {
                    Ok(Command::Shutdown) => {
                        self.finish_all("shutting down");
                        return;
                    }
                    Ok(cmd) => self.command(cmd),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }

            self.watch_for_cloud_clients();
            self.settle_pads();

            match self.sock.recv_from(&mut buf) {
                Ok((n, from)) => self.datagram(&buf[..n], from),
                Err(e) if is_timeout(&e) => {}
                Err(e) if is_oversized(&e) => {
                    self.count(|c| &c.rejected_malformed);
                }
                Err(e) => self
                    .shared
                    .log(Level::Warn, format!("input socket recv failed: {e}")),
            }

            // The watchdog runs every iteration, including while packets are
            // flowing, so a stall is caught within one loop rather than one
            // timeout; and for every slot, so one busy phone cannot hide
            // another that has gone quiet.
            let now = Instant::now();
            for i in 0..MAX_PLAYERS {
                self.watchdog(i, now);
            }
            self.pump_layouts();
            if now.duration_since(self.last_feedback) >= FEEDBACK_EVERY {
                self.last_feedback = now;
                for i in 0..MAX_PLAYERS {
                    self.feedback(i, now);
                }
            }
        }
        self.finish_all("core stopped");
    }

    fn count(&self, which: impl Fn(&crate::stats::Counters) -> &std::sync::atomic::AtomicU64) {
        which(&self.shared.stats.counters).fetch_add(1, REL);
    }

    fn any_session(&self) -> bool {
        self.slots.iter().any(|s| s.session.is_some())
    }

    fn slot_of(&self, session_id: Option<u32>) -> Option<usize> {
        let id = session_id?;
        self.slots
            .iter()
            .position(|s| s.session.as_ref().is_some_and(|s| s.id == id))
    }

    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::Shutdown => {}
            Command::DisconnectPlayer(i) => {
                if i < MAX_PLAYERS {
                    self.finish_session(i, "disconnected from the PC");
                }
            }
            Command::ReattachPad => self.begin_reattach_all("companion window"),
            Command::SetBackend(kind) => {
                self.finish_all("backend changed");
                // Drop the old ones first: two ViGEm targets would otherwise
                // briefly coexist and Windows would show two controllers.
                for i in 0..MAX_PLAYERS {
                    self.unplug(i);
                }
                self.backend = kind;
                self.install_first_pad();
                if let Ok(mut c) = self.shared.config.lock() {
                    c.backend = kind;
                    self.shared.persist(&c);
                }
            }
            Command::TestRumble(i) => {
                if let Some(s) = self.slots.get_mut(i) {
                    s.rumble_test_until = Some(Instant::now() + RUMBLE_TEST);
                }
            }
            Command::SendLayout {
                player,
                document,
                preview,
            } => {
                let session = self.slots.get_mut(player).and_then(|s| s.session.as_mut());
                if let Some(s) = session {
                    // Only the newest preview matters. Anything else in the
                    // queue (a save, a switch) is kept, and kept in order.
                    if preview && s.layout_queue.back().is_some_and(|(p, _)| *p) {
                        s.layout_queue.pop_back();
                    }
                    s.layout_queue.push_back((preview, document));
                }
            }
        }
    }

    // --- pads -----------------------------------------------------------------

    /// The first pad is plugged in before anything else happens, on this
    /// thread: there is nobody to stall yet, and a phone must not be told "no
    /// backend" because it was quick.
    fn install_first_pad(&mut self) {
        let result = backend::create(self.backend).map(|mut pad| {
            let index = pad.user_index();
            (pad, index)
        });
        self.accept_pad(0, result);
    }

    fn accept_pad(&mut self, i: usize, result: Result<(Box<dyn VirtualPad>, Option<u32>), String>) {
        let kind = self.backend;
        match result {
            Ok((pad, index)) => {
                self.slots[i].pad = Some(pad);
                self.shared.with_live(i, |l| l.user_index = index);
                if i == 0 {
                    self.shared.set_status(|s| {
                        s.backend_kind = Some(kind);
                        s.backend_label = kind.label().to_string();
                        s.backend_ready = true;
                        s.backend_error = None;
                        s.user_index = index;
                    });
                }
                let slot = match index {
                    Some(n) => format!(" on XInput slot {n}"),
                    None => String::new(),
                };
                self.shared.log(
                    Level::Info,
                    format!("{} for player {} ready{slot}", kind.label(), i + 1),
                );
            }
            Err(e) => {
                self.shared.with_live(i, |l| l.user_index = None);
                if i == 0 {
                    self.shared.set_status(|s| {
                        s.backend_kind = Some(kind);
                        s.backend_label = kind.label().to_string();
                        s.backend_ready = false;
                        s.backend_error = Some(e.clone());
                        s.user_index = None;
                    });
                }
                self.shared.log(Level::Error, e);
                // A phone with no pad behind it looks connected and does
                // nothing. End it, so the phone says so and can try again.
                self.finish_session(i, "its virtual controller could not be plugged in");
            }
        }
    }

    fn request_pad(&mut self, i: usize) {
        let s = &mut self.slots[i];
        if s.pad.is_some() || s.plugging {
            return;
        }
        s.generation = s.generation.wrapping_add(1);
        s.plugging = true;
        let _ = self.plug_tx.send(PlugJob {
            slot: i,
            generation: s.generation,
            kind: self.backend,
        });
    }

    fn unplug(&mut self, i: usize) {
        let s = &mut self.slots[i];
        s.generation = s.generation.wrapping_add(1);
        s.plugging = false;
        s.replug_at = None;
        drop(s.pad.take());
        self.shared.with_live(i, |l| l.user_index = None);
    }

    /// Unplug a pad, and say when to plug it back in.
    ///
    /// Split in two rather than sleeping through the gap. This runs on the input
    /// thread, so sleeping here would stop the socket being drained and stop the
    /// watchdog ticking for the whole 400 ms — during which a phone at 250 Hz
    /// sends a hundred packets into a socket buffer nobody is reading.
    ///
    /// Reachable from the companion window and from the phone, because the moment
    /// it is most needed is mid-game with the companion behind a fullscreen window.
    fn begin_reattach(&mut self, i: usize, at: Instant) {
        self.unplug(i);
        self.slots[i].replug_at = Some(at);
    }

    /// Every pad that is in use, back in player order.
    fn begin_reattach_all(&mut self, source: &str) {
        self.shared.log(
            Level::Info,
            format!("re-attaching the virtual controller (requested from {source})"),
        );
        let at = Instant::now() + REATTACH_GAP;
        for i in 0..MAX_PLAYERS {
            if i == 0 || self.slots[i].pad.is_some() || self.slots[i].plugging {
                self.begin_reattach(i, at);
            }
        }
    }

    /// Pads that finished plugging in, pads due back, pads nobody needs.
    fn settle_pads(&mut self) {
        while let Ok(done) = self.plugged.try_recv() {
            let s = &mut self.slots[done.slot];
            if s.generation != done.generation {
                continue; // dropping `done` unplugs it again
            }
            s.plugging = false;
            self.accept_pad(done.slot, done.result);
        }
        let now = Instant::now();
        for i in 0..MAX_PLAYERS {
            if self.slots[i].replug_at.is_some_and(|at| now >= at) {
                self.slots[i].replug_at = None;
                self.request_pad(i);
            }
            let s = &self.slots[i];
            let idle = i > 0
                && s.session.is_none()
                && s.vacant_since
                    .is_some_and(|t| now.duration_since(t) > PAD_LINGER);
            if idle {
                self.slots[i].vacant_since = None;
                self.unplug(i);
            }
        }
    }

    /// Only while a phone is actually connected: re-attaching a pad nobody is
    /// driving achieves nothing and only risks disturbing another one.
    fn watch_for_cloud_clients(&mut self) {
        if !self.any_session() {
            return;
        }
        let want = self
            .shared
            .config
            .lock()
            .map(|c| c.auto_reattach)
            .unwrap_or(false);
        if self.cloud.poll(Instant::now(), want) {
            let who = self
                .cloud
                .any_seen()
                .unwrap_or("a cloud client")
                .to_string();
            self.begin_reattach_all(&format!("{who} starting"));
        }
    }

    /// The only place a state reaches a pad, and the window's copy with it.
    fn drive(&mut self, i: usize, state: &ControllerState, motion: bool) {
        if let Some(p) = self.slots[i].pad.as_mut() {
            if let Err(e) = p.apply(state) {
                self.count(|c| &c.backend_errors);
                self.shared.log(Level::Error, e);
            }
        }
        // Never wait for the window. If it happens to be reading, the next
        // packet is 4 ms away; a release is worth the wait, and rare.
        let live = if state.is_neutral() {
            self.shared.live[i].lock().ok()
        } else {
            self.shared.live[i].try_lock().ok()
        };
        if let Some(mut l) = live {
            l.record(state, motion);
        }
    }

    // --- sessions ------------------------------------------------------------

    fn finish_all(&mut self, reason: &str) {
        for i in 0..MAX_PLAYERS {
            self.finish_session(i, reason);
        }
    }

    /// End a session and put its controller back to neutral. Every exit path
    /// from a session goes through here so there is exactly one place that can
    /// forget to release the controls.
    fn finish_session(&mut self, i: usize, reason: &str) {
        if let Some(s) = self.slots[i].session.take() {
            self.slots[i].vacant_since = Some(Instant::now());
            self.shared.log(
                Level::Info,
                format!("session with {} ended: {reason}", s.name),
            );
            // Record when we last actually heard from this phone, not just when
            // it connected, so the device list shows something meaningful.
            if let Ok(mut cfg) = self.shared.config.lock() {
                cfg.touch_device(&s.device_id, crate::now_iso());
                self.shared.persist(&cfg);
            }
        }
        self.slots[i].rumble_test_until = None;
        self.drive(i, &ControllerState::NEUTRAL, false);
        self.shared.stats.gauges[i].reset();
        self.shared.with_live(i, |l| {
            l.connected = false;
            l.addr.clear();
        });
    }

    fn watchdog(&mut self, i: usize, now: Instant) {
        let Some(s) = self.slots[i].session.as_mut() else {
            return;
        };
        let idle = now.duration_since(s.last_packet);
        if idle > DROP_AFTER {
            let why = format!("no packets from {} for {:.1}s", s.name, idle.as_secs_f32());
            self.finish_session(i, &why);
            self.count(|c| &c.sessions_dropped);
        } else if idle > NEUTRAL_AFTER && !s.neutralised {
            let name = s.name.clone();
            self.release(i);
            self.shared.log(
                Level::Warn,
                format!(
                    "input from {name} stalled ({} ms) — controls released",
                    idle.as_millis()
                ),
            );
        }
    }

    fn release(&mut self, i: usize) {
        if let Some(s) = self.slots[i].session.as_mut() {
            s.neutralised = true;
        }
        self.shared.stats.gauges[i].neutralised.store(true, REL);
        self.count(|c| &c.neutralisations);
        self.drive(i, &ControllerState::NEUTRAL, false);
    }

    fn feedback(&mut self, i: usize, now: Instant) {
        let slot = &mut self.slots[i];
        let Some(s) = slot.session.as_mut() else {
            return;
        };
        let gauges = &self.shared.stats.gauges[i];
        s.rates.tick(now, gauges);

        let mut rumble = slot
            .pad
            .as_mut()
            .and_then(|p| p.poll_rumble())
            .unwrap_or((0, 0));
        match slot.rumble_test_until {
            Some(t) if now < t => rumble = (200, 120),
            Some(_) => slot.rumble_test_until = None,
            None => {}
        }

        // The number Windows gave this pad, not one PhonePad invents: "player
        // 2" on the phone has to be player 2 in the game. Windows can take a
        // moment to assign it, so keep asking until it has.
        let mut index = self.shared.live[i]
            .lock()
            .map(|l| l.user_index)
            .unwrap_or(None);
        if index.is_none() {
            index = slot.pad.as_mut().and_then(|p| p.user_index());
            if index.is_some() {
                self.shared.with_live(i, |l| l.user_index = index);
            }
        }

        let fb = FeedbackPacket {
            session_id: s.id,
            echo_client_time_ms: s.last_client_time_ms,
            rumble_large: rumble.0,
            rumble_small: rumble.1,
            accepted_pps: gauges.pps.load(REL).min(u16::MAX as u32) as u16,
            loss_permille: gauges.loss_permille.load(REL).min(u16::MAX as u32) as u16,
            player: index.map_or(0, |n| n as u8 + 1),
            features: FEATURE_LAYOUTS,
        };
        let mut out = [0u8; FEEDBACK_LEN];
        encode_feedback(&fb, &s.key, &mut out);
        if let Err(e) = self.sock.send_to(&out, s.addr) {
            self.shared
                .log(Level::Warn, format!("could not send feedback: {e}"));
        }
    }

    // --- datagrams -----------------------------------------------------------

    fn datagram(&mut self, buf: &[u8], from: SocketAddr) {
        let Some(msg_type) = peek_type(buf) else {
            self.count(|c| &c.rejected_malformed);
            return;
        };
        if msg_type == msg::SESSION_REQ {
            self.session_req(buf, from);
            return;
        }
        if !matches!(
            msg_type,
            msg::INPUT | msg::BYE | msg::CONTROL | msg::LAYOUT_PART | msg::LAYOUT_ACK
        ) {
            self.count(|c| &c.rejected_malformed);
            return;
        }
        let Some(i) = self.slot_of(peek_session_id(buf)) else {
            self.count(|c| &c.rejected_unknown_session);
            return;
        };
        let outcome = match msg_type {
            msg::INPUT => self.input(i, buf, from),
            msg::BYE => self.bye(i, buf),
            msg::CONTROL => self.control(i, buf),
            msg::LAYOUT_PART => self.layout_part(i, buf),
            _ => self.layout_ack(i, buf),
        };
        match outcome {
            Ok(()) => {}
            Err(DecodeError::BadMac) => self.count(|c| &c.rejected_mac),
            Err(DecodeError::BadField(_)) => self.count(|c| &c.rejected_field),
            Err(_) => self.count(|c| &c.rejected_malformed),
        }
    }

    fn session(&mut self, i: usize) -> &mut Session {
        self.slots[i]
            .session
            .as_mut()
            .expect("slot_of only returns slots with a session")
    }

    fn bye(&mut self, i: usize, buf: &[u8]) -> Result<(), DecodeError> {
        decode_bye(buf, &self.session(i).key)?;
        self.finish_session(i, "phone said goodbye");
        Ok(())
    }

    /// Out-of-band requests from the phone: re-attach its pad, or release
    /// everything. Authenticated with the same session key as input, so these
    /// are no easier to forge than a button press.
    fn control(&mut self, i: usize, buf: &[u8]) -> Result<(), DecodeError> {
        let s = self.session(i);
        let packet = decode_control(buf, &s.key)?;

        // Strictly increasing. The phone re-sends control messages a few times to
        // survive loss, so duplicates are expected and must be ignored rather than
        // acted on twice — re-attaching four times over would be disruptive.
        if packet.control_seq <= s.last_control_seq {
            self.count(|c| &c.rejected_replay);
            return Ok(());
        }
        s.last_control_seq = packet.control_seq;
        let name = s.name.clone();

        match packet.command {
            // Only its own pad. The other player is mid-game too, and Windows
            // gives back the slot that was just freed, so nobody moves.
            ControlCommand::ReattachPad => {
                self.shared.log(
                    Level::Info,
                    format!("re-attaching the virtual controller (requested from {name})"),
                );
                self.begin_reattach(i, Instant::now() + REATTACH_GAP);
            }
            ControlCommand::ReleaseAll => {
                self.shared
                    .log(Level::Info, format!("{name} requested a full release"));
                self.release(i);
            }
        }
        Ok(())
    }

    fn input(&mut self, i: usize, buf: &[u8], from: SocketAddr) -> Result<(), DecodeError> {
        let s = self.session(i);
        let packet = decode_input(buf, &s.key)?;
        if !s.replay.accept(packet.seq) {
            self.count(|c| &c.rejected_replay);
            return Ok(());
        }

        // The MAC already proved this came from the paired phone, so a changed
        // source address just means the phone moved networks. Follow it rather
        // than forcing a reconnect.
        let moved = (from != s.addr).then(|| format!("{} moved to {from}", s.name));
        s.addr = from;

        let now = Instant::now();
        s.last_packet = now;
        s.last_client_time_ms = packet.client_time_ms;
        s.rates.record(packet.seq, now);
        let resumed = std::mem::take(&mut s.neutralised);

        if let Some(text) = moved {
            self.shared.log(Level::Info, text);
            self.shared.with_live(i, |l| l.addr = from.to_string());
        }
        if resumed {
            self.shared.stats.gauges[i].neutralised.store(false, REL);
            self.shared.log(Level::Info, "input resumed");
        }

        self.count(|c| &c.accepted);
        self.shared.stats.gauges[i].rtt_us.store(packet.rtt_us, REL);
        self.shared
            .trace
            .record(packet.seq, packet.rtt_us, &packet.state);
        self.drive(i, &packet.state, packet.flags & INPUT_FLAG_MOTION != 0);
        Ok(())
    }

    fn session_req(&mut self, buf: &[u8], from: SocketAddr) {
        let Ok(device_id) = peek_session_req_device(buf) else {
            self.count(|c| &c.rejected_malformed);
            return;
        };

        let (token, name) = {
            let Ok(cfg) = self.shared.config.lock() else {
                return;
            };
            (
                cfg.token_for(&device_id),
                cfg.name_for(&device_id)
                    .unwrap_or("unknown phone")
                    .to_string(),
            )
        };

        let Some(token) = token else {
            self.shared.log(
                Level::Warn,
                format!("{from} tried to connect but is not paired"),
            );
            // No token means no key to sign a reply with, so the phone learns this
            // from the discovery response's `alreadyPaired` flag instead.
            self.count(|c| &c.rejected_unknown_session);
            return;
        };

        let req = match decode_session_req(buf, &token) {
            Ok(r) => r,
            Err(_) => {
                self.count(|c| &c.rejected_mac);
                self.shared.log(
                    Level::Warn,
                    format!("session request from {from} failed authentication"),
                );
                return;
            }
        };

        if self.repeated_request(&device_id, &req.client_nonce, from) {
            return;
        }

        let place = self.place_for(&device_id);
        // The first pad stands for the driver: if Windows would not give us
        // that one, it will not give us another. Mid-re-attach it is absent on
        // purpose, which is not the same thing.
        let backend_ready = self.shared.status_snapshot().backend_ready;
        let status = match place {
            _ if !backend_ready => SessionStatus::NoBackend,
            None => SessionStatus::ServerBusy,
            Some(_) => SessionStatus::Ok,
        };

        let server_nonce = random_bytes::<16>();
        let session_id = loop {
            let id = u32::from_le_bytes(random_bytes::<4>()).max(1);
            if self.slot_of(Some(id)).is_none() {
                break id;
            }
        };
        let resp = SessionResp {
            status,
            session_id,
            server_nonce,
        };
        let mut out = [0u8; SESSION_RESP_LEN];
        encode_session_resp(&resp, &token, &mut out);
        if let Err(e) = self.sock.send_to(&out, from) {
            self.shared.log(
                Level::Warn,
                format!("could not reply to session request: {e}"),
            );
            return;
        }

        let i = match (status, place) {
            (SessionStatus::Ok, Some(i)) => i,
            (SessionStatus::ServerBusy, _) => {
                self.shared.log(
                    Level::Warn,
                    format!("refused {name}: {MAX_PLAYERS} phones are already playing"),
                );
                return;
            }
            _ => {
                self.shared.log(
                    Level::Warn,
                    format!("refused {name}: no virtual controller backend is available"),
                );
                return;
            }
        };

        // Replacing this phone's old session must release its controls first.
        if self.slots[i].session.is_some() {
            self.finish_session(i, "replaced by a new session");
        }

        let key = crypto::derive_session_key(&token, &req.client_nonce, &server_nonce);
        let slot = &mut self.slots[i];
        slot.last_device = Some(device_id);
        slot.vacant_since = None;
        slot.session = Some(Session {
            id: session_id,
            key,
            device_id,
            name: name.clone(),
            addr: from,
            replay: ReplayWindow::new(),
            rates: RateTracker::new(),
            last_packet: Instant::now(),
            last_client_time_ms: 0,
            neutralised: false,
            last_control_seq: 0,
            opened_by: req.client_nonce,
            answer: out,
            layout_in: Incoming::default(),
            layout_out: None,
            layout_queue: VecDeque::new(),
            next_transfer: 0,
        });
        if self.slots[i].replug_at.is_none() {
            self.request_pad(i);
        }

        self.count(|c| &c.sessions_started);
        self.shared.stats.gauges[i].connected.store(true, REL);
        self.shared.with_live(i, |l| {
            l.connected = true;
            l.name = name.clone();
            l.addr = from.to_string();
            l.seen = Seen::default();
        });
        self.shared.log(
            Level::Info,
            format!("{name} connected from {from} as player {}", i + 1),
        );

        if let Ok(mut cfg) = self.shared.config.lock() {
            cfg.touch_device(&device_id, crate::now_iso());
            self.shared.persist(&cfg);
        }
    }

    /// The same request again, because either it or its answer seemed lost.
    ///
    /// Answer it the same way. Opening another session instead would change the
    /// key under a phone that had just accepted the first answer, and leave it
    /// sending packets nobody can verify.
    fn repeated_request(&self, device: &DeviceId, nonce: &[u8; 16], from: SocketAddr) -> bool {
        let Some(s) = self
            .slots
            .iter()
            .filter_map(|s| s.session.as_ref())
            .find(|s| s.device_id == *device && s.opened_by == *nonce)
        else {
            return false;
        };
        let _ = self.sock.send_to(&s.answer, from);
        true
    }

    /// Where a phone goes: its own live session, then the pad it had before,
    /// then the first free one. `None` when every place is taken by others.
    fn place_for(&self, device: &DeviceId) -> Option<usize> {
        let own = |s: &Slot| s.session.as_ref().is_some_and(|s| s.device_id == *device);
        let before = |s: &Slot| s.session.is_none() && s.last_device == Some(*device);
        self.slots
            .iter()
            .position(own)
            .or_else(|| self.slots.iter().position(before))
            .or_else(|| self.slots.iter().position(|s| s.session.is_none()))
    }

    // --- layouts -------------------------------------------------------------

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Copies and acknowledges only. What the bytes mean is another thread's
    /// problem: nothing here may take longer than the next input packet.
    fn layout_part(&mut self, i: usize, buf: &[u8]) -> Result<(), DecodeError> {
        let s = self.session(i);
        let p = decode_layout_part(buf, &s.key)?;
        if p.from_pc {
            return Err(DecodeError::BadField("reflected layout part"));
        }
        let (next, beyond) = match s
            .layout_in
            .on_part(p.transfer_id, p.index, p.count, p.payload)
        {
            Received::Ignored => return Ok(()),
            Received::Ack(next, beyond) => (next, beyond),
            Received::Complete(next, document) => {
                let _ = self.documents.send((i, document));
                (next, 0)
            }
        };
        let s = self.session(i);
        let ack = encode_layout_ack(
            &LayoutAck {
                from_pc: true,
                session_id: p.session_id,
                transfer_id: p.transfer_id,
                next,
                beyond,
            },
            &s.key,
        );
        let addr = s.addr;
        let _ = self.sock.send_to(&ack, addr); // a lost ack is repaired by the resend
        Ok(())
    }

    fn layout_ack(&mut self, i: usize, buf: &[u8]) -> Result<(), DecodeError> {
        let now = self.now_ms();
        let s = self.session(i);
        let a = decode_layout_ack(buf, &s.key)?;
        if a.from_pc {
            return Err(DecodeError::BadField("reflected layout ack"));
        }
        if let Some(out) = s.layout_out.as_mut() {
            out.on_ack(a.transfer_id, a.next, a.beyond, now);
        }
        Ok(())
    }

    fn pump_layouts(&mut self) {
        let now = self.now_ms();
        for slot in &mut self.slots {
            let Some(s) = slot.session.as_mut() else {
                continue;
            };
            if s.layout_out.as_ref().is_some_and(|o| o.has_failed()) {
                self.shared.log(
                    Level::Warn,
                    format!("{} did not acknowledge a layout change", s.name),
                );
                s.layout_out = None;
            }
            if s.layout_out.as_ref().is_none_or(|o| o.is_done()) {
                s.layout_out = s.layout_queue.pop_front().and_then(|(_, doc)| {
                    s.next_transfer += 1;
                    Outgoing::new(s.next_transfer, doc, now)
                });
            }
            let Some(out) = s.layout_out.as_mut() else {
                continue;
            };
            for index in out.poll(now) {
                let part = encode_layout_part(
                    &LayoutPart {
                        from_pc: true,
                        session_id: s.id,
                        transfer_id: out.id(),
                        index,
                        count: out.count(),
                        payload: out.part(index),
                    },
                    &s.key,
                );
                let _ = self.sock.send_to(&part, s.addr);
            }
        }
    }
}

/// Turns finished documents into layouts, away from the input path.
fn layout_thread(shared: Arc<Shared>, inbox: Receiver<(usize, Vec<u8>)>) {
    let mut stamp = 0;
    while let Ok((player, document)) = inbox.recv() {
        match Library::parse(&document) {
            Ok(mut library) => {
                stamp += 1;
                library.stamp = stamp;
                if let Ok(mut all) = shared.libraries.lock() {
                    all[player] = Some(library);
                }
            }
            Err(e) => shared.log(
                Level::Warn,
                format!("could not read the phone's layouts: {e}"),
            ),
        }
    }
}

// --- discovery + pairing thread ----------------------------------------------

fn discovery_thread(shared: Arc<Shared>, port: u16) {
    let sock = match bind_udp(port, DISCOVERY_READ_TIMEOUT) {
        Ok(s) => {
            let bound = s.local_addr().map(|a| a.to_string()).ok();
            shared.set_status(|st| st.discovery_bound = bound.clone());
            shared.log(
                Level::Info,
                format!("discovery listening on {}", bound.unwrap_or_default()),
            );
            s
        }
        Err(e) => {
            shared.set_status(|st| st.bind_error = Some(e.clone()));
            shared.log(Level::Error, e);
            return;
        }
    };

    let mut buf = [0u8; 512];

    while shared.is_running() {
        if let Ok(mut p) = shared.pairing.lock() {
            p.expire_if_due(Instant::now());
        }

        let (n, from) = match sock.recv_from(&mut buf) {
            Ok(v) => v,
            Err(e) if is_timeout(&e) => continue,
            Err(e) => {
                shared.log(Level::Warn, format!("discovery recv failed: {e}"));
                continue;
            }
        };

        match peek_type(&buf[..n]) {
            Some(msg::DISCOVER_REQ) => {
                let hostname = advertised_name(&shared);
                on_discover(&shared, &sock, &buf[..n], from, &hostname)
            }
            Some(msg::PAIR_REQ) => on_pair_req(&shared, &sock, &buf[..n], from),
            Some(msg::PAIR_COMMIT) => on_pair_commit(&shared, &sock, &buf[..n], from),
            Some(msg::PAIR_CONFIRM) => on_pair_confirm(&shared, &sock, &buf[..n], from),
            _ => {
                shared.stats.counters.rejected_malformed.fetch_add(1, REL);
            }
        }
    }
}

/// What the phone lists this PC as. A configured name wins; otherwise the
/// computer name, which is what people recognise their own machine by.
fn advertised_name(shared: &Shared) -> String {
    let configured = shared
        .config
        .lock()
        .ok()
        .map(|c| c.name.trim().to_string())
        .unwrap_or_default();
    if !configured.is_empty() {
        return configured;
    }
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".to_string())
}

fn on_discover(shared: &Shared, sock: &UdpSocket, buf: &[u8], from: SocketAddr, hostname: &str) {
    let Ok(req) = decode_discover_req(buf) else {
        shared.stats.counters.rejected_malformed.fetch_add(1, REL);
        return;
    };

    let (server_id, input_port, already_paired) = {
        let Ok(cfg) = shared.config.lock() else {
            return;
        };
        (
            cfg.server_id_bytes(),
            cfg.input_port,
            cfg.is_paired(&req.device_id),
        )
    };
    let pairing_mode = shared.pairing.lock().map(|p| p.active).unwrap_or(false);
    let backend = shared.status_snapshot().backend_label;
    shared.stats.counters.discovery_requests.fetch_add(1, REL);
    shared.set_status(|st| st.last_discovery = Some(format!("{} from {}", req.name, from.ip())));

    let resp = DiscoverResp {
        nonce: req.nonce,
        server_id,
        input_port,
        already_paired,
        pairing_mode,
        hostname: hostname.to_string(),
        backend,
    };

    if let Err(e) = sock.send_to(&encode_discover_resp(&resp), from) {
        shared.log(Level::Warn, format!("could not answer discovery: {e}"));
    }
}

fn on_pair_req(shared: &Shared, sock: &UdpSocket, buf: &[u8], from: SocketAddr) {
    let Ok(req) = decode_pair_req(buf) else {
        shared.stats.counters.rejected_malformed.fetch_add(1, REL);
        return;
    };

    let refuse = |status: PairStatus| {
        let _ = sock.send_to(
            &encode_pair_resp(&PairResp {
                status,
                server_pub: [0u8; 32],
                server_commit: [0u8; 32],
                commit_scheme: true,
            }),
            from,
        );
    };

    let Ok(mut pairing) = shared.pairing.lock() else {
        return;
    };

    if !pairing.active {
        drop(pairing);
        refuse(PairStatus::NotInPairingMode);
        shared.log(
            Level::Warn,
            format!("{} tried to pair but pairing mode is off", req.name),
        );
        return;
    }

    // PhonePad 1.0 speaks pairing v1, which gives away the code. Refuse it by
    // name so the user knows to update the phone, rather than leaving a silent
    // failure; never fall back to it.
    if !req.commit_scheme {
        pairing.last_outcome = Some(PairOutcome::Outdated(req.name.clone()));
        drop(pairing);
        refuse(PairStatus::Rejected);
        shared.log(
            Level::Warn,
            format!(
                "{} has PhonePad 1.0, which pairs insecurely; update the app on the phone",
                req.name
            ),
        );
        return;
    }

    if pairing.pending.len() >= MAX_PENDING_PAIRS && !pairing.pending.contains_key(&req.device_id) {
        drop(pairing);
        refuse(PairStatus::Rejected);
        shared.log(
            Level::Warn,
            format!("too many pairing attempts at once; refused {}", req.name),
        );
        return;
    }

    let keys = PairingKeys::generate();
    let secrets = keys.agree(&req.client_pub, &req.device_id);
    let server_confirm = secrets.server_confirm(&req.client_pub, &keys.public, &pairing.code);
    let expected_client_confirm =
        secrets.client_confirm(&req.client_pub, &keys.public, &pairing.code);
    let server_nonce = random_bytes::<16>();

    let resp = PairResp {
        status: PairStatus::Ok,
        server_pub: keys.public,
        server_commit: server_commitment(&server_confirm, &server_nonce),
        commit_scheme: true,
    };

    let epoch = pairing.epoch;
    pairing.pending.insert(
        req.device_id,
        PendingPair {
            token: secrets.token,
            name: req.name.clone(),
            server_confirm,
            server_nonce,
            expected_client_confirm,
            epoch,
            client_commit: None,
            expires: Instant::now() + PAIRING_WINDOW,
        },
    );
    drop(pairing);

    if let Err(e) = sock.send_to(&encode_pair_resp(&resp), from) {
        shared.log(Level::Warn, format!("could not answer pair request: {e}"));
        return;
    }
    shared.log(Level::Info, format!("pairing started with {}", req.name));
}

/// The phone has committed to its proof. Reveal ours, and retire the code.
fn on_pair_commit(shared: &Shared, sock: &UdpSocket, buf: &[u8], from: SocketAddr) {
    let Ok(commit) = decode_pair_commit(buf) else {
        shared.stats.counters.rejected_malformed.fetch_add(1, REL);
        return;
    };

    let refuse = |status: PairStatus| {
        let _ = sock.send_to(
            &encode_pair_reveal(&PairReveal {
                status,
                server_confirm: [0u8; 32],
                server_nonce: [0u8; 16],
            }),
            from,
        );
    };

    let Ok(mut pairing) = shared.pairing.lock() else {
        return;
    };
    if !pairing.active {
        drop(pairing);
        refuse(PairStatus::NotInPairingMode);
        return;
    }

    let epoch = pairing.epoch;
    let live = pairing
        .pending
        .get(&commit.device_id)
        .is_some_and(|p| p.epoch == epoch && p.client_commit.is_none());
    if !live {
        // Unknown, already committed, or made against a code that has since
        // been consumed by another attempt.
        drop(pairing);
        refuse(PairStatus::Rejected);
        return;
    }

    // Counted here, at the reveal, not at a failed confirmation: a peer that
    // commits, reads our proof and never confirms has still had its guess.
    if pairing.attempts >= MAX_PAIRING_ATTEMPTS {
        pairing.end();
        pairing.last_outcome = Some(PairOutcome::TooManyAttempts);
        drop(pairing);
        refuse(PairStatus::NotInPairingMode);
        shared.log(
            Level::Warn,
            format!(
                "pairing stopped after {MAX_PAIRING_ATTEMPTS} attempts; click \
                 \"Pair a phone\" to try again"
            ),
        );
        return;
    }

    // Everything else in flight was computed from the code about to be
    // revealed, so none of it may proceed.
    pairing.pending.retain(|id, _| *id == commit.device_id);
    pairing.attempts += 1;
    pairing.rotate_code();

    let Some(pending) = pairing.pending.get_mut(&commit.device_id) else {
        return;
    };
    pending.client_commit = Some(commit.client_commit);
    pending.expires = Instant::now() + CONFIRM_WAIT;
    let reveal = PairReveal {
        status: PairStatus::Ok,
        server_confirm: pending.server_confirm,
        server_nonce: pending.server_nonce,
    };
    drop(pairing);

    if let Err(e) = sock.send_to(&encode_pair_reveal(&reveal), from) {
        shared.log(Level::Warn, format!("could not answer pair commit: {e}"));
    }
}

fn on_pair_confirm(shared: &Shared, sock: &UdpSocket, buf: &[u8], from: SocketAddr) {
    let Ok(conf) = decode_pair_confirm(buf) else {
        shared.stats.counters.rejected_malformed.fetch_add(1, REL);
        return;
    };

    let Ok(mut pairing) = shared.pairing.lock() else {
        return;
    };
    let committed = pairing
        .pending
        .get(&conf.device_id)
        .and_then(|p| p.client_commit);
    let (Some(client_commit), true) = (committed, pairing.active) else {
        drop(pairing);
        let _ = sock.send_to(&encode_pair_result(PairStatus::Rejected), from);
        return;
    };
    let Some(pending) = pairing.pending.remove(&conf.device_id) else {
        return;
    };

    // The opening must match what the phone committed to before it saw our
    // proof, and the proof must be for the code that was on screen.
    let opens = ct_eq32(
        &client_commitment(&conf.client_confirm, &conf.client_nonce),
        &client_commit,
    );
    let proves = ct_eq32(&pending.expected_client_confirm, &conf.client_confirm);

    if !(opens && proves) {
        // The code this attempt used is already retired, so the user simply
        // reads the new one. After the last allowed attempt, stop listening.
        let exhausted = pairing.attempts >= MAX_PAIRING_ATTEMPTS;
        if exhausted {
            pairing.end();
            pairing.last_outcome = Some(PairOutcome::TooManyAttempts);
        } else {
            pairing.last_outcome = Some(PairOutcome::Refused(pending.name.clone()));
        }
        drop(pairing);
        let _ = sock.send_to(&encode_pair_result(PairStatus::CodeMismatch), from);
        shared.log(
            Level::Warn,
            format!("{} entered the wrong pairing code", pending.name),
        );
        if exhausted {
            shared.log(
                Level::Warn,
                format!(
                    "pairing stopped after {MAX_PAIRING_ATTEMPTS} wrong codes; click \
                     \"Pair a phone\" to try again"
                ),
            );
        }
        return;
    }

    pairing.last_outcome = Some(PairOutcome::Paired(pending.name.clone()));
    pairing.end();
    drop(pairing);

    if let Ok(mut cfg) = shared.config.lock() {
        cfg.upsert_device(&conf.device_id, &pending.name, &pending.token);
        shared.persist(&cfg);
    }

    let _ = sock.send_to(&encode_pair_result(PairStatus::Ok), from);
    shared.log(Level::Info, format!("paired with {}", pending.name));
}
