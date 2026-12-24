//! Multiplayer client. The server sends one turn of orders every 100 ms and
//! every player's copy of the game applies the same turns, so the worlds stay
//! identical without ever being sent. Browser only: the WebSocket lives in
//! `web/index.html`, and native builds round trigonometry differently.

use std::collections::VecDeque;

use serde::Deserialize;

use crate::game::{Game, MapKind, Order};
use crate::player::Civ;

/// Fixed simulation steps in one 100 ms turn.
const STEPS: u32 = 6;
const STEP_DT: f32 = 1.0 / 60.0;
pub const CONNECTING: &str = "Connecting...";

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Incoming {
    Lobby { code: String, map: MapKind, civs: Vec<Civ>, you: usize },
    Start { seed: u64, map: MapKind, civs: Vec<Civ>, you: u32 },
    Turn { o: Vec<(u32, serde_json::Value)> },
    Error { msg: String },
    Drift,
}

#[derive(Clone, Debug)]
pub struct Lobby {
    pub code: String,
    pub map: MapKind,
    pub civs: Vec<Civ>,
    pub you: usize,
}

#[derive(Default)]
pub struct Net {
    pub lobby: Option<Lobby>,
    pub message: String,
    /// Sent as soon as the connection opens.
    greeting: Option<String>,
    turns: VecDeque<Vec<(u32, serde_json::Value)>>,
    step: u32,
    turn_no: u32,
    clock: f32,
    buffering: bool,
}

impl Net {
    pub fn create(map: MapKind, civ: Civ) -> Self {
        Self::connect(serde_json::json!({ "t": "create", "map": map, "civ": civ }))
    }

    pub fn join(code: &str, civ: Civ) -> Self {
        Self::connect(serde_json::json!({ "t": "join", "code": code, "civ": civ }))
    }

    fn connect(greeting: serde_json::Value) -> Self {
        socket::open();
        let mut net = Self::default();
        net.greeting = Some(greeting.to_string());
        net.message = CONNECTING.to_string();
        net.buffering = true;
        net
    }

    pub fn set_civ(&self, civ: Civ) {
        socket::send(&serde_json::json!({ "t": "civ", "civ": civ }).to_string());
    }

    pub fn begin(&self) {
        socket::send(r#"{"t":"begin"}"#);
    }

    /// Reads the mail. Returns a new game when the host starts the match, and
    /// whether the connection is still alive.
    pub fn poll(&mut self, game: &mut Game) -> (Option<Game>, bool) {
        let state = socket::state();
        if state == socket::OPEN {
            if let Some(hello) = self.greeting.take() {
                socket::send(&hello);
            }
        }
        let mut started = None;
        while let Some(text) = socket::recv() {
            match serde_json::from_str(&text) {
                Ok(Incoming::Lobby { code, map, civs, you }) => {
                    self.message.clear();
                    self.lobby = Some(Lobby { code, map, civs, you });
                }
                Ok(Incoming::Start { seed, map, civs, you }) => {
                    started = Some(Game::new_multiplayer(seed, map, &civs, you));
                }
                Ok(Incoming::Turn { o }) => self.turns.push_back(o),
                Ok(Incoming::Error { msg }) => self.message = msg,
                Ok(Incoming::Drift) => game.notify_error("The players' games no longer match"),
                Err(_) => {}
            }
        }
        (started, state != socket::CLOSED)
    }

    /// Sends the player's orders and plays the turns that have arrived.
    pub fn advance(&mut self, game: &mut Game, dt: f32) {
        for order in game.outbox.iter_mut().flat_map(|o| o.drain(..)) {
            socket::send(&serde_json::json!({ "t": "order", "o": order }).to_string());
        }
        // Keep a turn in hand so that small network hiccups do not show, and
        // run faster to catch up after a long one (or a hidden tab).
        let behind = self.turns.len();
        if self.buffering && behind < 2 {
            return;
        }
        self.buffering = false;
        self.clock += dt / STEP_DT * (1.0 + behind.saturating_sub(3) as f32 * 0.25);
        self.clock = self.clock.min(240.0);
        while self.clock >= 1.0 {
            if self.step == 0 {
                let Some(turn) = self.turns.pop_front() else {
                    self.buffering = true;
                    self.clock = 0.0;
                    return;
                };
                for (who, order) in turn {
                    // Nonsense is skipped, and by every player alike.
                    if let Ok(order) = serde_json::from_value::<Order>(order) {
                        game.apply_order(who, order);
                    }
                }
            }
            game.update(STEP_DT);
            self.clock -= 1.0;
            self.step = (self.step + 1) % STEPS;
            if self.step == 0 {
                self.turn_no += 1;
                if self.turn_no % 50 == 0 && game.outcome.is_none() {
                    let hash = serde_json::json!({ "t": "hash", "n": self.turn_no, "h": game.checksum() });
                    socket::send(&hash.to_string());
                }
            }
        }
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        socket::close();
    }
}

/// Game code from an invitation link (`?room=123456`).
pub fn invited_room() -> Option<String> {
    socket::room().filter(|r| r.len() == 6 && r.bytes().all(|b| b.is_ascii_digit()))
}

pub use socket::{AVAILABLE, copy_invite};

#[cfg(target_arch = "wasm32")]
mod socket {
    pub const AVAILABLE: bool = true;
    pub const CLOSED: i32 = 0;
    pub const OPEN: i32 = 2;

