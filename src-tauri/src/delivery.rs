//! Delivering an agreement to another person's Vault, and collecting what
//! other people's Vaults have left for this one.
//!
//! The file a Vault would write to disk is sealed to the other person's
//! identity and left in Flowsta's mailbox, addressed to that identity. It
//! waits there for up to 30 days. The mailbox is told who it is for and
//! holds the sealed bytes; it is not told who sent it (the send carries no
//! identity and no signature), and it has no key to what is inside. Who it
//! is from is read from the agreement's own signed records once opened.
//!
//! One of the recipient's devices collects it: it signs the request with
//! its device key, opens the seal with the identity's key (which every
//! device of the identity holds while unlocked), keeps the agreement in
//! the person's private data, and tells the mailbox it has it. The sender
//! reads "Delivered" from a receipt the mailbox gave it.
//!
//! Something from an identity this person has never dealt with is kept as
//! a request: listed apart, no notification, and "Block this identity"
//! drops it and everything that identity sends later. The block is a
//! private record of this person's; nobody is told.

use crate::agreements::{self, Kept, Sent};
use crate::commands::AppState;
use crate::sealed::StoreSpec;
use base64::Engine as _;
use flowsta_agreements as format;
use lair_keystore_api::dependencies::sodoken;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tauri::{Emitter, State};

/// What the sealed bytes hold: `{"mail": MAIL_FORMAT, "kind": ..., ...}`.
pub(crate) const MAIL_FORMAT: &str = "flowsta.mail.v1";
const SEAL_BYTES: usize = 48;
/// The private record type of a blocked identity.
const BLOCKED_TYPE: &str = "blocked-identity";
const B64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::STANDARD;

pub(crate) fn api_url() -> &'static str {
    option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com")
}

/// Seals `plain` to an identity: only a holder of that identity's key opens it.
pub(crate) fn seal_to(identity: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut to = [0u8; 32];
    sodoken::sign::pk_to_curve25519(&mut to, identity).map_err(|_| "This identity cannot be sent to.".to_string())?;
    let mut sealed = vec![0u8; plain.len() + SEAL_BYTES];
    sodoken::crypto_box::xsalsa_seal(&mut sealed, plain, &to).map_err(|e| e.to_string())?;
    Ok(sealed)
}

/// Opens what was sealed to the identity whose seed this is.
pub(crate) fn open_sealed(identity_seed: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < SEAL_BYTES {
        return None;
    }
    let key = ed25519_dalek::SigningKey::from_bytes(identity_seed);
    let public = key.verifying_key().to_montgomery().to_bytes();
    let mut secret = key.to_scalar_bytes();
    let mut plain = vec![0u8; sealed.len() - SEAL_BYTES];
    let opened = sodoken::crypto_box::xsalsa_seal_open(&mut plain, sealed, &public, &secret).is_ok();
    secret.fill(0);
    opened.then_some(plain)
}

/// What is sealed for an agreement: the file another Vault opens.
pub(crate) fn agreement_mail(file_text: &str) -> Vec<u8> {
    json!({ "mail": MAIL_FORMAT, "kind": "agreement", "file": file_text }).to_string().into_bytes()
}

/// What an opened item is.
#[derive(Debug, PartialEq)]
pub(crate) enum Mail {
    Agreement(String),
    /// A team's seed and key, handed over by a member (`team_home`).
    TeamKey(Value),
    /// Mail of a kind a later Vault knows: left in the mailbox for it.
    Later,
    /// Not mail at all.
    Junk,
}

pub(crate) fn read_mail(plain: &[u8]) -> Mail {
    let Ok(value) = serde_json::from_slice::<Value>(plain) else { return Mail::Junk };
    if value.get("mail").and_then(Value::as_str) != Some(MAIL_FORMAT) {
        return if value.get("mail").is_some() { Mail::Later } else { Mail::Junk };
    }
    if value.get("kind").and_then(Value::as_str).is_some_and(crate::team_home::is_team_mail) {
        return Mail::TeamKey(value);
    }
    match (value.get("kind").and_then(Value::as_str), value.get("file").and_then(Value::as_str)) {
        (Some("agreement"), Some(file)) => Mail::Agreement(file.to_string()),
        (Some("agreement"), None) | (None, _) => Mail::Junk,
        (Some(_), _) => Mail::Later,
    }
}

/// Where the page that opens a link lives. What follows the `#` (the id
/// the sealed copy is kept under, and the key to it) never leaves the
/// browser: a `#` part is not sent to any server.
const LINK_PAGE: &str = "https://flowsta.com/agreement";
/// A link is made again once the one held is this old (it works for 30 days).
const LINK_FRESH_MS: u64 = 20 * 24 * 60 * 60 * 1000;
const URL64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Seals a file for a link: AES-256-GCM under a new key, the 12-byte
/// nonce first. A browser opens it with its own built-in AES-GCM.
pub(crate) fn seal_link(plain: &[u8]) -> Result<([u8; 32], Vec<u8>), String> {
    use aes_gcm::aead::Aead;
    use rand::RngCore;
    let (mut key, mut nonce) = ([0u8; 32], [0u8; 12]);
    rand::rngs::OsRng.fill_bytes(&mut key);
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let cipher = <aes_gcm::Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(&key).map_err(|e| e.to_string())?;
    let sealed = cipher.encrypt(aes_gcm::Nonce::from_slice(&nonce), plain).map_err(|_| "The link could not be made.".to_string())?;
    Ok((key, [nonce.as_slice(), &sealed].concat()))
}

/// Opens what a link holds.
pub(crate) fn open_link(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::Aead;
    if sealed.len() < 12 + 16 {
        return None;
    }
    let cipher = <aes_gcm::Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(key).ok()?;
    cipher.decrypt(aes_gcm::Nonce::from_slice(&sealed[..12]), &sealed[12..]).ok()
}

/// The link for an id and a key.
pub(crate) fn link_url(id: &str, key: &[u8; 32]) -> String {
    format!("{LINK_PAGE}#{id}.{}", URL64.encode(key))
}

