//! Mail handed from one Vault straight to another: what is said, in what
//! form, and how much of it a Vault will hold. Nothing here touches a
//! network; `delivery` sends and receives.
//!
//! Two Vaults that are both open hand sealed mail over directly, on the
//! public network, and Flowsta's mailbox carries it only when one is
//! closed. Three things are said beside the mail itself:
//!
//! * A **reach note**: where one device can be signalled, given to a
//!   person this identity already deals with. It names the one device
//!   that wrote it and no other, so nobody learns of a device that has
//!   not written to them.
//! * A **receipt**: the mail was kept. Said only once it is.
//! * **Parts**, for mail too large for one signal.
//!
//! A reach note and a receipt are not signed. Each is put in a box
//! between the two identities' keys: the one it is for knows who it is
//! from, and has nothing to show anyone else, because either of the two
//! could have made it. For the same reason each says inside who it is
//! from and who it is for: without that, one could be handed back to its
//! own writer as if the other had written it.

use lair_keystore_api::dependencies::sodoken;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// How far ahead of this device's clock a note or a receipt may be dated.
pub(crate) const AHEAD_MS: u64 = 5 * 60 * 1000;
/// How long a reach note stands, at most. Any later mail carries a new one.
pub(crate) const NOTE_LASTS_MS: u64 = 90 * 24 * 60 * 60 * 1000;
/// How old a receipt may be when it arrives.
pub(crate) const RECEIPT_WITHIN_MS: u64 = 10 * 60 * 1000;
/// The most one signal carries of a mail. A signal holds 1 MiB at most.
pub(crate) const PART_BYTES: usize = 900 * 1024;
/// The most parts a mail is sent in; larger mail goes to the mailbox.
pub(crate) const MAX_PARTS: usize = 3;
/// The largest mail handed over directly: no more than the mailbox takes
/// (three million characters of base64), so anything sent this way could
/// have gone that way too.
pub(crate) const MAX_MAIL_BYTES: usize = 2_200_000;
/// The most devices whose unfinished mail is held at once.
pub(crate) const HELD_DEVICES: usize = 16;
/// The most unfinished mail held for one device that signals, and in all.
pub(crate) const HELD_FOR_ONE: usize = MAX_PARTS * PART_BYTES;
pub(crate) const HELD_IN_ALL: usize = 4 * HELD_FOR_ONE;
/// How long the parts of a mail are waited for.
pub(crate) const PARTS_WITHIN_MS: u64 = 2 * 60 * 1000;
/// The bytes of a grant's secret.
pub(crate) const SECRET_BYTES: usize = 64;

const NONCE: usize = sodoken::crypto_box::XSALSA_NONCEBYTES;
const MAC: usize = sodoken::crypto_box::XSALSA_MACBYTES;
const NOTE: &str = "flowsta-reach-note:v1";
const RECEIPT: &str = "flowsta-mail-receipt:v1";
/// What every signal of this kind begins with.
const FRAME: &[u8; 4] = b"FLM1";
const FRAME_PART: u8 = 1;
const FRAME_RECEIPT: u8 = 2;

fn curve_keys(seed: &[u8; 32], other: &[u8; 32]) -> Option<([u8; 32], [u8; 32])> {
    let mut to = [0u8; 32];
    sodoken::sign::pk_to_curve25519(&mut to, other).ok()?;
    let secret = ed25519_dalek::SigningKey::from_bytes(seed).to_scalar_bytes();
    Some((secret, to))
}

fn public_of(seed: &[u8; 32]) -> [u8; 32] {
    ed25519_dalek::SigningKey::from_bytes(seed).verifying_key().to_bytes()
}

/// Puts `plain` in a box from the identity whose seed this is to another
/// identity: a fresh nonce, then the box.
fn boxed(seed: &[u8; 32], to: &[u8; 32], plain: &[u8]) -> Option<Vec<u8>> {
    let (mut secret, to) = curve_keys(seed, to)?;
    let mut nonce = [0u8; NONCE];
    sodoken::random::randombytes_buf(&mut nonce).ok()?;
    let mut out = vec![0u8; NONCE + plain.len() + MAC];
    out[..NONCE].copy_from_slice(&nonce);
    let made = sodoken::crypto_box::xsalsa_easy(&mut out[NONCE..], plain, &nonce, &to, &secret).is_ok();
    secret.fill(0);
    made.then_some(out)
}