    mod js {
        unsafe extern "C" {
            pub fn aoe_ws_open();
            pub fn aoe_ws_close();
            pub fn aoe_ws_state() -> i32;
            pub fn aoe_ws_send(ptr: *const u8, len: usize);
            pub fn aoe_ws_recv(ptr: *mut u8, max: usize) -> i32;
            pub fn aoe_room(ptr: *mut u8, max: usize) -> i32;
            pub fn aoe_copy_invite(ptr: *const u8, len: usize);
        }
    }

    pub fn open() {
        unsafe { js::aoe_ws_open() }
    }

    pub fn close() {
        unsafe { js::aoe_ws_close() }
    }

    pub fn state() -> i32 {
        unsafe { js::aoe_ws_state() }
    }

    pub fn send(text: &str) {
        unsafe { js::aoe_ws_send(text.as_ptr(), text.len()) }
    }

    /// Asks for the length first, then for the text itself.
    fn read(f: unsafe extern "C" fn(*mut u8, usize) -> i32) -> Option<String> {
        let need = unsafe { f(std::ptr::null_mut(), 0) };
        if need <= 0 {
            return None;
        }
        let mut buf = vec![0u8; need as usize];
        unsafe { f(buf.as_mut_ptr(), buf.len()) };
        String::from_utf8(buf).ok()
    }

    pub fn recv() -> Option<String> {
        read(js::aoe_ws_recv)
    }

    pub fn room() -> Option<String> {
        read(js::aoe_room)
    }

    pub fn copy_invite(code: &str) {
        unsafe { js::aoe_copy_invite(code.as_ptr(), code.len()) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod socket {
    pub const AVAILABLE: bool = false;
    pub const CLOSED: i32 = 0;
    pub const OPEN: i32 = 2;

    pub fn open() {}
    pub fn close() {}
    pub fn state() -> i32 {
        CLOSED
    }
    pub fn send(_: &str) {}
    pub fn recv() -> Option<String> {
        None
    }
    pub fn room() -> Option<String> {
        None
    }
    pub fn copy_invite(_: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_play_on_the_fixed_clock_and_skip_nonsense() {
        let mut g = Game::new_multiplayer(3, MapKind::Lakes, &[Civ::Franks, Civ::Britons], 1);
        let mut net = Net::default();
        net.buffering = true;
        let orders: Incoming =
            serde_json::from_str(r#"{"t":"turn","o":[[0,"Rubbish"],[7,"Resign"],[0,"Resign"]]}"#).unwrap();
        let Incoming::Turn { o } = orders else { panic!("not a turn") };
        net.turns.push_back(Vec::new());
        net.advance(&mut g, 0.05);
        assert_eq!(g.time, 0.0, "waits for a turn in hand");
        net.turns.push_back(o);
        for _ in 0..20 {
            net.advance(&mut g, 0.02);
        }
        assert!((g.time - 0.1).abs() < 0.02, "played {}s", g.time);
        assert_eq!(g.outcome, Some(crate::game::Outcome::Victory));
    }
}