/// The id and key a link carries.
pub(crate) fn read_link(url: &str) -> Option<(String, [u8; 32])> {
    let (id, key) = url.split_once('#')?.1.split_once('.')?;
    let key: [u8; 32] = URL64.decode(key).ok()?.try_into().ok()?;
    (id.len() >= 16 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')).then(|| (id.to_string(), key))
}

/// What a device signs to read (`waiting`) or clear (`taken`) its
/// identity's mail, or to ask for the statement of its username
/// (`name-grant`, over the name's hash). The API writes the same line
/// (`collectMessage`).
pub(crate) fn collect_message(action: &str, identity: &str, device: &str, at: u64, ids: &[String]) -> String {
    let base = format!("flowsta-mail:v1:{action}:{identity}:{device}:{at}");
    if action == "taken" || action == "name-grant" || action == "invite-email" || action == "invite-confirm" {
        format!("{base}:{}", hex::encode(Sha256::digest(ids.join(",").as_bytes())))
    } else {
        base
    }
}

/// What a receipt's answer changes in the record of a send.
pub(crate) fn apply_status(sent: &mut Sent, state: &str, at: Option<u64>, now: u64) -> bool {
    match state {
        "delivered" => {
            sent.delivered_at = sent.delivered_at.or(Some(at.unwrap_or(now)));
            sent.receipt = None;
            sent.gone = false;
            true
        }
        "gone" => {
            sent.receipt = None;
            sent.gone = sent.delivered_at.is_none();
            true
        }
        _ => false,
    }
}

struct Api {
    base: String,
    http: reqwest::Client,
}

impl Api {
    fn new() -> Result<Api, String> {
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(40)).build().map_err(|e| e.to_string())?;
        Ok(Api { base: api_url().trim_end_matches('/').to_string(), http })
    }

    /// The answer, or the API's own word for why not (`unknown_identity`, ...).
    async fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        // A test run takes Flowsta's mailbox away while a file is there.
        #[cfg(debug_assertions)]
        if std::env::var("VAULT_TEST_MAILBOX_OFF_FILE").is_ok_and(|file| std::path::Path::new(&file).exists()) {
            return Err("api_unreachable: taken away by a test".into());
        }
        let resp = self.http.post(format!("{}/auth/mail/{}", self.base, path)).json(&body).send().await.map_err(|e| format!("api_unreachable: {e}"))?;
        let ok = resp.status().is_success();
        let value: Value = resp.json().await.unwrap_or_default();
        if ok {
            Ok(value)
        } else {
            Err(value.get("error").and_then(Value::as_str).unwrap_or("mail_failed").to_string())
        }
    }
}

/// One call to the mailbox service, for the modules beside this one.
pub(crate) async fn post_mail(path: &str, body: Value) -> Result<Value, String> {
    Api::new()?.post(path, body).await
}

/// Reads something the mailbox keeps for whoever knows its path.
pub(crate) async fn get_mail(path: &str) -> Result<Value, String> {
    let api = Api::new()?;
    let resp = api.http.get(format!("{}/auth/mail/{}", api.base, path)).send().await.map_err(|e| format!("api_unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("refused: {}", resp.status().as_u16()));
    }
    resp.json::<Value>().await.map_err(|e| format!("api_unreachable: {e}"))
}

/// The page an emailed invite's link opens.
pub(crate) fn invite_page_url() -> String {
    format!("{}/invite", LINK_PAGE.trim_end_matches("/agreement").trim_end_matches('/'))
}

/// The identity's seed, while unlocked.
pub(crate) fn identity_seed(state: &AppState) -> Option<[u8; 32]> {
    state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.clone()).and_then(|seed| seed.try_into().ok())
}

pub(crate) async fn blocked(state: &Arc<AppState>) -> Result<Vec<(String, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == BLOCKED_TYPE)
        .filter_map(|item| item.body.get("did").and_then(Value::as_str).map(|did| (did.to_string(), item.action_hash.clone())))
        .collect())
}

/// Leaves `plain` in the mailbox sealed to one identity. Gives the receipt.
/// Mail carries no sender: what needs one signs for itself inside.
pub(crate) async fn leave(to: &str, plain: &[u8]) -> Result<Option<String>, String> {
    let key = format::did_key(to).ok_or("That is not a Flowsta identity.")?;
    let sealed = seal_to(&key, plain)?;
    let answer = Api::new()?.post("send", json!({ "to": to, "body": B64.encode(sealed) })).await?;
    Ok(answer.get("receipt").and_then(Value::as_str).map(str::to_string))
}

/// Sends this identity's latest records of one agreement to everyone who
/// has not had them. True when the record of what was sent changed.
async fn send_due(state: &Arc<AppState>, api: &Api, kept: &mut Kept, me: &str, by_hand: &mut Vec<ByHand>) -> bool {
    let due = agreements::sends_due(kept, me);
    if due.is_empty() {
        return false;
    }
    let mail = agreement_mail(&agreements::file_text(kept));
    let mine = agreements::own_records(kept, me);
    let mut changed = false;
    // Where this device can be reached is told only to a party this
    // identity deals with and has not blocked, and only such a person's
    // device is signalled. With the block list unread, nobody is.
    let blocked: Option<Vec<String>> = blocked(state).await.ok().map(|list| list.into_iter().map(|(did, _)| did).collect());
    let held: Vec<Kept> = match agreements::all(state).await {
        Ok(all) => all.into_iter().map(|(kept, _, _)| kept).collect(),
        Err(_) => Vec::new(),
    };
    for to in due {
        let Some(key) = format::did_key(&to) else { continue };
        let direct = blocked.as_ref().is_some_and(|blocked| !blocked.contains(&to)) && agreements::dealt_with(&held, &to, me);
        // Where this device can be reached rides along, for the one reader.
        let plain = if direct { crate::direct_delivery::with_note(state, me, &key, &mail) } else { mail.clone() };
        let Ok(sealed) = seal_to(&key, &plain) else { continue };
        // A person whose device this one knows how to reach is tried
        // directly first, once the round's lock is let go (`hand_over`).
        if direct && crate::direct_delivery::listening(state) && crate::direct_delivery::notes_for(state, &to).await.is_ok_and(|notes| !notes.is_empty()) {
            if in_hand(&kept.key, &to, true) {
                by_hand.push(ByHand { key: kept.key.clone(), to, sealed, records: mine, kept: false });
            }
            continue;
        }
        changed |= leave_agreement(api, kept, &to, &sealed, mine).await;
    }
    changed
}

/// An agreement's records for one person, to be handed over directly.
struct ByHand {
    key: String,
    to: String,
    sealed: Vec<u8>,
    records: usize,
    /// Their device answered that it keeps them.
    kept: bool,
}

/// The sends that are out of the round's lock just now: a second round
/// (the page's own call) does not send the same records beside them.
static IN_HAND: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Takes (`true`) or gives back a send; taking one that is taken says no.
fn in_hand(key: &str, to: &str, take: bool) -> bool {
    let mut held = IN_HAND.lock().unwrap();
    let at = held.iter().position(|(k, t)| k == key && t == to);
    match (take, at) {
        (true, Some(_)) => false,
        (true, None) => {
            held.push((key.to_string(), to.to_string()));
            true
        }
        (false, Some(at)) => {
            held.remove(at);
            true
        }
        (false, None) => false,
    }
}

/// Leaves an agreement's sealed records in the mailbox for one person and
/// writes down what the mailbox said. True when the record changed.
async fn leave_agreement(api: &Api, kept: &mut Kept, to: &str, sealed: &[u8], mine: usize) -> bool {
    let answer = api.post("send", json!({ "to": to, "body": B64.encode(sealed) })).await;
    let at = kept.sent.iter().position(|sent| sent.to == to).unwrap_or_else(|| {
        kept.sent.push(Sent { to: to.to_string(), ..Sent::default() });
        kept.sent.len() - 1
    });
    let entry = &mut kept.sent[at];
    match answer {
        Ok(value) => {
            entry.receipt = value.get("receipt").and_then(Value::as_str).map(str::to_string);
            entry.at = agreements::now_ms();
            entry.records = mine;
            entry.gone = false;
            crate::direct_delivery::count(false);
            true
        }
        Err(why) if why == "unknown_identity" || why == "no_vault" => {
            entry.no_vault = true;
            true
        }
        Err(why) => {
            log::info!("[mail] an agreement was not left in the mailbox (tried again next round): {}", why);
            false
        }
    }
}