/// Opens a box that the identity `from` made for the identity whose seed this is.
fn unboxed(seed: &[u8; 32], from: &[u8; 32], bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < NONCE + MAC {
        return None;
    }
    let (mut secret, from) = curve_keys(seed, from)?;
    let nonce: [u8; NONCE] = bytes[..NONCE].try_into().ok()?;
    let mut plain = vec![0u8; bytes.len() - NONCE - MAC];
    let opened = sodoken::crypto_box::xsalsa_open_easy(&mut plain, &bytes[NONCE..], &nonce, &from, &secret).is_ok();
    secret.fill(0);
    opened.then_some(plain)
}

/// Where one device of an identity can be signalled.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub(crate) struct ReachNote {
    /// The device's key on the public network, as text.
    pub device: String,
    /// The secret its grant asks for, in hex.
    pub secret: String,
    /// When it was written, and when it ends, in milliseconds since 1970.
    pub at: u64,
    pub until: u64,
}

/// Never shows the secret: a note may be named in a log line.
impl std::fmt::Debug for ReachNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ReachNote {{ device: {}, at: {}, until: {} }}", self.device, self.at, self.until)
    }
}

#[derive(Serialize, Deserialize)]
struct Said<T> {
    says: String,
    from: String,
    to: String,
    #[serde(flatten)]
    what: T,
}

