//! Moving a document (the layout library, an edited layout) over the session.
//!
//! Input never needs this: a lost input packet is corrected by the next one.
//! A layout is several kilobytes and has to arrive whole, so it is cut into
//! parts, each acknowledgement says which have arrived, and the rest are resent.
//!
//! Pure state, like the rest of this crate: the caller owns the socket and the
//! clock, which is what lets loss and reordering be tested without either.

/// Payload carried by one LAYOUT_PART. Keeps the datagram inside every
/// ordinary MTU, so it is never fragmented.
pub const PART_PAYLOAD: usize = 1000;
/// Largest document either side accepts. A full library is around 60 KB; this
/// bounds what a paired but misbehaving peer can make the other side hold.
pub const MAX_DOCUMENT: usize = 512 * 1024;
pub const MAX_PARTS: u16 = MAX_DOCUMENT.div_ceil(PART_PAYLOAD) as u16;

/// Parts in flight before an acknowledgement is needed. Small, because these
/// share the socket with 250 input packets a second.
const WINDOW: u16 = 8;
const RESEND_AFTER_MS: u64 = 120;
/// Give up after this many silent resends (about three seconds). A session
/// whose peer stops answering is dropped by the watchdog well before that.
const MAX_RESENDS: u32 = 25;

/// A document on its way out.
pub struct Outgoing {
    id: u32,
    data: Vec<u8>,
    /// Parts the receiver is known to have, one flag each.
    held: Vec<bool>,
    /// Everything before this has arrived.
    acked: u16,
    /// Everything before this has been sent at least once.
    sent: u16,
    last_activity_ms: u64,
    resends: u32,
}