/// What a direct hand-over that was answered changes in the record of a send.
pub(crate) fn apply_handed(sent: &mut Sent, records: usize, now: u64) {
    sent.at = now;
    sent.records = records;
    sent.receipt = None;
    sent.delivered_at = sent.delivered_at.or(Some(now));
    sent.gone = false;
}

/// Asks after every receipt still out. True when an answer changed something.
async fn read_receipts(api: &Api, kept: &mut Kept) -> bool {
    let receipts: Vec<String> = kept.sent.iter().filter_map(|sent| sent.receipt.clone()).collect();
    if receipts.is_empty() {
        return false;
    }
    let Ok(answer) = api.post("status", json!({ "receipts": receipts })).await else { return false };
    let now = agreements::now_ms();
    let mut changed = false;
    for row in answer.get("receipts").and_then(Value::as_array).into_iter().flatten() {
        let (Some(receipt), Some(state)) = (row.get("receipt").and_then(Value::as_str), row.get("state").and_then(Value::as_str)) else { continue };
        if let Some(sent) = kept.sent.iter_mut().find(|sent| sent.receipt.as_deref() == Some(receipt)) {
            changed |= apply_status(sent, state, row.get("at").and_then(Value::as_u64), now);
        }
    }
    changed
}

/// What collecting brought: agreements that are new here and not requests
/// (each with the name its maker's record gives), and whether anything changed.
#[derive(Default)]
struct Collected {
    /// One line for each agreement something happened to, for a system notification.
    says: Vec<String>,
    changed: bool,
    /// How many asks from a team arrived (someone asks this person to pause something).
    asks: usize,
    /// How many asks to keep copies for a team arrived.
    keeps: usize,
    /// How many pieces of team mail wait here for something that has not
    /// arrived, by what [`crate::team_home::Taken::Waits`] counts them
    /// under: nobody fills the mailbox with what never comes.
    waits: std::collections::BTreeMap<String, usize>,
}

impl Collected {
    /// Whether one more of them waits.
    fn one_waits(&mut self, from: String, most: usize) -> Handled {
        let waiting = self.waits.entry(from).or_default();
        *waiting += 1;
        if *waiting > most {
            return Handled::Cleared { answered: false };
        }
        Handled::NotYet
    }
}

/// What became of one opened mail.
#[derive(Debug, PartialEq)]
enum Handled {
    /// It is done with: kept, taken, or never to be. `answered` when it
    /// was written down here, which is what a sender is told.
    Cleared { answered: bool },
    /// Not usable yet, or of a kind a later Vault knows: left where it waits.
    NotYet,
}

/// Handles one mail, whichever way it came (collected from the mailbox, or
/// handed over by another Vault). `plain` is `None` for bytes that did not
/// open. A reach note the mail carries is kept when this identity deals
/// with its writer.
async fn handle(state: &Arc<AppState>, me: &str, root: &std::path::Path, seed: &[u8; 32], plain: Option<&[u8]>, blocked: &[String], collected: &mut Collected) -> Result<Handled, String> {
    let mail = plain.map(read_mail).unwrap_or(Mail::Junk);
    let handled = match mail {
        Mail::Agreement(file) => {
            let held: Vec<Kept> = agreements::all(state).await?.into_iter().map(|(kept, _, _)| kept).collect();
            let mut answered = false;
            if let Some((kept, new)) = agreements::from_delivery(&file, me, &held, blocked) {
                agreements::keep(state, &kept).await?;
                answered = true;
                collected.changed = true;
                // What this changed for the person: marked in the window and the tray until they open it.
                let before = if new { None } else { held.iter().find(|have| have.key == kept.key && !have.draft) };
                // Nothing a blocked person did is news, and nothing is written for an identity that is no longer the one open.
                let news: Vec<crate::news::News> = crate::news::of_delivery(before, &kept, me, agreements::now_ms()).into_iter().filter(|item| !blocked.contains(&item.who)).collect();
                let place = crate::news::place(state).filter(|place| place.root == root);
                if let (false, Some(place)) = (news.is_empty(), place) {
                    // One notification for an agreement until it is opened, and
                    // none for a request, whatever is sent after it: a stranger
                    // interrupts nobody. A person is named only as this Vault
                    // itself found them, never by a name their own record claims.
                    let already = crate::news::read(&place).contains_key(&kept.key);
                    crate::news::add(&place, &kept.key, &news);
                    if !already && !kept.request {
                        if let Some(line) = crate::news::says(&news, &agreements::people_labels(state)) {
                            if !collected.says.contains(&line) {
                                collected.says.push(line);
                            }
                        }
                    }
                }
            }
            Handled::Cleared { answered }
        }
        // Taken, or never to be taken: cleared. Not yet (the founding
        // agreement it belongs to has not arrived) or not written
        // down: left waiting for the next round.
        Mail::TeamKey(mail) => match crate::team_home::take_mail(state, me, &mail).await {
            Ok(crate::team_home::Taken::Yes) => {
                collected.changed = true;
                Handled::Cleared { answered: true }
            }
            Ok(crate::team_home::Taken::Asked) => {
                collected.changed = true;
                collected.asks += 1;
                Handled::Cleared { answered: true }
            }
            Ok(crate::team_home::Taken::AskedToKeep) => {
                collected.changed = true;
                collected.keeps += 1;
                Handled::Cleared { answered: true }
            }
            Ok(crate::team_home::Taken::No) => Handled::Cleared { answered: false },
            Ok(crate::team_home::Taken::NotYet) => Handled::NotYet,
            Ok(crate::team_home::Taken::Waits { from, most }) => collected.one_waits(from, most),
            Err(why) => {
                log::info!("[mail] a team's key could not be kept this round: {}", why);
                Handled::NotYet
            }
        },
        Mail::Junk => Handled::Cleared { answered: false },
        Mail::Later => Handled::NotYet,
    };
    // Where the writer's device can be reached, for mail this identity
    // sends them later: kept only for someone it deals with and has not
    // blocked, and never a reason for the mail itself to fail.
    let answered = matches!(handled, Handled::Cleared { answered: true });
    if let Some((from, _, note)) = plain.filter(|_| answered).and_then(|plain| crate::direct_delivery::note_in(seed, plain)) {
        if !blocked.contains(&from) {
            let held: Vec<Kept> = agreements::all(state).await?.into_iter().map(|(kept, _, _)| kept).collect();
            if agreements::dealt_with(&held, &from, me) {
                if let Err(why) = crate::direct_delivery::keep_note(state, &from, &note).await {
                    log::info!("[direct mail] a reach note was not kept: {}", why.chars().take(120).collect::<String>());
                }
            }
        }
    }
    Ok(handled)
}