fn plain_device(device: &str) -> bool {
    (40..=80).contains(&device.len()) && device.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

impl ReachNote {
    /// A note for this device, written now.
    pub(crate) fn new(device: &str, secret: &[u8; SECRET_BYTES], now: u64) -> Self {
        ReachNote { device: device.to_string(), secret: hex::encode(secret), at: now, until: now.saturating_add(NOTE_LASTS_MS) }
    }

    /// The grant's secret, where the note holds one.
    pub(crate) fn secret_bytes(&self) -> Option<[u8; SECRET_BYTES]> {
        hex::decode(&self.secret).ok()?.try_into().ok()
    }

    /// Whether the note can be used at this moment.
    pub(crate) fn stands(&self, now: u64) -> bool {
        self.at <= now.saturating_add(AHEAD_MS) && now < self.until && self.until <= self.at.saturating_add(NOTE_LASTS_MS) && plain_device(&self.device) && self.secret_bytes().is_some()
    }

    /// The note in a box for one identity.
    pub(crate) fn boxed_for(&self, seed: &[u8; 32], to: &[u8; 32]) -> Option<Vec<u8>> {
        let said = Said { says: NOTE.into(), from: hex::encode(public_of(seed)), to: hex::encode(to), what: self.clone() };
        boxed(seed, to, &serde_json::to_vec(&said).ok()?)
    }

    /// A note the identity `from` wrote for the identity whose seed this
    /// is: `None` for anything else, for one that does not stand now, and
    /// for one written to somebody else or by somebody else. None is read
    /// from an identity to itself: its own devices know one another.
    ///
    /// Whoever keeps notes keeps, for each device, the one written last:
    /// an older note that arrives later (mail delivered again) never
    /// replaces a newer one.
    pub(crate) fn read(seed: &[u8; 32], from: &[u8; 32], bytes: &[u8], now: u64) -> Option<Self> {
        if *from == public_of(seed) {
            return None;
        }
        let said: Said<ReachNote> = serde_json::from_slice(&unboxed(seed, from, bytes)?).ok()?;
        (said.says == NOTE && said.from == hex::encode(from) && said.to == hex::encode(public_of(seed)) && said.what.stands(now)).then_some(said.what)
    }
}

/// The hash a receipt names a mail by: of the sealed bytes as sent, which
/// differ each time the same mail is sealed.
pub(crate) fn mail_hash(sealed: &[u8]) -> [u8; 32] {
    Sha256::digest(sealed).into()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct ReceiptSaid {
    mail: String,
    device: String,
    at: u64,
}

/// "This mail is kept", from the identity whose seed this is to the
/// identity that sent it; `device` is the device that kept it.
pub(crate) fn receipt_for(seed: &[u8; 32], to: &[u8; 32], sealed: &[u8], device: &str, now: u64) -> Option<Vec<u8>> {
    let said = Said { says: RECEIPT.into(), from: hex::encode(public_of(seed)), to: hex::encode(to), what: ReceiptSaid { mail: hex::encode(mail_hash(sealed)), device: device.to_string(), at: now } };
    boxed(seed, to, &serde_json::to_vec(&said).ok()?)
}

/// Whether these bytes are the receipt for this mail: written by the
/// identity it was sent to, for this identity, about these sealed bytes,
/// by the device that was signalled (`came_from` is the key the signal
/// arrived from), and not long ago.
pub(crate) fn receipt_holds(seed: &[u8; 32], sent_to: &[u8; 32], bytes: &[u8], sealed: &[u8], signalled: &str, came_from: &str, now: u64) -> bool {
    if *sent_to == public_of(seed) {
        return false;
    }
    let Some(said) = unboxed(seed, sent_to, bytes).and_then(|plain| serde_json::from_slice::<Said<ReceiptSaid>>(&plain).ok()) else { return false };
    said.says == RECEIPT
        && said.from == hex::encode(sent_to)
        && said.to == hex::encode(public_of(seed))
        && said.what.mail == hex::encode(mail_hash(sealed))
        && said.what.device == signalled
        && came_from == signalled
        && said.what.at <= now.saturating_add(AHEAD_MS)
        && said.what.at.saturating_add(RECEIPT_WITHIN_MS) > now
}

/// What a signal of this kind holds.
#[derive(Debug, PartialEq)]
pub(crate) enum Frame {
    /// One part of a mail: the whole's hash, which part, of how many.
    Part { whole: [u8; 32], index: u8, count: u8, bytes: Vec<u8> },
    /// A receipt, still in its box.
    Receipt(Vec<u8>),
}

/// How large a part of a mail of this size is. A test run sends every
/// mail in several parts (`VAULT_TEST_MAIL_PARTS`, 2 or 3), so the path
/// a large mail takes is walked by small ones.
fn part_bytes(whole: usize) -> usize {
    #[cfg(debug_assertions)]
    if let Some(parts) = std::env::var("VAULT_TEST_MAIL_PARTS").ok().and_then(|parts| parts.parse::<usize>().ok()).filter(|parts| (2..=MAX_PARTS).contains(parts)) {
        return whole.div_ceil(parts).clamp(1, PART_BYTES);
    }
    let _ = whole;
    PART_BYTES
}

/// The signals a sealed mail is sent as; `None` when it is too large to
/// be handed over directly, or empty.
pub(crate) fn frames_of(sealed: &[u8]) -> Option<Vec<Vec<u8>>> {
    if sealed.is_empty() || sealed.len() > MAX_MAIL_BYTES {
        return None;
    }
    let whole = mail_hash(sealed);
    let parts: Vec<&[u8]> = sealed.chunks(part_bytes(sealed.len())).collect();
    let count = parts.len() as u8;
    Some(parts.iter().enumerate().map(|(index, part)| {
        let mut frame = Vec::with_capacity(FRAME.len() + 35 + part.len());
        frame.extend_from_slice(FRAME);
        frame.push(FRAME_PART);
        frame.extend_from_slice(&whole);
        frame.extend_from_slice(&[index as u8, count]);
        frame.extend_from_slice(part);
        frame
    }).collect())
}

/// The signal a receipt is sent as.
pub(crate) fn receipt_frame(receipt: &[u8]) -> Vec<u8> {
    [FRAME.as_slice(), &[FRAME_RECEIPT], receipt].concat()
}

/// Reads a signal: `None` for anything that is not one of these.
pub(crate) fn read_frame(signal: &[u8]) -> Option<Frame> {
    let rest = signal.strip_prefix(FRAME.as_slice())?;
    let (kind, rest) = rest.split_first()?;
    match *kind {
        FRAME_RECEIPT if !rest.is_empty() && rest.len() <= 4096 => Some(Frame::Receipt(rest.to_vec())),
        FRAME_PART if rest.len() > 34 => {
            let whole: [u8; 32] = rest[..32].try_into().ok()?;
            let (index, count, bytes) = (rest[32], rest[33], &rest[34..]);
            (count >= 1 && count as usize <= MAX_PARTS && index < count && bytes.len() <= PART_BYTES).then(|| Frame::Part { whole, index, count, bytes: bytes.to_vec() })
        }
        _ => None,
    }
}

struct Unfinished {
    from: String,
    whole: [u8; 32],
    count: u8,
    parts: Vec<Option<Vec<u8>>>,
    began: u64,
}

impl Unfinished {
    fn held(&self) -> usize {
        self.parts.iter().flatten().map(Vec::len).sum()
    }
}

/// The parts of mail that have arrived and whose rest is waited for. One
/// unfinished mail per device that signals; a bound on how many devices'
/// mail is held, on how much for one device and on how much in all;
/// parts not completed in time are let go. Whoever comes first is kept:
/// a device never has its unfinished mail pushed out by another's.
///
/// `from` is the key the conductor says a signal came from, never
/// anything read out of the signal.
#[derive(Default)]
pub(crate) struct Arriving {
    unfinished: Vec<Unfinished>,
}

impl Arriving {
    /// How much is held now.
    pub(crate) fn held(&self) -> usize {
        self.unfinished.iter().map(Unfinished::held).sum()
    }

    /// Takes one part that arrived from a device; gives the whole sealed
    /// mail once every part is here and they are the mail their hash
    /// says. A part that fits nothing, or would go past a bound, is let
    /// go, and the sender's mail then goes to the mailbox.
    pub(crate) fn take(&mut self, from: &str, whole: [u8; 32], index: u8, count: u8, bytes: Vec<u8>, now: u64) -> Option<Vec<u8>> {
        self.unfinished.retain(|one| one.began.saturating_add(PARTS_WITHIN_MS) > now && one.began <= now.saturating_add(AHEAD_MS));
        if count == 0 || count as usize > MAX_PARTS || index >= count || bytes.is_empty() || bytes.len() > PART_BYTES || !plain_device(from) {
            return None;
        }
        if count == 1 {
            // A device sends one mail at a time: what it had begun is let go.
            self.unfinished.retain(|one| one.from != from);
            return (mail_hash(&bytes) == whole).then_some(bytes);
        }
        // A device sends one mail at a time: parts of another replace what it had begun.
        if !self.unfinished.iter().any(|one| one.from == from && one.whole == whole && one.count == count) {
            self.unfinished.retain(|one| one.from != from);
            if self.unfinished.len() >= HELD_DEVICES {
                return None;
            }
            self.unfinished.push(Unfinished { from: from.to_string(), whole, count, parts: vec![None; count as usize], began: now });
        }
        let others: usize = self.unfinished.iter().filter(|one| one.from != from).map(Unfinished::held).sum();
        let at = self.unfinished.iter().position(|one| one.from == from)?;
        let one = &mut self.unfinished[at];
        if one.parts[index as usize].is_none() {
            // The part that makes a mail whole is taken though the bound in all
            // is reached: it frees what the device held, and without it whoever
            // came first could never finish while others filled the rest.
            let last = one.parts.iter().filter(|part| part.is_none()).count() == 1;
            if one.held() + bytes.len() > HELD_FOR_ONE || (!last && others + one.held() + bytes.len() > HELD_IN_ALL) {
                self.unfinished.remove(at);
                return None;
            }
            one.parts[index as usize] = Some(bytes);
        }
        if one.parts.iter().any(Option::is_none) {
            return None;
        }
        let done = self.unfinished.remove(at);
        let sealed: Vec<u8> = done.parts.into_iter().flatten().flatten().collect();
        (mail_hash(&sealed) == whole).then_some(sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DANA: [u8; 32] = [1; 32];
    const SAM: [u8; 32] = [2; 32];
    const ERIN: [u8; 32] = [3; 32];
    const NOW: u64 = 1_800_000_000_000;
    const DEVICE: &str = "uhCAkq1p3mZ0c9tq2m3V5yJ8rN4wXb7LkQfHs6dPzT1uEoGiAaBcD";
    const OTHER: &str = "uhCAkZZp3mZ0c9tq2m3V5yJ8rN4wXb7LkQfHs6dPzT1uEoGiAaBcD";

    #[test]
    fn a_reach_note_is_read_only_by_who_it_is_for_and_only_as_from_who_wrote_it() {
        let note = ReachNote::new(DEVICE, &[7; SECRET_BYTES], NOW);
        let bytes = note.boxed_for(&DANA, &public_of(&SAM)).unwrap();
        assert_eq!(ReachNote::read(&SAM, &public_of(&DANA), &bytes, NOW), Some(note.clone()));
        assert_eq!(note.secret_bytes(), Some([7; SECRET_BYTES]));
        // Not by a third person, and not as from someone else.
        assert_eq!(ReachNote::read(&ERIN, &public_of(&DANA), &bytes, NOW), None);
        assert_eq!(ReachNote::read(&SAM, &public_of(&ERIN), &bytes, NOW), None);
        // Handed back to its writer as if the other had written it: the two share a key, and the note says who it is from.
        assert_eq!(ReachNote::read(&DANA, &public_of(&SAM), &bytes, NOW), None);
        // Two boxes of one note differ, and one byte changed opens nothing.
        assert_ne!(bytes, note.boxed_for(&DANA, &public_of(&SAM)).unwrap());
        let mut changed = bytes.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(ReachNote::read(&SAM, &public_of(&DANA), &changed, NOW), None);
        for short in [0, 1, NONCE, NONCE + MAC - 1] {
            assert_eq!(ReachNote::read(&SAM, &public_of(&DANA), &bytes[..short], NOW), None);
        }
        // What the box holds says who it is from, who it is for and what it is: each alone being wrong is enough to refuse it.
        let said = |says: &str, from: &[u8; 32], to: &[u8; 32]| boxed(&DANA, &public_of(&SAM), &serde_json::to_vec(&Said { says: says.into(), from: hex::encode(from), to: hex::encode(to), what: note.clone() }).unwrap()).unwrap();
        let reads = |bytes: &[u8]| ReachNote::read(&SAM, &public_of(&DANA), bytes, NOW).is_some();
        assert!(reads(&said(NOTE, &public_of(&DANA), &public_of(&SAM))));
        assert!(!reads(&said(RECEIPT, &public_of(&DANA), &public_of(&SAM))));
        assert!(!reads(&said(NOTE, &public_of(&ERIN), &public_of(&SAM))));
        assert!(!reads(&said(NOTE, &public_of(&DANA), &public_of(&ERIN))));
        // An identity writes none to itself, and a key that is no key is written to by nobody.
        assert_eq!(ReachNote::read(&DANA, &public_of(&DANA), &note.boxed_for(&DANA, &public_of(&DANA)).unwrap(), NOW), None);
        assert!(note.boxed_for(&DANA, &[0u8; 32]).is_none());
        // The key this file makes from a seed is the one the library makes: a box made with the library's opens here.
        let key = ed25519_dalek::SigningKey::from_bytes(&DANA);
        let mut whole = [0u8; 64];
        whole[..32].copy_from_slice(&DANA);
        whole[32..].copy_from_slice(&key.verifying_key().to_bytes());
        let (mut theirs, mut to) = ([0u8; 32], [0u8; 32]);
        sodoken::sign::sk_to_curve25519(&mut theirs, &whole).unwrap();
        sodoken::sign::pk_to_curve25519(&mut to, &public_of(&SAM)).unwrap();
        let plain = serde_json::to_vec(&Said { says: NOTE.into(), from: hex::encode(public_of(&DANA)), to: hex::encode(public_of(&SAM)), what: note.clone() }).unwrap();
        let mut made = vec![0u8; NONCE + plain.len() + MAC];
        sodoken::crypto_box::xsalsa_easy(&mut made[NONCE..], &plain, &[0u8; NONCE], &to, &theirs).unwrap();
        assert!(reads(&made));
    }

    #[test]
    fn a_reach_note_stands_for_ninety_days_and_never_from_ahead() {
        let read = |note: &ReachNote, now: u64| ReachNote::read(&SAM, &public_of(&DANA), &note.boxed_for(&DANA, &public_of(&SAM)).unwrap(), now).is_some();
        let note = ReachNote::new(DEVICE, &[7; SECRET_BYTES], NOW);
        assert!(read(&note, NOW) && read(&note, NOW + NOTE_LASTS_MS - 1) && !read(&note, NOW + NOTE_LASTS_MS));
        // A clock a little behind reads it; one far behind does not.
        assert!(read(&note, NOW - AHEAD_MS) && !read(&note, NOW - AHEAD_MS - 1));
        // One that says it lasts longer, names no device, or holds no secret is none.
        assert!(!read(&ReachNote { until: NOW + NOTE_LASTS_MS + 1, ..note.clone() }, NOW));
        assert!(!read(&ReachNote { device: "x".into(), ..note.clone() }, NOW));
        assert!(!read(&ReachNote { device: format!("{DEVICE}\n"), ..note.clone() }, NOW));
        assert!(!read(&ReachNote { secret: "00".into(), ..note.clone() }, NOW));
        assert!(!read(&ReachNote { until: NOW, ..note.clone() }, NOW) && !read(&ReachNote { at: NOW + 10, until: NOW + 5, ..note.clone() }, NOW + 5));
        for (len, reads) in [(39, false), (40, true), (80, true), (81, false)] {
            assert_eq!(read(&ReachNote { device: "u".repeat(len), ..note.clone() }, NOW), reads, "{len}");
        }
        // A log line never carries the secret.
        assert!(!format!("{note:?}").contains(&note.secret) && format!("{note:?}").contains(DEVICE));
        // A receipt is no reach note, though the same two wrote it.
        let receipt = receipt_for(&DANA, &public_of(&SAM), b"mail", DEVICE, NOW).unwrap();
        assert_eq!(ReachNote::read(&SAM, &public_of(&DANA), &receipt, NOW), None);
    }

    #[test]
    fn a_receipt_holds_for_one_mail_one_device_and_a_short_while() {
        let sealed = b"the sealed bytes as they were sent";
        // Sam's Vault kept it on this device and says so to Dana.
        let receipt = receipt_for(&SAM, &public_of(&DANA), sealed, DEVICE, NOW).unwrap();
        let holds = |bytes: &[u8], sealed: &[u8], signalled: &str, came_from: &str, now: u64| receipt_holds(&DANA, &public_of(&SAM), bytes, sealed, signalled, came_from, now);
        assert!(holds(&receipt, sealed, DEVICE, DEVICE, NOW));
        // Not for other bytes (the same mail sealed again), another device, or a signal from elsewhere.
        assert!(!holds(&receipt, b"the same mail sealed again", DEVICE, DEVICE, NOW));
        assert!(!holds(&receipt, sealed, OTHER, OTHER, NOW));
        assert!(!holds(&receipt, sealed, DEVICE, OTHER, NOW));
        // Not long after, and not from ahead.
        assert!(holds(&receipt, sealed, DEVICE, DEVICE, NOW + RECEIPT_WITHIN_MS - 1) && !holds(&receipt, sealed, DEVICE, DEVICE, NOW + RECEIPT_WITHIN_MS));
        assert!(holds(&receipt, sealed, DEVICE, DEVICE, NOW - AHEAD_MS) && !holds(&receipt, sealed, DEVICE, DEVICE, NOW - AHEAD_MS - 1));
        // Not one a third person wrote, nor one Dana wrote herself and had handed back, nor a reach note.
        assert!(!holds(&receipt_for(&ERIN, &public_of(&DANA), sealed, DEVICE, NOW).unwrap(), sealed, DEVICE, DEVICE, NOW));
        assert!(!holds(&receipt_for(&DANA, &public_of(&SAM), sealed, DEVICE, NOW).unwrap(), sealed, DEVICE, DEVICE, NOW));
        assert!(!holds(&ReachNote::new(DEVICE, &[7; SECRET_BYTES], NOW).boxed_for(&SAM, &public_of(&DANA)).unwrap(), sealed, DEVICE, DEVICE, NOW));
        assert!(!holds(b"", sealed, DEVICE, DEVICE, NOW));
    }

    #[test]
    fn mail_goes_in_up_to_three_parts_and_comes_together_in_any_order() {
        let mail = |len: usize| (0..len).map(|at| (at * 31 % 251) as u8).collect::<Vec<u8>>();
        assert_eq!(frames_of(&[]), None);
        assert_eq!(frames_of(&mail(MAX_MAIL_BYTES + 1)), None, "too large to hand over: it goes to the mailbox");
        assert!(MAX_MAIL_BYTES <= MAX_PARTS * PART_BYTES && MAX_MAIL_BYTES.div_ceil(3) * 4 <= 3_000_000, "what is handed over would have fitted the mailbox");
        for (len, parts) in [(1, 1), (PART_BYTES, 1), (PART_BYTES + 1, 2), (MAX_MAIL_BYTES, 3)] {
            let sealed = mail(len);
            let frames = frames_of(&sealed).unwrap();
            assert_eq!(frames.len(), parts);
            assert!(frames.iter().all(|frame| frame.len() <= 1024 * 1024), "each fits one signal");
            // In order, and backwards.
            for backwards in [false, true] {
                let mut arriving = Arriving::default();
                let mut order: Vec<&Vec<u8>> = frames.iter().collect();
                if backwards {
                    order.reverse();
                }
                let mut whole = None;
                for frame in order {
                    let Some(Frame::Part { whole: hash, index, count, bytes }) = read_frame(frame) else { panic!("not a part") };
                    assert!(whole.is_none());
                    whole = arriving.take(DEVICE, hash, index, count, bytes, NOW);
                }
                assert_eq!(whole.as_deref(), Some(sealed.as_slice()));
                assert_eq!(arriving.held(), 0);
            }
        }
    }

    #[test]
    fn parts_that_do_not_make_their_mail_are_let_go_and_nothing_is_held_past_its_bounds() {
        let mail = |seed: u8, len: usize| (0..len).map(|at| (at as u8).wrapping_mul(seed)).collect::<Vec<u8>>();
        let parts = |sealed: &[u8]| frames_of(sealed).unwrap().iter().map(|frame| match read_frame(frame) { Some(Frame::Part { whole, index, count, bytes }) => (whole, index, count, bytes), _ => panic!("not a part") }).collect::<Vec<_>>();
        let sealed = mail(3, 2 * PART_BYTES + 10);
        let all = parts(&sealed);
        // The same part twice is one part; a part changed on the way makes no mail.
        let mut arriving = Arriving::default();
        assert_eq!(arriving.take(DEVICE, all[0].0, 0, 3, all[0].3.clone(), NOW), None);
        assert_eq!(arriving.take(DEVICE, all[0].0, 0, 3, all[0].3.clone(), NOW), None);
        assert_eq!(arriving.held(), PART_BYTES);
        let mut changed = all[1].3.clone();
        changed[0] ^= 1;
        assert_eq!(arriving.take(DEVICE, all[0].0, 1, 3, changed, NOW), None);
        assert_eq!(arriving.take(DEVICE, all[0].0, 2, 3, all[2].3.clone(), NOW), None, "the whole is not the mail its hash says");
        assert_eq!(arriving.held(), 0);
        // A single part that is not what its hash says is no mail either.
        assert_eq!(arriving.take(DEVICE, [9; 32], 0, 1, b"mail".to_vec(), NOW), None);
        // Parts are waited for two minutes.
        assert_eq!(arriving.take(DEVICE, all[0].0, 0, 3, all[0].3.clone(), NOW), None);
        assert_eq!(arriving.take(DEVICE, all[0].0, 1, 3, all[1].3.clone(), NOW + PARTS_WITHIN_MS), None);
        assert_eq!(arriving.held(), all[1].3.len(), "the first was let go, and this one begins again");
        // Another mail from the same device replaces what it had begun.
        let next = parts(&mail(5, PART_BYTES + 1));
        assert_eq!(arriving.take(DEVICE, next[0].0, 0, 2, next[0].3.clone(), NOW + PARTS_WITHIN_MS), None);
        assert_eq!(arriving.held(), PART_BYTES);
        // In all, no more than four mails' worth: whoever comes first is kept, and a device that would go past the bound has its own mail let go.
        let mut arriving = Arriving::default();
        let big = parts(&mail(7, MAX_MAIL_BYTES));
        for device in 0..8u8 {
            let from = format!("{DEVICE}{device}");
            arriving.take(&from, big[0].0, 0, 3, big[0].3.clone(), NOW);
            arriving.take(&from, big[0].0, 1, 3, big[1].3.clone(), NOW);
            assert!(arriving.held() <= HELD_IN_ALL, "{}", arriving.held());
        }
        assert_eq!(arriving.held(), HELD_IN_ALL, "six devices with two parts each fill it");
        // The first device still has its two parts, and its third makes its mail: two devices with the same mail never mix.
        assert_eq!(arriving.take(&format!("{DEVICE}0"), big[0].0, 2, 3, big[2].3.clone(), NOW).map(|whole| whole.len()), Some(MAX_MAIL_BYTES));
        assert_eq!(arriving.take(&format!("{DEVICE}7"), big[0].0, 2, 3, big[2].3.clone(), NOW), None, "the eighth had been let go");
        // No more than sixteen devices' unfinished mail, however small each part: the seventeenth is not begun, the first is not pushed out.
        let mut arriving = Arriving::default();
        let small = parts(&mail(9, PART_BYTES + 1));
        for device in 0..40u8 {
            assert_eq!(arriving.take(&format!("{DEVICE}{device:02}"), small[0].0, 1, 2, small[1].3.clone(), NOW), None);
        }
        assert_eq!(arriving.held(), HELD_DEVICES);
        assert!(arriving.take(&format!("{DEVICE}00"), small[0].0, 0, 2, small[0].3.clone(), NOW).is_some());
        assert!(arriving.take(&format!("{DEVICE}39"), small[0].0, 0, 2, small[0].3.clone(), NOW).is_none());
        // A whole mail in one part lets go of what that device had begun; a count changed for the same mail begins again.
        let mut arriving = Arriving::default();
        arriving.take(DEVICE, all[0].0, 0, 3, all[0].3.clone(), NOW);
        assert_eq!(arriving.take(DEVICE, mail_hash(b"one"), 0, 1, b"one".to_vec(), NOW).as_deref(), Some(&b"one"[..]));
        assert_eq!(arriving.held(), 0);
        arriving.take(DEVICE, all[0].0, 0, 3, all[0].3.clone(), NOW);
        arriving.take(DEVICE, all[0].0, 0, 2, all[0].3.clone(), NOW);
        assert_eq!(arriving.held(), PART_BYTES);
        // A clock set back far lets go of what was begun; a sender that is no device key is not listened to.
        arriving.take(DEVICE, all[0].0, 1, 2, vec![1], NOW - AHEAD_MS - 1);
        assert_eq!(arriving.held(), 1);
        assert_eq!(Arriving::default().take("not a key", mail_hash(b"one"), 0, 1, b"one".to_vec(), NOW), None);
        // What reads as no part at all.
        for wrong in [(0u8, 0u8), (3, 3), (0, 4)] {
            assert_eq!(Arriving::default().take(DEVICE, [0; 32], wrong.0, wrong.1, vec![1], NOW), None);
        }
        assert_eq!(Arriving::default().take(DEVICE, [0; 32], 0, 2, Vec::new(), NOW), None);
    }

    #[test]
    fn a_signal_that_is_not_one_of_these_reads_as_nothing() {
        let receipt = receipt_for(&SAM, &public_of(&DANA), b"mail", DEVICE, NOW).unwrap();
        assert_eq!(read_frame(&receipt_frame(&receipt)), Some(Frame::Receipt(receipt.clone())));
        for wrong in [&b""[..], b"FLM", b"FLM1", b"FLM1\x02", b"FLM1\x09abc", b"{\"kind\":\"hold\"}", b"FLM2\x01"] {
            assert_eq!(read_frame(wrong), None);
        }
        // A part with no bytes, with a count past three, or an index past its count.
        let part = |index: u8, count: u8, bytes: &[u8]| [FRAME.as_slice(), &[FRAME_PART], &[0u8; 32], &[index, count], bytes].concat();
        assert!(read_frame(&part(0, 1, b"x")).is_some());
        for wrong in [part(0, 1, b""), part(0, 4, b"x"), part(2, 2, b"x"), part(0, 0, b"x"), part(0, 1, &vec![0u8; PART_BYTES + 1])] {
            assert_eq!(read_frame(&wrong), None);
        }
        // A receipt far larger than one is; a real one is a fraction of the bound.
        assert_eq!(read_frame(&receipt_frame(&vec![0u8; 4097])), None);
        assert!(read_frame(&receipt_frame(&vec![0u8; 4096])).is_some() && receipt.len() < 1024, "{}", receipt.len());
    }
}