impl Outgoing {
    /// `None` if the document is empty or too large to be accepted.
    pub fn new(id: u32, data: Vec<u8>, now_ms: u64) -> Option<Self> {
        if data.is_empty() || data.len() > MAX_DOCUMENT {
            return None;
        }
        Some(Self {
            id,
            held: vec![false; data.len().div_ceil(PART_PAYLOAD)],
            data,
            acked: 0,
            sent: 0,
            last_activity_ms: now_ms,
            resends: 0,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn count(&self) -> u16 {
        self.held.len() as u16
    }

    pub fn is_done(&self) -> bool {
        self.acked >= self.count()
    }

    pub fn has_failed(&self) -> bool {
        self.resends > MAX_RESENDS
    }

    /// Which parts to put on the wire now.
    pub fn poll(&mut self, now_ms: u64) -> Vec<u16> {
        if self.is_done() || self.has_failed() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.sent > self.acked && now_ms.saturating_sub(self.last_activity_ms) >= RESEND_AFTER_MS
        {
            // Only what is missing. Resending the whole window would repeat
            // the same burst, and a loss pattern that lined up with it would
            // drop the same part every time.
            out.extend((self.acked..self.sent).filter(|&i| !self.held[i as usize]));
            self.resends += 1;
        }
        let end = self.acked.saturating_add(WINDOW).min(self.count());
        if end > self.sent {
            out.extend(self.sent..end);
            self.sent = end;
        }
        if !out.is_empty() {
            self.last_activity_ms = now_ms;
        }
        out
    }

    pub fn part(&self, index: u16) -> &[u8] {
        let start = index as usize * PART_PAYLOAD;
        &self.data[start..(start + PART_PAYLOAD).min(self.data.len())]
    }

    /// What the receiver has: every part before `next`, and part
    /// `next + 1 + i` for each bit `i` of `beyond`.
    pub fn on_ack(&mut self, id: u32, next: u16, beyond: u16, now_ms: u64) {
        if id != self.id || next < self.acked || next > self.count() {
            return;
        }
        let mut news = next > self.acked;
        self.acked = next;
        self.sent = self.sent.max(next);
        for i in 0..16u16 {
            let part = next as usize + 1 + i as usize;
            // Nothing can have arrived that was never sent.
            if beyond & (1 << i) != 0 && part < self.sent as usize && !self.held[part] {
                self.held[part] = true;
                news = true;
            }
        }
        if news {
            self.last_activity_ms = now_ms;
            self.resends = 0;
        }
    }
}

/// What to do about a part that arrived.
#[derive(Debug, PartialEq, Eq)]
pub enum Received {
    /// Older than something already seen, or self-contradictory. Say nothing.
    Ignored,
    /// Acknowledge with `next` and `beyond`; see [`Outgoing::on_ack`].
    Ack(u16, u16),
    /// The last missing part: acknowledge with `next` (and nothing beyond),
    /// and here is the whole document.
    Complete(u16, Vec<u8>),
}

/// Reassembles documents arriving from the peer, one at a time.
///
/// Ids only go up. A newer document replaces an unfinished older one, so a
/// stream of edits always ends on the latest; and a finished one is never
/// delivered twice, however often its parts are resent or replayed.
#[derive(Default)]
pub struct Incoming {
    id: u32,
    parts: Vec<Option<Vec<u8>>>,
    /// Count of the last completed document, for re-acknowledging it when the
    /// final ack was the datagram that got lost.
    completed: Option<(u32, u16)>,
}

impl Incoming {
    pub fn on_part(&mut self, id: u32, index: u16, count: u16, payload: &[u8]) -> Received {
        let shape_ok = count > 0
            && count <= MAX_PARTS
            && index < count
            && !payload.is_empty()
            && payload.len() <= PART_PAYLOAD
            // Only the last part may be short; anything else would leave a hole.
            && (index + 1 == count || payload.len() == PART_PAYLOAD);
        if !shape_ok {
            return Received::Ignored;
        }
        if let Some((done, n)) = self.completed {
            if id == done {
                return Received::Ack(n, 0);
            }
            if id < done {
                return Received::Ignored;
            }
        }
        if id < self.id {
            return Received::Ignored;
        }
        if id > self.id || self.parts.is_empty() {
            self.id = id;
            self.parts = vec![None; count as usize];
        }
        if self.parts.len() != count as usize {
            return Received::Ignored;
        }
        let slot = &mut self.parts[index as usize];
        if slot.is_none() {
            *slot = Some(payload.to_vec());
        }

        let next = self.parts.iter().take_while(|p| p.is_some()).count() as u16;
        if next < count {
            let beyond = (0..16u16)
                .filter(|&i| {
                    matches!(
                        self.parts.get(next as usize + 1 + i as usize),
                        Some(Some(_))
                    )
                })
                .fold(0, |bits, i| bits | 1 << i);
            return Received::Ack(next, beyond);
        }
        let whole = self.parts.drain(..).flatten().flatten().collect();
        self.completed = Some((id, count));
        Received::Complete(next, whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 7 % 251) as u8).collect()
    }

    /// Run a transfer over a link that drops what `lose` says to drop.
    fn run(data: &[u8], mut lose: impl FnMut(u32) -> bool, reverse: bool) -> (Vec<Vec<u8>>, u64) {
        let mut out = Outgoing::new(1, data.to_vec(), 0).unwrap();
        let mut inc = Incoming::default();
        let mut got = Vec::new();
        let mut n = 0u32;
        let mut now = 0u64;
        while !out.is_done() && !out.has_failed() {
            let mut burst = out.poll(now);
            if reverse {
                burst.reverse();
            }
            for i in burst {
                n += 1;
                if lose(n) {
                    continue;
                }
                let (next, beyond) = match inc.on_part(1, i, out.count(), out.part(i)) {
                    Received::Ignored => continue,
                    Received::Ack(k, b) => (k, b),
                    Received::Complete(k, whole) => {
                        got.push(whole);
                        (k, 0)
                    }
                };
                n += 1;
                if !lose(n) {
                    out.on_ack(1, next, beyond, now);
                }
            }
            now += 10;
        }
        (got, now)
    }

    #[test]
    fn a_document_arrives_whole_at_every_awkward_size() {
        for n in [1, 999, 1000, 1001, 8000, 8001, 60_000] {
            let d = doc(n);
            assert_eq!(run(&d, |_| false, false).0, vec![d], "size {n}");
        }
    }

    #[test]
    fn loss_and_reordering_are_repaired_and_delivered_once() {
        let d = doc(47_321);
        assert_eq!(run(&d, |n| n % 3 == 0, false).0, vec![d.clone()]);
        assert_eq!(run(&d, |_| false, true).0, vec![d.clone()]);
        assert_eq!(run(&d, |n| n % 4 == 1, true).0, vec![d]);
    }

    /// Every regular pattern of loss, because a sender that repeats itself can
    /// fall into step with one and never get the same part through.
    #[test]
    fn no_regular_loss_pattern_can_starve_a_transfer() {
        let d = doc(20_500);
        // Not 1 in 2: parts and acks alternate, so that loses every ack, and
        // nothing can work over a link that never answers.
        for every in 3..=20 {
            for phase in 0..every {
                for reverse in [false, true] {
                    let (got, _) = run(&d, |n| n % every == phase, reverse);
                    assert_eq!(got.len(), 1, "1 in {every}, phase {phase}, {reverse}");
                    assert_eq!(got[0], d);
                }
            }
        }
    }

    #[test]
    fn a_dead_link_gives_up_instead_of_sending_forever() {
        let (got, took) = run(&doc(5000), |_| true, false);
        assert!(got.is_empty());
        assert!(took < 5_000, "gave up after {took} ms");
    }

    #[test]
    fn a_newer_document_replaces_an_unfinished_one() {
        let mut inc = Incoming::default();
        let a = doc(1500);
        assert_eq!(inc.on_part(1, 0, 2, &a[..1000]), Received::Ack(1, 0));
        assert_eq!(
            inc.on_part(2, 0, 1, b"new"),
            Received::Complete(1, b"new".to_vec())
        );
        // The tail of the old one is too late to matter.
        assert_eq!(inc.on_part(1, 1, 2, &a[1000..]), Received::Ignored);
    }

    #[test]
    fn a_replayed_document_is_acknowledged_but_never_delivered_again() {
        let mut inc = Incoming::default();
        assert!(matches!(
            inc.on_part(5, 0, 1, b"x"),
            Received::Complete(1, _)
        ));
        assert_eq!(inc.on_part(5, 0, 1, b"x"), Received::Ack(1, 0));
        assert_eq!(inc.on_part(4, 0, 1, b"x"), Received::Ignored);
    }

    #[test]
    fn nonsense_shapes_are_ignored() {
        let mut inc = Incoming::default();
        assert_eq!(inc.on_part(1, 0, 0, b"x"), Received::Ignored);
        assert_eq!(inc.on_part(1, 2, 2, b"x"), Received::Ignored);
        assert_eq!(inc.on_part(1, 0, MAX_PARTS + 1, b"x"), Received::Ignored);
        assert_eq!(inc.on_part(1, 0, 1, b""), Received::Ignored);
        assert_eq!(inc.on_part(1, 0, 2, b"short"), Received::Ignored);
        // A part count that changes mid-document.
        assert_eq!(inc.on_part(1, 0, 3, &doc(1000)), Received::Ack(1, 0));
        assert_eq!(inc.on_part(1, 1, 2, b"x"), Received::Ignored);
        assert!(Outgoing::new(1, Vec::new(), 0).is_none());
        assert!(Outgoing::new(1, vec![0; MAX_DOCUMENT + 1], 0).is_none());
    }
}