/// A whole mail another Vault handed to this device. Handled under the
/// round's lock, as mail collected from the mailbox is; the sending
/// device is told it is kept only when it was written down here, it came
/// from someone this identity deals with and has not blocked, and the
/// mail says how that device is reached. With no answer the sender leaves
/// the same mail in the mailbox.
pub(crate) async fn arrived_directly(state: &Arc<AppState>, app: &tauri::AppHandle, from_device: &str, sealed: Vec<u8>) {
    let _one = ROUND.lock().await;
    let (Some(me), Some(seed)) = (agreements::me(state), identity_seed(state)) else { return };
    let root = state.identity_root();
    let Some(identity) = format::did_key(&me) else { return };
    if ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes() != identity {
        return;
    }
    let Some(plain) = open_sealed(&seed, &sealed) else {
        log::info!("[direct mail] mail handed over did not open with this identity's key");
        return;
    };
    let Ok(blocked) = blocked(state).await else { return };
    let blocked: Vec<String> = blocked.into_iter().map(|(did, _)| did).collect();
    let mut collected = Collected::default();
    let handled = match Box::pin(handle(state, &me, &root, &seed, Some(&plain), &blocked, &mut collected)).await {
        Ok(handled) => handled,
        Err(why) => {
            log::info!("[direct mail] mail handed over was not handled (its sender uses the mailbox): {}", why.chars().take(120).collect::<String>());
            return;
        }
    };
    if handled == (Handled::Cleared { answered: true }) {
        if let Some((from, key, note)) = crate::direct_delivery::note_in(&seed, &plain) {
            let dealt = match agreements::all(state).await {
                Ok(held) => agreements::dealt_with(&held.into_iter().map(|(kept, _, _)| kept).collect::<Vec<_>>(), &from, &me),
                Err(_) => false,
            };
            if dealt && !blocked.contains(&from) {
                crate::direct_delivery::give_receipt(state, from_device, &key, &note, &sealed).await;
            }
        }
    }
    let changed = collected.changed;
    announce(state, app, &me, collected);
    if changed {
        let _ = app.emit("agreements-changed", json!({}));
    }
}

/// The round's lock: one round at a time, and mail handed over directly
/// is handled under it too.
static ROUND: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Says what collecting brought, in system notifications.
fn announce(state: &Arc<AppState>, app: &tauri::AppHandle, me: &str, collected: Collected) {
    if collected.keeps > 0 {
        if let Err(e) = crate::notice::show(app, "Someone asks this device to keep copies for a team.") {
            log::info!("[mail] an ask to keep copies arrived (notification not shown: {})", e);
        }
    }
    if collected.asks > 0 {
        // No name and nothing of the team: a notification is read by whoever sees the screen.
        if let Err(e) = crate::notice::show(app, "Someone in one of your teams asks you to pause something.") {
            log::info!("[mail] an ask to pause arrived (notification not shown: {})", e);
        }
    }
    // A few at most in one round: more than that is one line.
    let lines = if collected.says.len() > 3 { vec![format!("{} things are new in your agreements.", collected.says.len())] } else { collected.says };
    // Only while the same identity is still open, and a few in ten minutes at most.
    let still = agreements::me(state).as_deref() == Some(me);
    for body in lines.into_iter().filter(|_| still && crate::news::may_notify()) {
        // Never the title, never anyone's words: a notification is read by whoever sees the screen.
        if let Err(e) = crate::notice::show(app, body) {
            log::info!("[mail] an agreement arrived (notification not shown: {})", e);
        }
    }
}

/// Collects what waits for this identity.
async fn collect(state: &Arc<AppState>, api: &Api, me: &str) -> Result<Collected, String> {
    let seed = identity_seed(state).ok_or("locked")?;
    let root = state.identity_root();
    let identity = format::did_key(me).ok_or("no identity")?;
    if ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes() != identity {
        return Err("this Vault does not hold the key mail to this identity is sealed to".into());
    }
    let identity_b64 = B64.encode(identity);
    let mut collected = Collected::default();
    // A long wait is read in parts, each after the last one: what is left
    // waiting hides nothing behind it. A part with nothing not read
    // already ends it, as one does from a mailbox that gives no parts.
    let mut read = std::collections::BTreeSet::new();
    let mut after: Option<String> = None;
    for _ in 0..20 {
        let at = agreements::now_ms();
        let device_b64 = B64.encode(crate::device_registry::device_public().ok_or("locked")?);
        let (_, signature) = crate::device_registry::sign_as_device(collect_message("waiting", &identity_b64, &device_b64, at, &[]).as_bytes()).ok_or("locked")?;
        let answer = api.post("waiting", json!({ "identity": me, "device": device_b64, "at": at, "signature": B64.encode(signature), "after": after })).await?;
        if after.is_none() {
            crate::team_past::mailbox_answered(me, at);
        }
        let items = not_read(&answer, &mut read);
        if items.is_empty() {
            break;
        }
        let blocked: Vec<String> = blocked(state).await?.into_iter().map(|(did, _)| did).collect();
        let mut done: Vec<String> = Vec::new();
        for item in &items {
            let (Some(id), Some(body)) = (item.get("id").and_then(Value::as_str), item.get("body").and_then(Value::as_str)) else { continue };
            let plain = B64.decode(body).ok().and_then(|sealed| open_sealed(&seed, &sealed));
            match Box::pin(handle(state, me, &root, &seed, plain.as_deref(), &blocked, &mut collected)).await? {
                Handled::Cleared { .. } => done.push(id.to_string()),
                Handled::NotYet => {}
            }
        }
        if !done.is_empty() {
            let at = agreements::now_ms();
            let (_, signature) = crate::device_registry::sign_as_device(collect_message("taken", &identity_b64, &device_b64, at, &done).as_bytes()).ok_or("locked")?;
            api.post("taken", json!({ "identity": me, "device": device_b64, "at": at, "signature": B64.encode(signature), "ids": done })).await?;
        }
        after = items.last().and_then(|item| item.get("id")).and_then(Value::as_str).map(str::to_string);
        if answer.get("more").and_then(Value::as_bool) != Some(true) {
            break;
        }
    }
    Ok(collected)
}

/// The pieces of mail in this answer that were not read already, in order.
fn not_read<'a>(answer: &'a Value, read: &mut std::collections::BTreeSet<String>) -> Vec<&'a Value> {
    answer.get("items").and_then(Value::as_array).into_iter().flatten().filter(|item| item.get("id").and_then(Value::as_str).is_some_and(|id| read.insert(id.to_string()))).collect()
}

/// The username the maker's own record gives, if it gives one.
fn maker_name(kept: &Kept) -> Option<String> {
    let maker = kept.document.get("made_by").and_then(Value::as_str)?;
    kept.signed
        .iter()
        .filter(|record| record.get("signer").and_then(Value::as_str) == Some(maker))
        .find_map(|record| record.get("username").and_then(Value::as_str))
        .map(|name| format!("@{name}"))
}

/// One round: collect what waits, send what is due, read the receipts.
/// Runs every minute while the identity is unlocked, and at once when the
/// person sends or signs. Quiet when there is nothing to do or no network.
pub(crate) async fn round(state: &Arc<AppState>, app: &tauri::AppHandle) {
    // One at a time: the minute's round and the page's own call do not
    // both send the same records.
    let mut one = Some(ROUND.lock().await);
    let Some(me) = agreements::me(state) else {
        crate::direct_delivery::close();
        return;
    };
    // This device listens for mail handed over directly, where it can.
    // (The larger steps of a round are boxed: held in one frame they are
    // more than a thread's stack takes in a debug build.)
    let _ = Box::pin(crate::direct_delivery::open(state, app)).await;
    let Ok(api) = Api::new() else { return };
    let mut changed = false;
    match Box::pin(collect(state, &api, &me)).await {
        Ok(collected) => {
            changed |= collected.changed;
            announce(state, app, &me, collected);
        }
        Err(why) if why == "locked" => return,
        Err(why) => log::info!("[mail] nothing collected this round: {}", why),
    }
    let held = match agreements::all(state).await {
        Ok(held) => held,
        Err(_) => return,
    };
    let mut by_hand: Vec<ByHand> = Vec::new();
    for (mut kept, _, _) in held {
        if kept.draft {
            continue;
        }
        let mut touched = Box::pin(send_due(state, &api, &mut kept, &me, &mut by_hand)).await;
        touched |= read_receipts(&api, &mut kept).await;
        if touched {
            match agreements::keep(state, &kept).await {
                Ok(()) => changed = true,
                Err(e) => log::info!("[mail] what was sent could not be written down: {}", e),
            }
        }
    }
    // What can be handed to another Vault directly is tried with the
    // round's lock let go: mail that arrives here meanwhile is handled,
    // and two Vaults that send to each other at once do not both wait.
    // Whatever was not answered goes to the mailbox, as before.
    if !by_hand.is_empty() {
        drop(one.take());
        for send in by_hand.iter_mut() {
            send.kept = Box::pin(crate::direct_delivery::hand_over(state, &send.to, &send.sealed)).await;
        }
        one = Some(ROUND.lock().await);
        let still = agreements::me(state).as_deref() == Some(me.as_str());
        for send in &by_hand {
            in_hand(&send.key, &send.to, false);
            if !still {
                continue;
            }
            let Ok(Some((mut kept, _, _))) = agreements::find(state, &send.key).await else { continue };
            let touched = if send.kept {
                let at = kept.sent.iter().position(|sent| sent.to == send.to).unwrap_or_else(|| {
                    kept.sent.push(Sent { to: send.to.clone(), ..Sent::default() });
                    kept.sent.len() - 1
                });
                apply_handed(&mut kept.sent[at], send.records, agreements::now_ms());
                crate::direct_delivery::count(true);
                true
            } else {
                Box::pin(leave_agreement(&api, &mut kept, &send.to, &send.sealed, send.records)).await
            };
            if touched {
                match agreements::keep(state, &kept).await {
                    Ok(()) => changed = true,
                    Err(e) => log::info!("[mail] what was sent could not be written down: {}", e),
                }
            }
        }
    }
    // Teams: a founded team gets its home, and its key goes to the others.
    match Box::pin(crate::team_home::round(state, &crate::commands::resolve_resource_dir(app, &state.data_dir))).await {
        Ok(moved) => changed |= moved,
        Err(why) => log::info!("[team home] not this round: {}", why),
    }
    // A team this identity asked to join: the invite that follows is signed.
    match Box::pin(crate::team_join::round(state)).await {
        Ok(moved) => changed |= moved,
        Err(why) => log::info!("[team join] not this round: {}", why),
    }
    // The homes this computer keeps copies of for teams it is not in.
    match Box::pin(crate::team_keeper::round(state, &crate::commands::resolve_resource_dir(app, &state.data_dir))).await {
        Ok(joined) => changed |= joined,
        Err(why) => log::info!("[team keeper] not this round: {}", why),
    }
    if crate::team_home::take_stage_notice() {
        // No name and nothing of the team: a notification is read by whoever sees the screen.
        if let Err(e) = crate::notice::show(app, "Rules that one of your teams set to change later are now in force.") {
            log::info!("[team home] a later stage came into force (notification not shown: {})", e);
        }
    }
    if crate::team_home::take_version_notice() {
        // No name and nothing of the team, as above.
        if let Err(e) = crate::notice::show(app, "One of your teams changed its agreement.") {
            log::info!("[team home] a team's agreement changed (notification not shown: {})", e);
        }
    }
    if changed {
        let _ = app.emit("agreements-changed", json!({}));
    }
    drop(one);
}

/// Send and collect now: the page calls it after the person sends or signs,
/// and when it opens.
#[tauri::command]
pub async fn agreements_deliver_now(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    round(&state, &app).await;
    Ok(())
}

/// A link to an agreement, for someone who has no Vault: a sealed copy is
/// kept by Flowsta for 30 days under a random id, and the key to it is in
/// the link alone. Whoever holds the link can read the agreement.
#[tauri::command]
pub async fn agreement_link(key: String, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let Some((mut kept, _, _)) = agreements::find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    if kept.draft {
        return Err("A draft is sent before a link to it can be made.".into());
    }
    let now = agreements::now_ms();
    if let Some(link) = kept.link.as_ref().filter(|link| link.records == kept.signed.len() && now.saturating_sub(link.at) < LINK_FRESH_MS) {
        return Ok(link.url.clone());
    }
    let (link_key, sealed) = seal_link(agreements::file_text(&kept).as_bytes())?;
    let answer = Api::new()?.post("link", json!({ "body": B64.encode(sealed) })).await.map_err(|why| {
        if why.starts_with("api_unreachable") { "The link could not be made: Flowsta could not be reached. Try again when you are online, or save the file and send that.".to_string() } else { format!("The link could not be made ({why}).") }
    })?;
    let id = answer.get("id").and_then(Value::as_str).ok_or("The link could not be made.")?;
    let url = link_url(id, &link_key);
    kept.link = Some(agreements::Linked { url: url.clone(), at: now, records: kept.signed.len() });
    agreements::keep(&state, &kept).await?;
    Ok(url)
}

/// The name a saved agreement file is offered under.
pub(crate) fn file_name(title: &str) -> String {
    let name: String = title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>();
    format!("{}.flowsta-agreement", if name.is_empty() { "Agreement" } else { name.trim() })
}

/// The file's suggested name, before the person picks where to save it.
#[tauri::command]
pub async fn agreement_file_name(key: String, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let Some((kept, _, _)) = agreements::find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    Ok(file_name(kept.document.get("title").and_then(Value::as_str).unwrap_or("")))
}

/// Writes the agreement, with every record held, to the place the person
/// picked. They send the file themselves; no server takes part.
#[tauri::command]
pub async fn agreement_save_file(key: String, path: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let Some((kept, _, _)) = agreements::find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    if kept.draft {
        return Err("A draft is sent before it is saved as a file for someone else.".into());
    }
    std::fs::write(&path, agreements::file_text(&kept)).map_err(|e| format!("The file could not be written: {e}"))
}

/// Who an agreement would go to, shown before it is made and sent: the
/// person's public card, and what this Vault itself knows of them.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Person {
    pub did: String,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub profile_picture: Option<String>,
    /// False when no Vault answers for them: a link reaches them instead.
    pub has_vault: bool,
    /// True when this identity holds an agreement with them already.
    #[serde(default)]
    pub known: bool,
    #[serde(default)]
    pub is_me: bool,
    /// The public key from their recovery phrase, as their Vault told
    /// Flowsta (base64). For a team they start with somebody: a hint, which
    /// their own Vault checks before it signs.
    #[serde(default, skip_serializing)]
    pub phrase_key: Option<String>,
}

/// The usernames this Vault has found by looking people up, by identity.
/// Public facts, kept so a party is named before they have signed anything.
pub(crate) fn found_names(root: &std::path::Path) -> std::collections::HashMap<String, String> {
    crate::at_rest::read(root, crate::paths::PEOPLE_FOUND)
}

/// Keeps the newest 500; a lookup that fails to be kept changes nothing else.
pub(crate) fn remember_found(root: &std::path::Path, did: &str, username: &str) {
    if username.is_empty() || username.chars().count() > 64 {
        return;
    }
    let mut names = found_names(root);
    if names.get(did).map(String::as_str) == Some(username) {
        return;
    }
    if names.len() >= 500 && !names.contains_key(did) {
        if let Some(first) = names.keys().next().cloned() {
            names.remove(&first);
        }
    }
    names.insert(did.to_string(), username.to_string());
    let _ = crate::at_rest::write(root, crate::paths::PEOPLE_FOUND, &names);
}

/// A person the identity network named, when Flowsta gave no card for them.
fn person_from_network(name: String, did: String) -> Person {
    Person { did, username: Some(name), display_name: None, profile_picture: None, has_vault: true, known: false, is_me: false, phrase_key: None }
}

/// How long a person's card is waited for once the network has said who they are.
const CARD_WITHIN: std::time::Duration = std::time::Duration::from_secs(4);

/// Who a lookup found, from what Flowsta answered (`asked`) and who the
/// identity network named for a username (`on_network`: the name and the
/// identity). The network's word is the one that counts: Flowsta's card
/// is taken only for that same identity, and the lookup stands without
/// Flowsta. A pasted identity stands by itself too: it is a key, and
/// nothing has to be asked of anyone to send to it.
fn person_of(asked: Result<Option<Person>, String>, on_network: Option<(String, String)>, who: &str) -> Result<Option<Person>, String> {
    Ok(Some(match (asked, on_network) {
        (Ok(Some(person)), found) => match found {
            // The card of the identity the network named, and no other.
            Some((name, did)) if person.did != did => person_from_network(name, did),
            _ => person,
        },
        // The network's answer stands when Flowsta has none or cannot be reached.
        (_, Some((name, did))) => person_from_network(name, did),
        (Ok(None), None) => return Ok(None),
        (Err(_), None) if format::did_key(who).is_some() => Person { did: who.to_string(), username: None, display_name: None, profile_picture: None, has_vault: true, known: false, is_me: false, phrase_key: None },
        (Err(why), None) => return Err(why),
    }))
}

/// A person's public card from Flowsta, by username or identity. `None`
/// when nobody answers to it there.
async fn card_from_flowsta(who: &str) -> Result<Option<Person>, String> {
    let api = Api::new()?;
    let mut url = reqwest::Url::parse(&format!("{}/auth/mail/person", api.base)).map_err(|e| e.to_string())?;
    url.path_segments_mut().map_err(|_| "bad address".to_string())?.push(who);
    let resp = api.http.get(url).send().await.map_err(|_| "Flowsta could not be reached to look them up. You can paste their identity (did:flowsta:...) instead.".to_string())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err("They could not be looked up just now. Try again in a minute.".into());
    }
    let person: Person = resp.json().await.map_err(|_| "They could not be looked up just now.".to_string())?;
    if format::did_key(&person.did).is_none() {
        return Err("They could not be looked up just now.".into());
    }
    Ok(Some(person))
}

/// The public key from a person's recovery phrase, from their card.
pub(crate) async fn phrase_key_of(did: &str) -> crate::phrase_keys::Card {
    use crate::phrase_keys::Card;
    match tokio::time::timeout(CARD_WITHIN, card_from_flowsta(did)).await {
        Ok(Ok(Some(person))) if person.did == did => match (&person.phrase_key, phrase_key_in(&person)) {
            (_, Some(key)) => Card::Names(key),
            (None, None) => Card::NamesNone,
            // A key that does not read is not the same as none.
            (Some(_), None) => Card::NotRead,
        },
        Ok(Ok(None)) => Card::NamesNone,
        _ => Card::NotRead,
    }
}

fn phrase_key_in(person: &Person) -> Option<[u8; 32]> {
    crate::commands::base64_standard_decode(person.phrase_key.as_deref()?).ok()?.try_into().ok()
}

/// The names people show themselves by, as this Vault has seen them when
/// looking people up, by identity. A name is whatever its owner typed: it
/// is shown beside the identity, never in its place.
pub(crate) fn shown_names(root: &std::path::Path) -> std::collections::HashMap<String, String> {
    crate::at_rest::read(root, crate::paths::PEOPLE_SHOWN)
}

/// A shown name as it is kept: one line, no control characters, 64 characters at most.
pub(crate) fn clean_shown(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(64).collect();
    (!name.is_empty()).then_some(name)
}

/// Keeps the newest 500, as the usernames are kept.
pub(crate) fn remember_shown(root: &std::path::Path, did: &str, name: &str) {
    let Some(name) = clean_shown(name) else { return };
    let mut names = shown_names(root);
    if names.get(did) == Some(&name) {
        return;
    }
    if names.len() >= 500 && !names.contains_key(did) {
        if let Some(first) = names.keys().next().cloned() {
            names.remove(&first);
        }
    }
    names.insert(did.to_string(), name);
    let _ = crate::at_rest::write(root, crate::paths::PEOPLE_SHOWN, &names);
}

/// How each person this Vault has looked up is named on a screen: the name
/// they show and their username, whichever there is.
pub(crate) fn labels(root: &std::path::Path) -> std::collections::HashMap<String, String> {
    label_map(&found_names(root), &shown_names(root))
}

pub(crate) fn label_map(usernames: &std::collections::HashMap<String, String>, shown: &std::collections::HashMap<String, String>) -> std::collections::HashMap<String, String> {
    let mut labels: std::collections::HashMap<String, String> = usernames.iter().map(|(did, username)| (did.clone(), format!("@{username}"))).collect();
    for (did, name) in shown {
        let label = match usernames.get(did) {
            Some(username) => format!("{name} (@{username})"),
            None => name.clone(),
        };
        labels.insert(did.clone(), label);
    }
    labels
}

/// Finds a person by username or identity. `None` when nobody answers to it.
#[tauri::command]
pub async fn find_person(who: String, state: State<'_, Arc<AppState>>) -> Result<Option<Person>, String> {
    find_person_inner(who, state.inner()).await
}

pub(crate) async fn find_person_inner(who: String, state: &Arc<AppState>) -> Result<Option<Person>, String> {
    let who = who.trim().to_string();
    if who.is_empty() || who.chars().count() > 200 {
        return Ok(None);
    }
    // A username is looked up on the identity network first: a person who
    // chose to be found by it has a signed statement there, checked here.
    let on_network = match flowsta_names::normalize(&who) {
        Some(name) => match crate::names::on_network(&state, &name).await {
            crate::names::OnNetwork::Holder(identity) => Some((name, crate::names::did_of(&identity))),
            _ => None,
        },
        None => None,
    };
    // Flowsta is asked for the person's public card, and for who holds a
    // name the network did not answer for. Once the network has named the
    // person the card is only decoration, and is not waited long for.
    let asking = card_from_flowsta(on_network.as_ref().map_or(who.as_str(), |(_, did)| did.as_str()));
    let asked = if on_network.is_some() {
        tokio::time::timeout(CARD_WITHIN, asking).await.unwrap_or_else(|_| Err("Flowsta did not answer in time.".into()))
    } else {
        asking.await
    };
    let Some(mut person) = person_of(asked, on_network, &who)? else { return Ok(None) };
    if let Some(key) = phrase_key_in(&person) {
        crate::phrase_keys::remember(&person.did, Some(key));
    }
    if let Some(username) = person.username.as_deref() {
        remember_found(&state.identity_root(), &person.did, username);
    }
    if let Some(name) = person.display_name.as_deref() {
        remember_shown(&state.identity_root(), &person.did, name);
    }
    if let Some(me) = agreements::me(&state) {
        let held: Vec<Kept> = agreements::all(&state).await?.into_iter().map(|(kept, _, _)| kept).collect();
        person.known = agreements::dealt_with(&held, &person.did, &me);
        person.is_me = person.did == me;
    }
    Ok(Some(person))
}

/// "Prove this agreement": one file holding the document, every signed
/// record this Vault holds and this identity's seal of it, written where
/// the person picked. Whoever is handed it checks it with no account.
#[tauri::command]
pub async fn agreement_save_proof(key: String, path: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let Some((kept, _, _)) = agreements::find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    if kept.draft {
        return Err("A draft has nothing to prove yet.".into());
    }
    let me = agreements::me(&state).ok_or("Unlock your Vault first.")?;
    let seals: Vec<format::ShownSeal> = crate::seals::shown_seal(&state, &kept.key, &me).await.into_iter().collect();
    std::fs::write(&path, format::write_proof(&kept.document, &crate::agreements::for_a_proof(&kept.signed), &seals)).map_err(|e| format!("The file could not be written: {e}"))
}

/// A blocked identity, for Settings.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Blocked {
    pub did: String,
}

#[tauri::command]
pub async fn blocked_identities(state: State<'_, Arc<AppState>>) -> Result<Vec<Blocked>, String> {
    Ok(blocked(&state).await?.into_iter().map(|(did, _)| Blocked { did }).collect())
}

/// "Block this identity", on a request: the request is dropped, and so is
/// whatever that identity sends from now on. Nobody is told.
#[tauri::command]
pub async fn agreement_block_sender(key: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let Some((kept, action_hash, _)) = agreements::find(&state, &key).await? else { return Ok(()) };
    // A later use of an emailed invite reads as made by this identity:
    // whoever opened the link is the one to block.
    let me = agreements::me(&state).unwrap_or_default();
    let held = agreements::all(&state).await?;
    let second_use = agreements::second_use_at(&kept, &held.iter().map(|(kept, _, _)| kept).collect::<Vec<_>>()).is_some();
    if !kept.request && !second_use {
        return Err("Only a request from someone you have never dealt with can be blocked here.".into());
    }
    let maker = match second_use {
        true => agreements::other_person(&kept.document, &me).ok_or("This agreement names nobody else.")?,
        false => kept.document.get("made_by").and_then(Value::as_str).ok_or("This agreement does not say who made it.")?.to_string(),
    };
    if !blocked(&state).await?.iter().any(|(did, _)| *did == maker) {
        let now = agreements::now_ms();
        crate::sealed::sealed_store_spec(
            &state,
            StoreSpec { entry_type: BLOCKED_TYPE.to_string(), body: json!({ "did": maker, "at": now }), refs: Vec::new(), created_at: now, id: Some(format!("blocked:{maker}")), updated_at: Some(now), deleted: false },
            None,
        )
        .await?;
        crate::direct_delivery::new_secret_next(&state);
    }
    crate::sealed::sealed_delete_inner(&state, &action_hash).await
}

#[tauri::command]
pub async fn unblock_identity(did: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    for (blocked_did, action_hash) in blocked(&state).await? {
        if blocked_did == did {
            crate::sealed::sealed_delete_inner(&state, &action_hash).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_waits_is_read_once_and_only_so_many_keys_from_one_person_do() {
        // A mailbox that gives no parts answers with what was left waiting
        // again: only what is new in it is read.
        let page = |ids: &[&str]| json!({ "items": ids.iter().map(|id| json!({ "id": id, "body": "" })).collect::<Vec<_>>(), "more": true });
        let mut read = std::collections::BTreeSet::new();
        let (first, second) = (page(&["a", "b"]), page(&["a", "b", "c"]));
        assert_eq!(not_read(&first, &mut read).len(), 2);
        assert_eq!(not_read(&second, &mut read).iter().map(|item| item["id"].as_str().unwrap()).collect::<Vec<_>>(), ["c"]);
        assert!(not_read(&second, &mut read).is_empty());

        let mut collected = Collected::default();
        for _ in 0..10 {
            assert_eq!(collected.one_waits("ada tool-co".into(), 10), Handled::NotYet);
        }
        assert_eq!(collected.one_waits("ada tool-co".into(), 10), Handled::Cleared { answered: false });
        assert_eq!(collected.one_waits("ada the-shop".into(), 10), Handled::NotYet);
    }

    #[test]
    fn a_lookup_stands_on_the_network_and_on_a_pasted_identity_with_flowsta_unreachable() {
        let did = |n: u8| format::did_of(&flowsta_certificates::public_key(&[n; 32]));
        let card = |did: &str, name: &str| Person { did: did.to_string(), username: Some(name.into()), display_name: Some("Ana Ruiz".into()), profile_picture: None, has_vault: true, known: false, is_me: false, phrase_key: None };
        let down = || Err::<Option<Person>, String>("Flowsta could not be reached to look them up.".to_string());
        let named = |n: u8| Some(("ana".to_string(), did(n)));

        // The network named her and Flowsta cannot be reached: she is found, with her username and no card.
        let found = person_of(down(), named(1), "ana").unwrap().unwrap();
        assert_eq!((found.did.as_str(), found.username.as_deref(), found.display_name.as_deref(), found.has_vault), (did(1).as_str(), Some("ana"), None, true));
        // The same when Flowsta answers that it knows nobody by that.
        assert_eq!(person_of(Ok(None), named(1), "ana").unwrap().unwrap().did, did(1));
        // Flowsta's card is taken for the identity the network named, and for no other.
        assert_eq!(person_of(Ok(Some(card(&did(1), "ana"))), named(1), "ana").unwrap().unwrap().display_name.as_deref(), Some("Ana Ruiz"));
        let other = person_of(Ok(Some(card(&did(2), "ana"))), named(1), "ana").unwrap().unwrap();
        assert_eq!((other.did.as_str(), other.display_name.as_deref()), (did(1).as_str(), None));

        // A pasted identity is a key: it stands with Flowsta unreachable.
        let pasted = person_of(down(), None, &did(3)).unwrap().unwrap();
        assert_eq!((pasted.did.as_str(), pasted.username.as_deref(), pasted.has_vault), (did(3).as_str(), None, true));
        // A name nobody published on the network is only Flowsta's to answer: unreachable is said, unknown is nobody.
        assert!(person_of(down(), None, "ana").unwrap_err().contains("could not be reached"));
        assert!(person_of(Ok(None), None, "ana").unwrap().is_none());
        assert!(person_of(Ok(None), None, &did(3)).unwrap().is_none());
        assert_eq!(person_of(Ok(Some(card(&did(4), "ana"))), None, "ana").unwrap().unwrap().did, did(4));
    }

    #[test]
    fn what_is_sealed_to_an_identity_is_opened_with_its_seed_alone() {
        let seed = [7u8; 32];
        let identity = ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes();
        let sealed = seal_to(&identity, b"an agreement").unwrap();
        assert_eq!(sealed.len(), b"an agreement".len() + SEAL_BYTES);
        assert_eq!(open_sealed(&seed, &sealed).as_deref(), Some(&b"an agreement"[..]));
        assert_eq!(open_sealed(&[8u8; 32], &sealed), None, "another identity opens nothing");
        let mut altered = sealed.clone();
        *altered.last_mut().unwrap() ^= 1;
        assert_eq!(open_sealed(&seed, &altered), None);
        assert_eq!(open_sealed(&seed, &sealed[..10]), None);
        assert_ne!(seal_to(&identity, b"an agreement").unwrap(), sealed, "two seals of one text differ");
    }

    #[test]
    fn the_line_a_device_signs_is_the_one_the_mailbox_checks() {
        // The same values as the API's test of `collectMessage`.
        let identity = B64.encode([1u8; 32]);
        let device = B64.encode(ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]).verifying_key().to_bytes());
        assert_eq!(collect_message("waiting", &identity, &device, 1_800_000_000_000, &[]), format!("flowsta-mail:v1:waiting:{identity}:{device}:1800000000000"));
        assert_eq!(
            collect_message("taken", &identity, &device, 1_800_000_000_000, &["a".into(), "b".into()]),
            format!("flowsta-mail:v1:taken:{identity}:{device}:1800000000000:{}", hex::encode(Sha256::digest(b"a,b")))
        );
    }

    #[test]
    fn a_link_carries_the_only_key_to_what_it_points_at() {
        let (key, sealed) = seal_link(b"the file").unwrap();
        assert_eq!(sealed.len(), 12 + b"the file".len() + 16, "nonce, text, tag");
        assert_eq!(open_link(&key, &sealed).as_deref(), Some(&b"the file"[..]));
        assert_eq!(open_link(&[0u8; 32], &sealed), None);
        assert_eq!(open_link(&key, &sealed[..20]), None);

        let url = link_url("token-0123456789abcdef", &key);
        assert!(url.starts_with("https://flowsta.com/agreement#token-0123456789abcdef."));
        assert_eq!(read_link(&url), Some(("token-0123456789abcdef".to_string(), key)));
        assert_eq!(read_link("https://flowsta.com/agreement"), None);
        assert_eq!(read_link("https://flowsta.com/agreement#short.AAAA"), None);

        // A vector a browser's AES-GCM must open the same way: key 32 x 0x11,
        // nonce 12 x 0x22, text "flowsta".
        use aes_gcm::aead::Aead;
        let cipher = <aes_gcm::Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(&[0x11; 32]).unwrap();
        let fixed = [[0x22u8; 12].as_slice(), &cipher.encrypt(aes_gcm::Nonce::from_slice(&[0x22; 12]), &b"flowsta"[..]).unwrap()].concat();
        assert_eq!(open_link(&[0x11; 32], &fixed).as_deref(), Some(&b"flowsta"[..]));
        assert_eq!(hex::encode(&fixed), "222222222222222222222222719b683eb3bbfe9170030ef49ec435a997c636b3b93551");
    }

    #[test]
    fn a_saved_file_is_named_after_the_agreement() {
        assert_eq!(file_name("Freelance web design"), "Freelance web design.flowsta-agreement");
        assert_eq!(file_name("  a/b\\c: \"loan\"  "), "a b c loan.flowsta-agreement");
        assert_eq!(file_name("../../etc"), "etc.flowsta-agreement");
        assert_eq!(file_name(""), "Agreement.flowsta-agreement");
    }

    #[test]
    fn mail_is_an_agreement_something_for_a_later_vault_or_junk() {
        assert_eq!(read_mail(&agreement_mail("the file")), Mail::Agreement("the file".into()));
        assert_eq!(read_mail(br#"{"mail":"flowsta.mail.v1","kind":"something-later","x":1}"#), Mail::Later);
        assert_eq!(read_mail(br#"{"mail":"flowsta.mail.v2","kind":"agreement","file":"x"}"#), Mail::Later);
        assert_eq!(read_mail(br#"{"mail":"flowsta.mail.v1","kind":"agreement"}"#), Mail::Junk);
        assert_eq!(read_mail(br#"{"kind":"agreement","file":"x"}"#), Mail::Junk);
        assert_eq!(read_mail(b"not json"), Mail::Junk);
    }

    #[test]
    fn a_receipt_reads_delivered_once_and_stays_so() {
        let mut sent = Sent { to: "did".into(), receipt: Some("r1".into()), ..Sent::default() };
        assert!(!apply_status(&mut sent, "waiting", None, 5));
        assert_eq!(sent.receipt.as_deref(), Some("r1"));
        assert!(apply_status(&mut sent, "delivered", Some(9), 20));
        assert_eq!((sent.delivered_at, sent.receipt.clone(), sent.gone), (Some(9), None, false));
        // A later send of new records that is never collected does not undo it.
        sent.receipt = Some("r2".into());
        assert!(apply_status(&mut sent, "gone", None, 30));
        assert_eq!((sent.delivered_at, sent.receipt.clone(), sent.gone), (Some(9), None, false));

        let mut never = Sent { to: "did".into(), receipt: Some("r3".into()), ..Sent::default() };
        assert!(apply_status(&mut never, "gone", None, 30));
        assert_eq!((never.delivered_at, never.receipt.clone(), never.gone), (None, None, true));
    }
}
