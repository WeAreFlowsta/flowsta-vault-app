//! Invites by email: for someone this Vault knows only by an address.
//!
//! The sender's Vault makes a one-time code and asks Flowsta to email a
//! link that carries it (`/auth/mail/invite-email`). The email and the
//! link hold nothing of the team or the agreement. When the receiver
//! opens the link in their Vault, it answers through the mailbox with its
//! identity and the code, signed. The sender's Vault then invites that
//! identity the way it invites anyone it knows by username. Whoever
//! answers first with the code is the person invited.

use crate::commands::AppState;
use crate::team_home::Taken;
use base64::{engine::general_purpose::STANDARD as B64, engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine as _};
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Mail in which the receiver's Vault says who opened an emailed link.
pub(crate) const ANSWER_KIND: &str = "invite-answer";
/// The label of what the receiver signs when answering.
pub(crate) const ANSWER_LABEL: &str = "flowsta-invite-answer:v1:";
/// The private record of an invite this identity sent by email.
pub(crate) const SENT_ENTRY: &str = "email_invite";
/// The private record of an emailed link this identity opened.
pub(crate) const OPENED_ENTRY: &str = "email_invite_opened";

/// An invite sent by email, as the sender keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Sent {
    pub code: String,
    pub email: String,
    /// "team" or "agreement".
    pub kind: String,
    #[serde(default)]
    pub team: Option<String>,
    /// The draft the person is invited to, and after everyone invited to
    /// it has opened their link, the agreement it became.
    #[serde(default)]
    pub agreement: Option<String>,
    /// The role in the team, or the one role in the agreement.
    #[serde(default)]
    pub roles: Vec<String>,
    /// A team's invite: the day they are in the team until, when it has one.
    #[serde(default)]
    pub until: Option<u64>,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub at: u64,
    /// "sent", "opened", "declined", "ran_out", "taken_back", or "already_in".
    pub state: String,
    /// Who opened the link, once someone has.
    #[serde(default)]
    pub answered_by: Option<String>,
    /// The change that adds them, once proposed.
    #[serde(default)]
    pub proposal: Option<String>,
    /// Why the change could not be proposed, when it could not.
    #[serde(default)]
    pub problem: Option<String>,
    /// The invite's own key (its seed): what the answer is sealed to. In
    /// the private record, so every device of the sender can read the answer.
    #[serde(default)]
    pub key: Option<String>,
    /// For an agreement: the document as it goes out, fixed when the
    /// invite was sent, with the invited person's place still open.
    #[serde(default)]
    pub prepared: Option<Value>,
    /// The certificate that lets the invite's key name that person and
    /// make the agreement, while this Vault is locked.
    #[serde(default)]
    pub grant: Option<Value>,
    /// The sender chose "they can open it without waiting": the link
    /// carries the invite's secret and the service what it opens.
    #[serde(default)]
    pub ready: bool,
}

/// A link this identity opened, as the receiver keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Opened {
    pub code: String,
    pub from: String,
    pub kind: String,
    /// The name the link gave, as the sender said it.
    #[serde(default)]
    pub name: String,
    pub at: u64,
    /// The answer has been left for the sender.
    #[serde(default)]
    pub answered: bool,
    /// The invite's public key, from the link: what the answer is sealed to.
    #[serde(default)]
    pub k: String,
    /// When this Vault learned that the invite no longer stands: taken
    /// back, declined, or run out.
    #[serde(default)]
    pub closed: Option<u64>,
    /// The invite's own secret, when the link carried one, until the answer
    /// is left: what the invite carries is taken first, on this try or a
    /// later one, because the service empties it once the invite is answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<String>,
}

/// One at a time: opening a link and the round that leaves answers would
/// otherwise both finish the same invite, and the round's answer empties
/// what the invite carries before the opening has read it.
static ANSWERING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What follows the `#` of an emailed link: who sent it, the one-time
/// code, what kind of thing it is, and its name, which the email also
/// says. The page the link opens shows these without asking anyone.
pub(crate) fn fragment(from: &str, code: &str, kind: &str, name: &str, k: &str) -> String {
    fragment_with(from, code, kind, name, k, None)
}

/// The same, and with `s` the invite's own secret: the sender chose "they
/// can open it without waiting", so whoever holds the link can open what
/// the invite carries with nobody's Vault answering.
pub(crate) fn fragment_with(from: &str, code: &str, kind: &str, name: &str, k: &str, s: Option<&str>) -> String {
    let name = one_line(name);
    let mut value = json!({ "v": 1, "from": from, "code": code, "kind": kind, "name": name, "k": k });
    if let Some(s) = s {
        value["s"] = json!(s);
    }
    B64URL.encode(value.to_string())
}

/// The invite's secret, when the link carries it.
pub(crate) fn secret_in(link: &str) -> Option<[u8; 32]> {
    let part = link.trim().rsplit('#').next()?.split('.').next()?;
    let value: Value = serde_json::from_slice(&B64URL.decode(part).ok()?).ok()?;
    B64URL.decode(value.get("s")?.as_str()?).ok()?.try_into().ok()
}

/// A new invite key: its seed as the private record keeps it, and its
/// public half as the link carries it.
pub(crate) fn new_invite_key() -> (String, String) {
    let mut seed = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut seed);
    (B64.encode(seed), public_of(&seed))
}

fn public_of(seed: &[u8; 32]) -> String {
    B64URL.encode(ed25519_dalek::SigningKey::from_bytes(seed).verifying_key().to_bytes())
}

fn seed_of(sent: &Sent) -> Option<[u8; 32]> {
    seed_of_text(sent.key.as_deref()?)
}

fn seed_of_text(key: &str) -> Option<[u8; 32]> {
    B64.decode(key).ok()?.try_into().ok()
}

const CANNOT_CARRY: &str = "This one cannot be opened without waiting. Send it the ordinary way.";

/// The invite's public key, as the link gives it.
pub(crate) fn key_in(link: &str) -> Option<String> {
    let part = link.trim().rsplit('#').next()?.split('.').next()?;
    let value: Value = serde_json::from_slice(&B64URL.decode(part).ok()?).ok()?;
    let k = value.get("k")?.as_str()?;
    (B64URL.decode(k).ok()?.len() == 32).then(|| k.to_string())
}

/// The answer as it is left against the invite: sealed to the invite's key.
pub(crate) fn sealed_answer(k: &str, mail: &[u8]) -> Option<String> {
    let key: [u8; 32] = B64URL.decode(k).ok()?.try_into().ok()?;
    crate::delivery::seal_to(&key, mail).ok().map(|sealed| B64.encode(sealed))
}

/// An answer read back with the invite's seed.
pub(crate) fn opened_answer(seed: &[u8; 32], body: &str) -> Option<Value> {
    serde_json::from_slice(&crate::delivery::open_sealed(seed, &B64.decode(body).ok()?)?).ok()
}

/// The link as the operating system hands it to the Vault when the page's
/// "Open in Flowsta Vault" is pressed: `flowsta://invite/v1?l=<what
/// follows the # of the emailed link>`.
pub(crate) fn link_from_url(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("flowsta://invite/v1?l=")?;
    let part = rest.split('&').next()?;
    read_fragment(part).map(|_| format!("#{part}"))
}

/// Links handed over by the operating system and not opened yet: the
/// Vault may be locked, or still starting.
static HELD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Holds an emailed link for the next round. False when the URL is not one.
pub(crate) fn hold_link(url: &str) -> bool {
    let Some(link) = link_from_url(url) else { return false };
    let mut held = HELD.lock().unwrap();
    if !held.contains(&link) && held.len() < 20 {
        held.push(link);
    }
    true
}

/// Reads a link, or only what follows its `#`. The email's own link has a
/// second part after a `.`, made by Flowsta and never seen by the sender:
/// see [`confirm_token`].
pub(crate) fn read_fragment(link: &str) -> Option<(String, String, String)> {
    let part = link.trim().rsplit('#').next()?.split('.').next()?;
    let value: Value = serde_json::from_slice(&B64URL.decode(part).ok()?).ok()?;
    if value.get("v").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let (from, code, kind) = (text("from")?, text("code")?, text("kind")?);
    (flowsta_agreements::did_key(&from).is_some() && code_reads(&code) && ["team", "agreement"].contains(&kind.as_str())).then_some((from, code, kind))
}

/// The name the link gives for what the person is invited to. Shown as
/// what the sender said, until the invite itself arrives.
pub(crate) fn name_in(link: &str) -> Option<String> {
    let part = link.trim().rsplit('#').next()?.split('.').next()?;
    let value: Value = serde_json::from_slice(&B64URL.decode(part).ok()?).ok()?;
    value.get("name").and_then(Value::as_str).map(|name| name.chars().take(200).collect())
}

/// The part of an emailed link that shows its holder received the email:
/// what lets a new identity's address be confirmed without a second email.
pub(crate) fn confirm_token(link: &str) -> Option<String> {
    let mut parts = link.trim().rsplit('#').next()?.split('.');
    parts.next()?;
    parts.next().filter(|token| (16..=128).contains(&token.len()) && token.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')).map(str::to_string)
}

/// What a request for an invite email is signed over besides the address
/// and the code: every word of the email and the link, as the service
/// works it out.
pub(crate) fn signed_parts(kind: &str, name: &str, note: &str, sender_name: &str, username: &str, fragment: &str) -> Vec<String> {
    [kind, name, note, sender_name, username, fragment].iter().map(|part| hex::encode(Sha256::digest(part.as_bytes()))).collect()
}

fn code_reads(code: &str) -> bool {
    (32..=128).contains(&code.len()) && code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// An address as Flowsta fingerprints it.
pub(crate) fn address_hash(email: &str) -> String {
    hex::encode(Sha256::digest(email.trim().to_lowercase().as_bytes()))
}

/// What the receiver signs: this identity opened the link with this code.
pub(crate) fn answer_text(code: &str, who: &str, at: u64) -> String {
    format!("{ANSWER_LABEL}{code}:{who}:{at}")
}

/// The plain text of the answer left in the sender's mailbox.
pub(crate) fn answer_mail(mail_format: &str, code: &str, signed: &teams::Signature) -> Vec<u8> {
    json!({ "mail": mail_format, "kind": ANSWER_KIND, "code": code, "signed": signed.to_value() }).to_string().into_bytes()
}

/// Who answers, when the mail is an answer and its signature holds.
pub(crate) fn answer_of(mail: &Value, records: &impl flowsta_certificates::Records) -> Option<(String, String)> {
    let code = mail.get("code")?.as_str()?;
    let signed = teams::Signature::from_value(mail.get("signed")?).ok()?;
    signed.holds(&answer_text(code, &signed.signer, signed.at), records).ok()?;
    Some((code.to_string(), signed.signer))
}

async fn sent_all(state: &Arc<AppState>) -> Result<Vec<(Sent, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state).await?.into_iter().filter(|item| item.entry_type == SENT_ENTRY).filter_map(|item| serde_json::from_value::<Sent>(item.body).ok().map(|sent| (sent, item.action_hash))).collect())
}

async fn opened_all(state: &Arc<AppState>) -> Result<Vec<(Opened, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state).await?.into_iter().filter(|item| item.entry_type == OPENED_ENTRY).filter_map(|item| serde_json::from_value::<Opened>(item.body).ok().map(|opened| (opened, item.action_hash))).collect())
}

async fn keep<T: Serialize>(state: &Arc<AppState>, entry: &str, code: &str, record: &T, have: Option<String>) -> Result<(), String> {
    let body = serde_json::to_value(record).map_err(|e| e.to_string())?;
    let now = crate::agreements::now_ms();
    match have {
        Some(action_hash) => crate::sealed::sealed_replace_inner(state, &action_hash, entry.to_string(), body, Vec::new(), now).await.map(|_| ()),
        None => crate::sealed::sealed_store_spec(state, crate::sealed::StoreSpec { entry_type: entry.to_string(), body, refs: Vec::new(), created_at: now, id: Some(format!("{entry}:{code}")), updated_at: Some(now), deleted: false }, None).await.map(|_| ()),
    }
}

async fn keep_sent(state: &Arc<AppState>, sent: &Sent) -> Result<(), String> {
    let have = sent_all(state).await?.into_iter().find(|(have, _)| have.code == sent.code).map(|(_, hash)| hash);
    keep(state, SENT_ENTRY, &sent.code, sent, have).await
}

/// A name as the email will say it: nothing that hides or reorders text,
/// one line. The service does the same, and the link must say the same.
pub(crate) fn one_line(text: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{85}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    // Runs of control characters become one space, as the service does it.
    let mut out = String::new();
    let mut chars = text.chars().filter(|c| !hidden(*c)).peekable();
    while let Some(c) = chars.next() {
        if (c as u32) < 0x20 || c as u32 == 0x7f {
            while chars.peek().is_some_and(|n| (*n as u32) < 0x20 || *n as u32 == 0x7f) {
                chars.next();
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn address_reads(email: &str) -> Result<String, String> {
    let email = email.trim().to_string();
    if !email.contains('@') || email.len() > 254 || email.chars().any(char::is_whitespace) {
        return Err("That does not read as an email address.".into());
    }
    Ok(email)
}

/// Asks Flowsta to email one invite. Gives the code the link carries.
async fn send_email(state: &Arc<AppState>, me: &str, kind: &str, title: &str, email: &str, note: &str, k: &str, ready: Option<(&str, &str)>) -> Result<(String, u64), String> {
    let title = &one_line(title);
    let username = crate::agreements::my_username(state).ok_or("Inviting by email needs a username, so the email can say who you are. Choose one in your Vault first.")?;
    let mut raw = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut raw);
    let code = B64URL.encode(raw);
    let identity = B64.encode(flowsta_agreements::did_key(me).ok_or("no identity")?);
    let device = B64.encode(crate::device_registry::device_public().ok_or("Unlock your Vault first.")?);
    let at = crate::agreements::now_ms();
    let link_part = fragment_with(me, &code, kind, title, k, ready.map(|(s, _)| s));
    let mut over = vec![address_hash(email), code.clone()];
    over.extend(signed_parts(kind, title, note, &username, &username, &link_part));
    let mut asking = json!({ "email": email, "kind": kind, "name": title, "note": note, "sender_name": username, "username": username, "code": code, "fragment": link_part });
    if let Some((_, carried)) = ready {
        over.push(hex::encode(Sha256::digest(carried.as_bytes())));
        asking["ready"] = json!(carried);
    }
    let (_, signature) = crate::device_registry::sign_as_device(crate::delivery::collect_message("invite-email", &identity, &device, at, &over).as_bytes()).ok_or("Unlock your Vault first.")?;
    asking["identity"] = json!(me);
    asking["device"] = json!(device);
    asking["at"] = json!(at);
    asking["signature"] = json!(B64.encode(signature));
    let asked = crate::delivery::post_mail("invite-email", asking).await;
    if let Err(why) = asked {
        return Err(match why.as_str() {
            "asked_not_to_be_emailed" => "This address has asked not to be emailed by Flowsta. Send them the link yourself.".to_string(),
            "too_many_today" => "You have sent as many invites by email as one day allows. Try again tomorrow.".to_string(),
            "too_many_to_this_address" => "This address has been sent as many invites as one day allows. Try again tomorrow, or send them the link yourself.".to_string(),
            "try_later" => "Flowsta is not sending invite emails right now. Try again later.".to_string(),
            "words_not_allowed" => "The name, your username and your note cannot hold a web address or anything that reads as one. The only link in the email is the invite itself.".to_string(),
            "needs_confirmed_address_and_username" => "Inviting by email needs a confirmed email address and a username of your own.".to_string(),
            "invalid_email" => "That does not read as an email address.".to_string(),
            "email_not_sent" => "The email could not be sent. Nothing was changed; try again.".to_string(),
            "too_big_to_carry" => "This is too big to open without waiting. Send it the ordinary way.".to_string(),
            other => format!("The invite was not sent ({other})."),
        });
    }
    Ok((code, at))
}

/// Invites someone to a team by their email address. Gives the code.
pub(crate) async fn invite_to_team(state: &Arc<AppState>, team: &str, email: &str, roles: Vec<String>, until: Option<u64>, note: Option<String>, without_waiting: bool) -> Result<String, String> {
    let email = address_reads(email)?;
    let (me, title) = crate::team_home::title_for(state, team).await?;
    crate::agreements::my_username(state).ok_or("Inviting by email needs a username, so the email can say who you are. Choose one in your Vault first.")?;
    if roles.is_empty() {
        return Err("Say which role they are invited to.".into());
    }
    // Only someone who may add a person with this role sends the team's invite.
    let (_, _, _, _, record) = crate::team_home::open_team(state, team).await?;
    let (_, _, may_invite_as) = crate::team_home::standing_in(&record.state, &me, crate::agreements::now_ms());
    if roles.iter().any(|role| !may_invite_as.contains(role)) {
        return Err("The team's agreement does not let you invite someone to this role.".into());
    }
    if sent_all(state).await?.iter().any(|(have, _)| have.team.as_deref() == Some(team) && have.state == "sent" && address_hash(&have.email) == address_hash(&email)) {
        return Err("An invite to this address is already waiting.".into());
    }
    let note = note.map(|note| note.trim().to_string()).unwrap_or_default();
    let (key, k) = new_invite_key();
    // The change that will add them is fixed now, with nobody named, and
    // the invite's key certified for it: a locked Vault can then send the
    // invite the moment the link is opened.
    let now = crate::agreements::now_ms();
    let agreement = crate::team_home::agreement_of(state, team).await?;
    let mut prepared = json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": { "act": "add", "member": "", "kind": "person", "roles": roles, "agreement": agreement }, "by": me, "at": now, "open_until": now + OPEN_FOR_MS });
    // In the team until a day, when the invite says so.
    if let Some(until) = until {
        prepared["change"]["until"] = json!(until);
    }
    let grant = team_change(&prepared, &me).as_ref().and_then(teams::invite_scope).and_then(|scope| grant_for(state, &me, &k, &scope)).and_then(|certificate| serde_json::to_value(certificate).ok());
    let prepared = grant.is_some().then_some(prepared);
    let s = seed_of_text(&key).map(|seed| B64URL.encode(seed));
    let ready = match (without_waiting, &prepared, &grant, &s) {
        (false, ..) => None,
        (true, Some(prepared), Some(grant), Some(s)) => {
            let history = crate::team_home::history_for(state, team).await.ok_or("The team's history is not here to send along.")?;
            Some((s.as_str(), carried(&k, roles.first().map(String::as_str).unwrap_or_default(), prepared, grant, Some(&(team.to_string(), history))).ok_or(CANNOT_CARRY)?))
        }
        _ => return Err(CANNOT_CARRY.into()),
    };
    let (code, at) = send_email(state, &me, "team", &title, &email, &note, &k, ready.as_ref().map(|(s, carried)| (*s, carried.as_str()))).await?;
    keep_sent(state, &Sent { code: code.clone(), email, kind: "team".into(), team: Some(team.to_string()), agreement: None, roles, until, name: title, note, at, state: "sent".into(), answered_by: None, proposal: None, problem: None, key: Some(key), prepared, grant, ready: without_waiting }).await?;
    Ok(code)
}

/// How long the change an emailed team invite fixes stays open: as long
/// as the emailed link itself.
const OPEN_FOR_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// The change an emailed team invite fixed, with `who` as the person added.
pub(crate) fn team_change(prepared: &Value, who: &str) -> Option<teams::Proposal> {
    let mut value = prepared.clone();
    *value.get_mut("change")?.get_mut("member")? = json!(who);
    teams::Proposal::from_value(&value).ok()
}

/// What an invite carries for "they can open it without waiting": the
/// change or the agreement as fixed, and the grant of the invite's key,
/// sealed to that key. With the key's secret, which the link carries,
/// the receiver's Vault does what the sender's locked Vault would.
fn carried(k: &str, role: &str, prepared: &Value, grant: &Value, team: Option<&(String, crate::team_home::History)>) -> Option<String> {
    Some(sealed_answer(k, json!({ "v": 1, "role": role, "prepared": prepared, "grant": grant, "team": team.map(|(team, history)| json!({ "team": team, "history": history })) }).to_string().as_bytes())?).filter(|sealed| sealed.len() <= MAX_CARRIED)
}

/// The most an invite carries, as the service takes it.
const MAX_CARRIED: usize = 150_000;

/// Opens what an invite carries, in the receiver's Vault, and leaves the
/// invite or the agreement in this identity's own mailbox: it is then
/// taken exactly as if the sender's Vault had sent it. Everything in it
/// is checked against the sender the link names before it is left.
async fn take_carried(me: &str, from: &str, code: &str, kind: &str, k: &str, seed: [u8; 32]) -> Result<(), String> {
    if public_of(&seed) != k || from == me {
        return Err("The link's secret is not this invite's.".into());
    }
    let got = crate::delivery::post_mail("invite/ready", json!({ "code": code })).await?;
    let mail = carried_mail(me, from, code, kind, seed, got.get("ready").and_then(Value::as_str).ok_or("nothing is carried")?, crate::agreements::now_ms())?;
    crate::delivery::leave(me, &mail).await.map(|_| ())
}

/// The mail a carried invite makes for `me`, checked as it will be read.
fn carried_mail(me: &str, from: &str, code: &str, kind: &str, seed: [u8; 32], body: &str, now: u64) -> Result<Vec<u8>, String> {
    let value = opened_answer(&seed, body).ok_or("What the invite carries does not open with this link.")?;
    let team = match value.get("team").filter(|team| !team.is_null()) {
        Some(team) => Some((team.get("team").and_then(Value::as_str).ok_or("no team")?.to_string(), serde_json::from_value(team.get("history").cloned().ok_or("no history")?).map_err(|_| "the history does not read")?)),
        None => None,
    };
    // What it carries is what the link and the email said it was.
    let team: Option<(String, crate::team_home::History)> = team;
    if (kind == "team") != team.is_some() || team.as_ref().is_some_and(|(team, _)| value.get("prepared").and_then(|prepared| prepared.get("team")).and_then(Value::as_str) != Some(team.as_str())) {
        return Err("What the invite carries is not what its link says.".into());
    }
    let held = LockedInvite {
        code: code.to_string(),
        seed,
        role: value.get("role").and_then(Value::as_str).unwrap_or_default().to_string(),
        maker: from.to_string(),
        prepared: value.get("prepared").cloned().ok_or("nothing prepared")?,
        grant: serde_json::from_value(value.get("grant").cloned().ok_or("no grant")?).map_err(|_| "the grant does not read")?,
        team,
    };
    match held.team {
        Some(_) => invited_by_key(&held, me, now).map(|mail| mail.to_string().into_bytes()),
        None => made_by_invite(&held, me, now).map(|(document, record)| crate::delivery::agreement_mail(&flowsta_agreements::write_file(&document, &[record]))),
    }
}

/// The places a draft holds open in one role: where a party is not named yet.
pub(crate) fn open_places(document: &Value, role: &str) -> usize {
    parties_of(document, role).map_or(0, |list| list.iter().filter(|party| party.get("open").is_some()).count())
}

fn parties_of<'a>(document: &'a Value, role: &str) -> Option<&'a Vec<Value>> {
    document.get("blocks")?.as_array()?.iter().find(|block| block.get("block").and_then(Value::as_str) == Some("parties"))?.get("roles")?.get(role)?.as_array()
}

/// The draft with `who` in the first place its role holds open. None when
/// the role has no open place, or `who` is already a party.
pub(crate) fn with_party(document: &Value, role: &str, who: &str) -> Option<Value> {
    let mut document = document.clone();
    let blocks = document.get_mut("blocks")?.as_array_mut()?;
    let roles = blocks.iter_mut().find(|block| block.get("block").and_then(Value::as_str) == Some("parties"))?.get_mut("roles")?.as_object_mut()?;
    if roles.values().any(|list| list.as_array().is_some_and(|list| list.iter().any(|party| party.as_str() == Some(who)))) {
        return None;
    }
    let place = roles.get_mut(role)?.as_array_mut()?.iter_mut().find(|party| party.get("open").is_some())?;
    *place = json!(who);
    Some(document)
}

/// Invites someone to a draft agreement by their email address, into a
/// place the draft holds open in `role`. The agreement is sent for
/// signing once everyone invited to it this way has opened their link.
pub(crate) async fn invite_to_agreement(state: &Arc<AppState>, key: &str, role: &str, email: &str, note: Option<String>) -> Result<String, String> {
    let email = address_reads(email)?;
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let Some((draft, _, _)) = crate::agreements::find(state, key).await? else { return Err("This draft is no longer here.".into()) };
    if !draft.draft {
        return Err("This agreement was already sent. Someone new is invited with \"Suggest a change\".".into());
    }
    let waiting: Vec<Sent> = sent_all(state).await?.into_iter().map(|(sent, _)| sent).filter(|sent| holds_place(sent, key)).collect();
    if waiting.iter().any(|sent| address_hash(&sent.email) == address_hash(&email)) {
        return Err("An invite to this address is already waiting.".into());
    }
    if open_places(&draft.document, role) <= waiting.iter().filter(|sent| sent.roles.first().map(String::as_str) == Some(role)).count() {
        return Err("The draft holds no open place in that role for them.".into());
    }
    let title = draft.document.get("title").and_then(Value::as_str).unwrap_or("An agreement").to_string();
    let note = note.map(|note| note.trim().to_string()).unwrap_or_default();
    let (key, k) = new_invite_key();
    let (code, at) = send_email(state, &me, "agreement", &title, &email, &note, &k, None).await?;
    keep_sent(state, &Sent { code: code.clone(), email, kind: "agreement".into(), team: None, agreement: Some(key.to_string()), roles: vec![role.to_string()], until: None, name: title, note, at, state: "sent".into(), answered_by: None, proposal: None, problem: None, key: Some(key), prepared: None, grant: None, ready: false }).await?;
    Ok(code)
}

fn role_names(document: &Value) -> Vec<String> {
    document
        .get("blocks")
        .and_then(Value::as_array)
        .and_then(|blocks| blocks.iter().find(|block| block.get("block").and_then(Value::as_str) == Some("parties")))
        .and_then(|block| block.get("roles"))
        .and_then(Value::as_object)
        .map(|roles| roles.keys().cloned().collect())
        .unwrap_or_default()
}

/// The role with an open place nobody is noted or invited for yet, given
/// how many each role already has. None when every open place is spoken for.
pub(crate) fn free_role(document: &Value, taken: &[String]) -> Option<String> {
    role_names(document).into_iter().find(|role| open_places(document, role) > taken.iter().filter(|have| *have == role).count())
}

fn holds_place(sent: &Sent, key: &str) -> bool {
    sent.agreement.as_deref() == Some(key) && (sent.state == "to_send" || sent.state == "sent")
}

/// Notes an address for an open place of a draft. Nothing is emailed until
/// the draft's maker sends the invites.
pub(crate) async fn note_for_agreement(state: &Arc<AppState>, key: &str, email: &str) -> Result<(), String> {
    let email = address_reads(email)?;
    let Some((draft, _, _)) = crate::agreements::find(state, key).await? else { return Err("This draft is no longer here.".into()) };
    if !draft.draft {
        return Err("This agreement was already sent.".into());
    }
    let held: Vec<Sent> = sent_all(state).await?.into_iter().map(|(sent, _)| sent).filter(|sent| holds_place(sent, key)).collect();
    if held.iter().any(|sent| address_hash(&sent.email) == address_hash(&email)) {
        return Err("That address is already on this draft.".into());
    }
    let taken: Vec<String> = held.iter().filter_map(|sent| sent.roles.first().cloned()).collect();
    let role = free_role(&draft.document, &taken).ok_or("The draft holds no open place for them.")?;
    let mut raw = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut raw);
    let title = draft.document.get("title").and_then(Value::as_str).unwrap_or("An agreement").to_string();
    keep_sent(state, &Sent { code: B64URL.encode(raw), email, kind: "agreement".into(), team: None, agreement: Some(key.to_string()), roles: vec![role], until: None, name: title, note: String::new(), at: crate::agreements::now_ms(), state: "to_send".into(), answered_by: None, proposal: None, problem: None, key: None, prepared: None, grant: None, ready: false }).await
}

/// Emails every address noted on a draft. Gives how many were sent. From
/// then until each is opened or taken back, the draft is not edited: it
/// goes out as it stands when the last of them opens their link.
pub(crate) async fn send_noted(state: &Arc<AppState>, key: &str, note: Option<String>, without_waiting: bool) -> Result<usize, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let Some((draft, _, _)) = crate::agreements::find(state, key).await? else { return Err("This draft is no longer here.".into()) };
    if !draft.draft {
        return Err("This agreement was already sent.".into());
    }
    let title = draft.document.get("title").and_then(Value::as_str).unwrap_or("An agreement").to_string();
    let note = note.map(|note| note.trim().to_string()).unwrap_or_default();
    let mut sent_now = 0;
    let to_send: Vec<(Sent, String)> = sent_all(state).await?.into_iter().filter(|(sent, _)| sent.agreement.as_deref() == Some(key) && sent.state == "to_send").collect();
    // One invited place: the agreement is fixed now, and the invite's key
    // certified for it, so a locked Vault can finish it. With more than
    // one, each answer is taken once this Vault is unlocked.
    let alone = to_send.len() == 1 && !waits_on_invites(state, key).await?;
    if without_waiting && !alone {
        return Err("Opening without waiting works when one person is invited by email. Send it the ordinary way.".into());
    }
    let (cache, reserved) = crate::allowance::now(state, &me).await?;
    for (noted, hash) in to_send {
        let (seed, k) = new_invite_key();
        let role = noted.roles.first().cloned().unwrap_or_default();
        let prepared = if alone { prepared_document(&draft.document, &role, &me, crate::agreements::now_ms(), cache.as_ref(), reserved) } else { None };
        let grant = prepared.as_ref().and_then(|document| grant_for(state, &me, &k, &flowsta_agreements::invite_scope_as_it_stands(document))).and_then(|certificate| serde_json::to_value(certificate).ok());
        let s = seed_of_text(&seed).map(|seed| B64URL.encode(seed));
        let ready = match (without_waiting, &prepared, &grant, &s) {
            (false, ..) => None,
            (true, Some(prepared), Some(grant), Some(s)) => Some((s.as_str(), carried(&k, &role, prepared, grant, None).ok_or(CANNOT_CARRY)?)),
            _ => return Err(CANNOT_CARRY.into()),
        };
        let (code, at) = send_email(state, &me, "agreement", &title, &noted.email, &note, &k, ready.as_ref().map(|(s, carried)| (*s, carried.as_str()))).await?;
        let prepared = if grant.is_some() { prepared } else { None };
        keep_sent(state, &Sent { code, at, state: "sent".into(), name: title.clone(), note: note.clone(), key: Some(seed), prepared, grant, ready: without_waiting, ..noted }).await?;
        crate::sealed::sealed_delete_inner(state, &hash).await?;
        sent_now += 1;
    }
    Ok(sent_now)
}

/// Takes back the invites of a draft that nobody has opened yet, so it
/// can be edited again. Their links stop working; the addresses stay noted.
/// One sent to be opened without waiting is taken back only once the
/// service has heard: until then its link still opens it. What someone
/// opened before that stays with them, made but signed by nobody.
pub(crate) async fn take_back(state: &Arc<AppState>, key: &str) -> Result<usize, String> {
    let mut taken = 0;
    for (mut sent, _) in sent_all(state).await?.into_iter().filter(|(sent, _)| sent.agreement.as_deref() == Some(key) && sent.state == "sent") {
        close_link(&sent).await?;
        sent.state = "to_send".into();
        sent.prepared = None;
        sent.grant = None;
        keep_sent(state, &sent).await?;
        LOCKED.lock().unwrap().retain(|held| held.code != sent.code);
        taken += 1;
    }
    Ok(taken)
}

/// The link of an invite stops working. Best effort for an ordinary one:
/// without it the link still opens, and its answer finds no invite waiting.
async fn close_link(sent: &Sent) -> Result<(), String> {
    let declined = crate::delivery::post_mail("invite/decline", json!({ "code": sent.code })).await;
    if sent.ready && declined.as_ref().is_err_and(|why| why != "not_found") {
        return Err("This invite can be opened without your Vault, so taking it back needs Flowsta to hear. Check your connection and try again.".into());
    }
    Ok(())
}

/// An invite to a team that was emailed and not opened yet, for the team's page.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct EmailedOut {
    pub code: String,
    pub email: String,
    pub roles: Vec<String>,
    pub until: Option<u64>,
}

/// Every team invite this person emailed that nobody has opened yet, with its team.
pub(crate) async fn emailed_to_teams(state: &Arc<AppState>) -> Vec<(String, EmailedOut)> {
    still_to_open(sent_all(state).await.unwrap_or_default().into_iter().map(|(sent, _)| sent).collect())
}

fn still_to_open(sent: Vec<Sent>) -> Vec<(String, EmailedOut)> {
    let mut open: Vec<Sent> = sent.into_iter().filter(|sent| sent.state == "sent").collect();
    open.sort_by_key(|sent| sent.at);
    open.into_iter().filter_map(|sent| Some((sent.team?, EmailedOut { code: sent.code, email: sent.email, roles: sent.roles, until: sent.until }))).collect()
}

const OPENED_ALREADY: &str = "They have opened this invite already.";

/// Takes back a team's invite that was emailed and not opened yet. Once
/// opened, it is a change on the team's page and is taken back there.
pub(crate) async fn take_back_from_team(state: &Arc<AppState>, team: &str, code: &str) -> Result<(), String> {
    let waiting = |all: Vec<(Sent, String)>| all.into_iter().map(|(sent, _)| sent).find(|sent| sent.code == code && sent.team.as_deref() == Some(team) && sent.state == "sent").ok_or(OPENED_ALREADY);
    let sent = waiting(sent_all(state).await?)?;
    close_link(&sent).await?;
    // Read again: it may have been opened while the service was asked.
    let mut sent = waiting(sent_all(state).await?)?;
    sent.state = "taken_back".into();
    sent.prepared = None;
    sent.grant = None;
    keep_sent(state, &sent).await?;
    LOCKED.lock().unwrap().retain(|held| held.code != sent.code);
    Ok(())
}

#[tauri::command]
pub async fn team_email_take_back(team: String, code: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    take_back_from_team(&state, &team, &code).await
}

/// Is this draft waiting for someone to open an emailed invite?
pub(crate) async fn waits_on_invites(state: &Arc<AppState>, key: &str) -> Result<bool, String> {
    Ok(sent_all(state).await?.iter().any(|(sent, _)| sent.agreement.as_deref() == Some(key) && sent.state == "sent"))
}

/// Forgets what was noted or sent for a draft that is deleted.
pub(crate) async fn forget_draft(state: &Arc<AppState>, key: &str) -> Result<(), String> {
    take_back(state, key).await?;
    for (_, hash) in sent_all(state).await?.into_iter().filter(|(sent, _)| holds_place(sent, key)) {
        crate::sealed::sealed_delete_inner(state, &hash).await?;
    }
    Ok(())
}

/// An address on a draft, as its page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlaceOut {
    pub email: String,
    pub role: String,
    /// "to_send", "sent", "opened", "declined" or "ran_out".
    pub state: String,
    /// Sent with "they can open it without waiting".
    pub without_waiting: bool,
}

#[tauri::command]
pub async fn agreement_email_places(key: String, state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<PlaceOut>, String> {
    Ok(sent_all(&state)
        .await?
        .into_iter()
        .filter(|(sent, _)| sent.agreement.as_deref() == Some(key.as_str()))
        .map(|(sent, _)| PlaceOut { email: sent.email, role: sent.roles.first().cloned().unwrap_or_default(), state: sent.state, without_waiting: sent.ready })
        .collect())
}

#[tauri::command]
pub async fn agreement_email_note(key: String, email: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    note_for_agreement(&state, &key, &email).await
}

#[tauri::command]
pub async fn agreement_email_send(key: String, note: Option<String>, without_waiting: Option<bool>, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    send_noted(&state, &key, note, without_waiting.unwrap_or(false)).await
}

#[tauri::command]
pub async fn agreement_email_take_back(key: String, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    take_back(&state, &key).await
}

/// An identity nobody holds, standing in the invited place while the
/// cover is worked out for the agreement as it will be once someone is named.
fn placeholder_did() -> String {
    flowsta_agreements::did_of(&Sha256::digest(b"flowsta-invite-placeholder").into())
}

/// The draft as it will go out, with everything but the invited person
/// fixed now: who made it, when, until when it can be signed, its cover.
/// Their place reads "Invited by email". None when the draft holds more
/// than that one invited place, or does not pass the check.
pub(crate) fn prepared_document(draft: &Value, role: &str, me: &str, now: u64, cache: Option<&crate::quota_cache::QuotaCache>, reserved: u32) -> Option<Value> {
    let stand_in = placeholder_did();
    let named = with_party(draft, role, &stand_in)?;
    let covered = crate::agreements::with_cover(&named, me, now, cache, reserved).ok()?;
    let (mut document, _) = crate::agreements::final_document(&covered, me, now).ok()?;
    // The people who start a team name their keys in its agreement, and the
    // invited person's are known once they have answered: it is made then.
    if crate::phrase_keys::starts_a_team(&document) {
        return None;
    }
    let scope = flowsta_agreements::invite_scope(&document, &stand_in)?;
    let place = document.get_mut("blocks")?.as_array_mut()?.iter_mut().find(|block| block.get("block").and_then(Value::as_str) == Some("parties"))?.get_mut("roles")?.get_mut(role)?.as_array_mut()?.iter_mut().find(|party| party.as_str() == Some(stand_in.as_str()))?;
    *place = json!({ "open": flowsta_agreements::INVITED_PLACE });
    (flowsta_agreements::invite_scope_as_it_stands(&document) == scope).then_some(document)
}

/// The identity certifies the invite's key for that one document, and
/// this device approves it, as it would a new device.
fn grant_for(state: &Arc<AppState>, me: &str, k: &str, scope: &str) -> Option<flowsta_certificates::DeviceCertificate> {
    use flowsta_certificates::{Approval, Capability, DeviceCertificate};
    let seed = crate::delivery::identity_seed(state)?;
    let identity = flowsta_agreements::did_key(me)?;
    if flowsta_certificates::public_key(&seed) != identity {
        return None;
    }
    let key: [u8; 32] = B64URL.decode(k).ok()?.try_into().ok()?;
    let mut certificate = DeviceCertificate::issue(&seed, key, scope, &[Capability::Invite], crate::agreements::now_ms());
    if let Some(own) = crate::certificate::held(state).filter(|own| own.grants(Capability::Approve)) {
        let (_, signature) = crate::device_registry::sign_as_device(certificate.statement().as_bytes())?;
        certificate.approval = Some(Box::new(Approval { certificate: own, signature }));
    }
    Some(certificate)
}

/// What a locked Vault holds of an invite it can finish: the invite's own
/// key and what that key was certified for. Nothing of the identity.
#[derive(Clone)]
struct LockedInvite {
    code: String,
    seed: [u8; 32],
    role: String,
    maker: String,
    prepared: Value,
    grant: flowsta_certificates::DeviceCertificate,
    /// For an invite to a team: the team, and its history as this Vault
    /// last read it unlocked, which the invited person reads the team from.
    team: Option<(String, crate::team_home::History)>,
}

/// Held in memory while the Vault runs, across a lock. Replaced at every
/// unlocked round by what the identity then unlocked has waiting.
static LOCKED: std::sync::Mutex<Vec<LockedInvite>> = std::sync::Mutex::new(Vec::new());

fn hold_for_lock(me: &str, waiting: &[Sent], histories: &[(String, crate::team_home::History)]) {
    let held = waiting
        .iter()
        .filter_map(|sent| {
            let team = match &sent.team {
                Some(team) => Some(histories.iter().find(|(of, _)| of == team).cloned()?),
                None => None,
            };
            Some(LockedInvite {
                code: sent.code.clone(),
                seed: seed_of(sent)?,
                role: sent.roles.first()?.clone(),
                maker: me.to_string(),
                prepared: sent.prepared.clone()?,
                grant: serde_json::from_value(sent.grant.clone()?).ok()?,
                team,
            })
        })
        .collect();
    *LOCKED.lock().unwrap() = held;
}

/// The invite to a team sent by an invite's key, for whoever answered: the
/// change with them named, signed for whoever invited them with the
/// invite's key. Checked here as their Vault will check it.
fn invited_by_key(held: &LockedInvite, who: &str, now: u64) -> Result<Value, String> {
    use ed25519_dalek::Signer;
    let (team, history) = held.team.as_ref().ok_or("This invite is not to a team.")?;
    let proposal = team_change(&held.prepared, who).ok_or("The change this invite fixed does not read.")?;
    let key = ed25519_dalek::SigningKey::from_bytes(&held.seed);
    let signature = teams::Signature { signer: held.maker.clone(), at: now, device_key: Some(key.verifying_key().to_bytes()), certificate: Some(held.grant.clone()), keys: None, signature: key.sign(teams::sign_text(team, &proposal.hash(), &held.maker, now).as_bytes()).to_bytes().to_vec() };
    let invite = crate::team_home::Invite { team: team.clone(), proposal: proposal.to_value(), signatures: vec![signature.to_value()], history: history.clone(), at: now, answer: None, sent_to: Vec::new(), declined: false, used: false };
    invite.reads(who, &flowsta_certificates::NoRecords)?;
    Ok(json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": crate::team_home::INVITE_KIND, "team": team, "proposal": invite.proposal, "signatures": invite.signatures, "history": invite.history }))
}

/// Empties what is held for a lock. For a test that shows the receiver's
/// Vault finishing an invite with no Vault of the sender's taking part.
#[cfg(debug_assertions)]
pub(crate) fn forget_held_for_lock() {
    LOCKED.lock().unwrap().clear();
}

/// The agreement made by an invite's key, for whoever answered: the
/// document with them named, and its "made" record. Checked here as their
/// Vault will check it.
fn made_by_invite(held: &LockedInvite, who: &str, now: u64) -> Result<(Value, Value), String> {
    use ed25519_dalek::Signer;
    let document = with_party(&held.prepared, &held.role, who).ok_or("They are already a party, or the place is gone.")?;
    let agreement = flowsta_agreements::check(&document).map_err(|problems| problems.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" "))?;
    let key = ed25519_dalek::SigningKey::from_bytes(&held.seed);
    let mut made = flowsta_agreements::Signed { act: flowsta_agreements::Act::Made, party: held.maker.clone(), signer: held.maker.clone(), at: now, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: Some(key.verifying_key().to_bytes()), certificate: Some(held.grant.clone()), signature: Vec::new() };
    made.signature = key.sign(made.statement(&agreement.hash).as_bytes()).to_bytes().to_vec();
    let made = made.to_value();
    flowsta_agreements::check_signed(&agreement, &made, &flowsta_certificates::NoRecords)?;
    Ok((document, made))
}

/// A locked Vault's minute: an invite someone has opened is finished with
/// the invite's own key and sent to them. Gives how many were sent.
pub(crate) async fn locked_round() -> usize {
    let held: Vec<LockedInvite> = LOCKED.lock().unwrap().clone();
    if held.is_empty() {
        return 0;
    }
    let Ok(status) = crate::delivery::post_mail("invite/status", json!({ "codes": held.iter().map(|held| held.code.clone()).collect::<Vec<_>>() })).await else { return 0 };
    let mut sent = 0;
    for row in status.get("invites").and_then(Value::as_array).into_iter().flatten() {
        let Some(invite) = row.get("code").and_then(Value::as_str).and_then(|code| held.iter().find(|held| held.code == code)) else { continue };
        if row.get("state").and_then(Value::as_str) != Some("sent") {
            LOCKED.lock().unwrap().retain(|held| held.code != invite.code);
            continue;
        }
        let Some((code, who)) = row.get("answer").and_then(Value::as_str).and_then(|body| opened_answer(&invite.seed, body)).and_then(|mail| answer_of(&mail, &flowsta_certificates::NoRecords)) else { continue };
        if code != invite.code || who == invite.maker {
            continue;
        }
        let now = crate::agreements::now_ms();
        let mail = match invite.team {
            Some(_) => invited_by_key(invite, &who, now).map(|mail| mail.to_string().into_bytes()),
            None => made_by_invite(invite, &who, now).map(|(document, record)| crate::delivery::agreement_mail(&flowsta_agreements::write_file(&document, &[record]))),
        };
        let left = match mail {
            Ok(mail) => crate::delivery::leave(&who, &mail).await.map(|_| ()),
            Err(why) => Err(why),
        };
        match left {
            Ok(()) => {
                // Once is enough: the unlocked Vault takes it from here.
                LOCKED.lock().unwrap().retain(|held| held.code != invite.code);
                sent += 1;
            }
            Err(why) => log::info!("[email invites] locked: an opened invite was not finished (tried again next minute): {}", why),
        }
    }
    sent
}

/// Opens an emailed link in this Vault: the answer goes to whoever sent it.
pub(crate) async fn open(state: &Arc<AppState>, link: &str) -> Result<Opened, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let (from, code, kind) = read_fragment(link).ok_or("That is not an invite link from Flowsta.")?;
    if from == me {
        return Err("This is an invite you sent yourself.".into());
    }
    let _one = ANSWERING.lock().await;
    let have = opened_all(state).await?.into_iter().find(|(have, _)| have.code == code);
    let mut opened = have.as_ref().map(|(have, _)| have.clone()).unwrap_or(Opened { code: code.clone(), from, kind, name: name_in(link).unwrap_or_default(), at: crate::agreements::now_ms(), answered: false, k: key_in(link).unwrap_or_default(), closed: None, s: None });
    if !opened.answered && opened.s.is_none() {
        opened.s = secret_in(link).map(|seed| B64URL.encode(seed));
    }
    if have.is_none() {
        keep(state, OPENED_ENTRY, &code, &opened, None).await?;
        // The email's own link shows its holder receives mail at the
        // address it went to. For an identity made with that address this
        // confirms it; for any other, the service changes nothing.
        if let Some(token) = confirm_token(link) {
            if let Err(why) = confirm_address(&me, &token).await {
                log::info!("[email invites] the link did not confirm an address: {}", why);
            }
        }
    }
    answer(state, &me, &mut opened).await?;
    Ok(opened)
}

/// Asks the service to take the emailed link as the confirmation of this
/// identity's address. Signed over the token's fingerprint, never the token.
async fn confirm_address(me: &str, token: &str) -> Result<(), String> {
    let identity = B64.encode(flowsta_agreements::did_key(me).ok_or("no identity")?);
    let device = B64.encode(crate::device_registry::device_public().ok_or("Unlock your Vault first.")?);
    let at = crate::agreements::now_ms();
    let over = vec![hex::encode(Sha256::digest(token.as_bytes()))];
    let (_, signature) = crate::device_registry::sign_as_device(crate::delivery::collect_message("invite-confirm", &identity, &device, at, &over).as_bytes()).ok_or("Unlock your Vault first.")?;
    crate::delivery::post_mail("invite/confirm", json!({ "identity": me, "device": device, "at": at, "signature": B64.encode(signature), "token": token })).await.map(|_| ())
}

/// The service was not reached or was busy: what the invite carries is
/// still there, so nothing is answered yet and the next round tries again.
/// For an hour: after that the answer goes, and the sender's Vault sends it.
fn worth_another_try(why: &str, opened_at: u64, now: u64) -> bool {
    now.saturating_sub(opened_at) < 60 * 60 * 1000 && (why.starts_with("api_unreachable") || why == "mail_failed" || why == "rate_limited")
}

async fn answer(state: &Arc<AppState>, me: &str, opened: &mut Opened) -> Result<bool, String> {
    if opened.answered || opened.closed.is_some() {
        return Ok(false);
    }
    // "They can open it without waiting": the link carried the invite's
    // secret, and this Vault makes the invite or the agreement itself.
    if let Some(seed) = opened.s.as_deref().and_then(|s| B64URL.decode(s).ok()).and_then(|seed| <[u8; 32]>::try_from(seed).ok()) {
        if let Err(why) = take_carried(me, &opened.from, &opened.code, &opened.kind, &opened.k, seed).await {
            if worth_another_try(&why, opened.at, crate::agreements::now_ms()) {
                return Err(why);
            }
            log::info!("[email invites] what the invite carries was not opened here (it arrives from the sender's Vault instead): {}", why);
        }
    }
    let at = crate::agreements::now_ms();
    let signed = crate::team_home::sign_as(state, me, &answer_text(&opened.code, me, at), at)?;
    let mail = answer_mail(crate::delivery::MAIL_FORMAT, &opened.code, &signed);
    match sealed_answer(&opened.k, &mail) {
        // Left against the invite, sealed to its key: any Vault of the
        // sender's reads it, with nothing of the sender's identity.
        Some(body) => match crate::delivery::post_mail("invite/answer", json!({ "code": opened.code, "body": body })).await {
            Ok(_) => {}
            // Someone answered first, or this Vault did and never heard back.
            Err(why) if why == "already_answered" => {}
            // It no longer stands: nothing will arrive, and the person is told.
            Err(why) if why == "not_found" => opened.closed = Some(at),
            Err(why) => return Err(why),
        },
        None => {
            crate::delivery::leave(&opened.from, &mail).await?;
        }
    }
    opened.answered = opened.closed.is_none();
    opened.s = None;
    let have = opened_all(state).await?.into_iter().find(|(have, _)| have.code == opened.code).map(|(_, hash)| hash);
    keep(state, OPENED_ENTRY, &opened.code, opened, have).await?;
    Ok(true)
}

/// An answer arrived in the mail. The first identity to answer an invite
/// that is still waiting is the person invited: this Vault proposes the
/// change that adds them, and the invite itself then goes out the way it
/// does for anyone named by identity.
pub(crate) async fn take_answer(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let Some((code, who)) = answer_of(mail, &flowsta_certificates::NoRecords) else { return Ok(Taken::No) };
    let Some((mut sent, _)) = sent_all(state).await?.into_iter().find(|(sent, _)| sent.code == code) else { return Ok(Taken::No) };
    if sent.state != "sent" || who == me {
        return Ok(Taken::No);
    }
    sent.answered_by = Some(who.clone());
    sent.state = "opened".into();
    if let Some(team) = sent.team.clone() {
        // The change fixed when the invite was sent, so it is the one a
        // locked Vault may already have sent them.
        // One fixed under an earlier version of the agreement is made again under this one.
        let under = match crate::team_home::agreement_of(state, &team).await {
            Ok(agreement) => Some(agreement),
            // Said to the person below.
            Err(why) if crate::team_home::not_in_it(&why) => None,
            // The team does not read here just now.
            Err(_) => return Ok(Taken::NotYet),
        };
        let fixed = sent.prepared.as_ref().and_then(|prepared| team_change(prepared, &who)).filter(|fixed| matches!(&fixed.act, teams::Act::Add { agreement, .. } if Some(agreement) == under.as_ref()));
        let as_sent = fixed.as_ref().map(|fixed| fixed.hash());
        let proposed = match fixed {
            Some(fixed) => crate::team_home::propose_as_written(state, &team, &fixed.to_value()).await,
            None => crate::team_home::propose(state, &team, crate::team_home::invite_change(&who, &sent.roles, sent.until), None).await,
        };
        match proposed {
            Ok((proposal, _)) => sent.proposal = Some(proposal),
            // Nothing is wrong with it: the answer stays in the mailbox, and
            // the next round makes the change.
            Err(why) if crate::team_home::passes(&why, as_sent.is_some()) => return Ok(Taken::NotYet),
            // Made and signed before, and this was not noted here in time.
            Err(why) if why == crate::team_home::SIGNED_ALREADY && as_sent.is_some() => sent.proposal = as_sent,
            Err(why) => {
                sent.state = if why.contains("already in the team") { "already_in".into() } else { sent.state };
                sent.problem = Some(why);
            }
        }
    }
    if let (Some(key), Some(role)) = (sent.agreement.clone(), sent.roles.first().cloned()) {
        match crate::agreements::find(state, &key).await? {
            Some((draft, _, _)) if draft.draft => match with_party(sent.prepared.as_ref().unwrap_or(&draft.document), &role, &who) {
                Some(document) => {
                    let as_is = sent.prepared.is_some();
                    crate::agreements::keep(state, &crate::agreements::Kept { document, ..draft }).await?;
                    keep_sent(state, &sent).await?;
                    // The last one in: the draft is whole, and goes out for
                    // signing. Its maker signs with the others, having
                    // seen who opened each link.
                    let still = sent_all(state).await?.iter().any(|(other, _)| other.agreement.as_deref() == Some(key.as_str()) && other.state == "sent");
                    if !still {
                        match crate::agreements::make_final_with(state, &key, false, None, as_is).await {
                            Ok(Ok(made)) => {
                                for (mut other, _) in sent_all(state).await?.into_iter().filter(|(other, _)| other.agreement.as_deref() == Some(key.as_str()) && other.state == "opened") {
                                    other.agreement = Some(made.clone());
                                    other.proposal = Some(made.clone());
                                    keep_sent(state, &other).await?;
                                }
                                return Ok(Taken::Yes);
                            }
                            Ok(Err(problems)) => sent.problem = Some(problems.iter().map(|problem| format!("{} {}", problem.at, problem.says).trim().to_string()).collect::<Vec<_>>().join(" ")),
                            Err(why) => sent.problem = Some(why),
                        }
                    }
                }
                None => {
                    sent.state = "already_in".into();
                    sent.problem = Some("They are already a party to this agreement, or the draft no longer holds a place open for them.".into());
                }
            },
            _ => sent.problem = Some("The draft is no longer here.".into()),
        }
    }
    keep_sent(state, &sent).await?;
    Ok(Taken::Yes)
}

/// Each round: an answer not yet left is left; invites still waiting are
/// asked after (declined, ran out). True when anything changed.
pub(crate) async fn round(state: &Arc<AppState>, me: &str) -> Result<bool, String> {
    let mut changed = false;
    // Links the operating system handed over since the last round.
    let held: Vec<String> = std::mem::take(&mut *HELD.lock().unwrap());
    for link in held {
        match open(state, &link).await {
            Ok(_) => changed = true,
            Err(why) => log::info!("[email invites] a link was not opened: {}", why),
        }
    }
    {
        let _one = ANSWERING.lock().await;
        for (mut opened, _) in opened_all(state).await?.into_iter().filter(|(opened, _)| !opened.answered && opened.closed.is_none()) {
            changed |= answer(state, me, &mut opened).await.unwrap_or(false);
        }
    }
    let waiting: Vec<Sent> = sent_all(state).await?.into_iter().map(|(sent, _)| sent).filter(|sent| sent.state == "sent").collect();
    let mut histories: Vec<(String, crate::team_home::History)> = Vec::new();
    for team in waiting.iter().filter(|sent| sent.prepared.is_some()).filter_map(|sent| sent.team.as_ref()) {
        if !histories.iter().any(|(have, _)| have == team) {
            if let Some(history) = crate::team_home::history_for(state, team).await {
                histories.push((team.clone(), history));
            }
        }
    }
    hold_for_lock(me, &waiting, &histories);
    if waiting.is_empty() {
        return Ok(changed);
    }
    let answer = crate::delivery::post_mail("invite/status", json!({ "codes": waiting.iter().map(|sent| sent.code.clone()).collect::<Vec<_>>() })).await?;
    for row in answer.get("invites").and_then(Value::as_array).into_iter().flatten() {
        let (Some(code), Some(now)) = (row.get("code").and_then(Value::as_str), row.get("state").and_then(Value::as_str)) else { continue };
        let Some(mut sent) = waiting.iter().find(|sent| sent.code == code).cloned() else { continue };
        if let Some(mail) = row.get("answer").and_then(Value::as_str).and_then(|body| opened_answer(&seed_of(&sent)?, body)) {
            if take_answer(state, me, &mail).await? == Taken::Yes {
                changed = true;
            }
            continue;
        }
        if let Some(next) = next_state(now) {
            sent.state = next.into();
            keep_sent(state, &sent).await?;
            changed = true;
        }
    }
    Ok(changed)
}

/// What the service's word for an invite changes here. "used" (the link
/// confirmed a new person's address) and "sent" change nothing: the
/// answer through the mailbox is what moves an invite on.
pub(crate) fn next_state(service: &str) -> Option<&'static str> {
    match service {
        "declined" => Some("declined"),
        "ran_out" | "gone" => Some("ran_out"),
        _ => None,
    }
}

/// An invite sent by email, for a page or a test.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct SentOut {
    pub code: String,
    pub email: String,
    pub kind: String,
    pub team: Option<String>,
    pub agreement: Option<String>,
    pub roles: Vec<String>,
    pub name: String,
    pub state: String,
    pub answered_by: Option<String>,
    pub proposal: Option<String>,
    pub problem: Option<String>,
    /// The link the email carries, for "Copy link".
    pub link: String,
    /// The sender chose "they can open it without waiting".
    pub without_waiting: bool,
}

/// An invite whose link was opened here and which has not arrived yet.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Waiting {
    /// "team" or "agreement".
    pub kind: String,
    /// Its name, as the sender gave it.
    pub name: String,
    /// It no longer stands, so nothing will arrive.
    pub closed: bool,
}

/// What the pages say of emailed invites on their way.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct WaitingOut {
    /// Links handed over and not opened yet: the Vault is locked or not set up.
    pub held: usize,
    pub waiting: Vec<Waiting>,
}

/// An opened link stops being shown as waiting after this long.
const SHOWN_FOR_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// And one that no longer stands is said for this long.
const CLOSED_FOR_MS: u64 = 3 * 24 * 60 * 60 * 1000;

/// Which opened links still wait, given what has arrived: (sender, name)
/// of every team invite and of every agreement that came from someone else.
pub(crate) fn still_waiting(opened: &[Opened], arrived_teams: &[(String, String)], arrived_agreements: &[(String, String)], now: u64) -> Vec<Waiting> {
    opened
        .iter()
        .filter(|open| open.at + SHOWN_FOR_MS > now && open.closed.is_none_or(|at| at + CLOSED_FOR_MS > now))
        .filter(|open| {
            let arrived = if open.kind == "team" { arrived_teams } else { arrived_agreements };
            !arrived.iter().any(|(from, name)| *from == open.from && one_line(name) == open.name)
        })
        .map(|open| Waiting { kind: open.kind.clone(), name: open.name.clone(), closed: open.closed.is_some() })
        .collect()
}

#[tauri::command]
pub async fn invites_waiting(state: tauri::State<'_, Arc<AppState>>) -> Result<WaitingOut, String> {
    waiting_out(&state).await
}

pub(crate) async fn waiting_out(state: &Arc<AppState>) -> Result<WaitingOut, String> {
    let held = HELD.lock().unwrap().len();
    if crate::agreements::me(state).is_none() {
        return Ok(WaitingOut { held, waiting: Vec::new() });
    }
    let opened: Vec<Opened> = opened_all(state).await?.into_iter().map(|(opened, _)| opened).collect();
    if opened.is_empty() {
        return Ok(WaitingOut { held, waiting: Vec::new() });
    }
    let teams: Vec<(String, String)> = crate::team_home::invites_out(state).await?.into_iter().map(|invite| (invite.by, invite.title)).collect();
    let agreements: Vec<(String, String)> = crate::agreements::all(state)
        .await?
        .into_iter()
        .filter_map(|(kept, _, _)| {
            let text = |key: &str| kept.document.get(key).and_then(Value::as_str).map(str::to_string);
            Some((text("made_by")?, text("title")?))
        })
        .collect();
    Ok(WaitingOut { held, waiting: still_waiting(&opened, &teams, &agreements, crate::agreements::now_ms()) })
}

pub(crate) async fn sent_out(state: &Arc<AppState>) -> Result<Vec<SentOut>, String> {
    let me = crate::agreements::me(state).unwrap_or_default();
    Ok(sent_all(state)
        .await?
        .into_iter()
        .map(|(sent, _)| SentOut { link: format!("{}#{}", crate::delivery::invite_page_url(), fragment_with(&me, &sent.code, &sent.kind, &sent.name, &seed_of(&sent).map(|seed| public_of(&seed)).unwrap_or_default(), seed_of(&sent).filter(|_| sent.ready && sent.state == "sent").map(|seed| B64URL.encode(seed)).as_deref())), without_waiting: sent.ready, code: sent.code, email: sent.email, kind: sent.kind, team: sent.team, agreement: sent.agreement, roles: sent.roles, name: sent.name, state: sent.state, answered_by: sent.answered_by, proposal: sent.proposal, problem: sent.problem })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn did(seed: u8) -> String {
        let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
        flowsta_agreements::did_of(&key.verifying_key().to_bytes())
    }

    #[test]
    fn a_link_carries_who_sent_it_the_code_and_the_kind_and_nothing_else_reads() {
        let code = "c".repeat(43);
        let part = fragment(&did(1), &code, "team", "Acme \u{1F331} & co", "k");
        assert!(part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'), "safe after a # and in an email");
        assert_eq!(read_fragment(&part), Some((did(1), code.clone(), "team".into())));
        assert_eq!(read_fragment(&format!("https://flowsta.com/invite#{part}")), Some((did(1), code.clone(), "team".into())));
        assert_eq!(read_fragment("https://flowsta.com/invite"), None);
        // The email's own link has Flowsta's part after a dot.
        let emailed = format!("https://flowsta.com/invite#{part}.made-by-flowsta-0001");
        assert_eq!(read_fragment(&emailed), Some((did(1), code.clone(), "team".into())));
        assert_eq!(confirm_token(&emailed).as_deref(), Some("made-by-flowsta-0001"));
        assert_eq!(confirm_token(&format!("https://flowsta.com/invite#{part}")), None, "a copied link confirms nothing");
        assert_eq!(confirm_token(&format!("https://flowsta.com/invite#{part}.short")), None);
        // What the request is signed over changes with any word.
        let base = signed_parts("team", "Acme", "", "sam", "sam", &part);
        assert_eq!(base.len(), 6);
        assert_ne!(signed_parts("team", "Acme", "x", "sam", "sam", &part), base);
        assert_eq!(base[0], hex::encode(Sha256::digest(b"team")));
        assert_eq!(read_fragment(&fragment("not an identity", &code, "team", "x", "k")), None);
        assert_eq!(read_fragment(&fragment(&did(1), "short", "team", "x", "k")), None);
        assert_eq!(read_fragment(&fragment(&did(1), &code, "something else", "x", "k")), None);
        assert_eq!(name_in(&part).as_deref(), Some("Acme \u{1F331} & co"));
        assert_eq!(name_in(&fragment(&did(1), &code, "team", &"n".repeat(500), "k")).map(|name| name.len()), Some(200));
        // As the operating system hands it over from the page's button.
        assert_eq!(link_from_url(&format!("flowsta://invite/v1?l={part}.made-by-flowsta-0001")), Some(format!("#{part}.made-by-flowsta-0001")));
        assert_eq!(link_from_url(&format!("flowsta://invite/v1?l={part}")), Some(format!("#{part}")));
        assert_eq!(link_from_url("flowsta://relay/v1?code=ABCD-EFGH"), None);
        assert_eq!(link_from_url("flowsta://invite/v1?l=nonsense"), None);
        assert!(!hold_link("flowsta://claim/v1?nonce=00"));
    }

    #[test]
    fn an_answer_holds_only_for_the_identity_and_the_code_it_was_signed_for() {
        use ed25519_dalek::Signer;
        let none = flowsta_certificates::NoRecords;
        let (code, at) = ("c".repeat(43), 1_799_000_000_000u64);
        let sign = |seed: u8, text: &str| teams::Signature { signer: did(seed), at, device_key: None, certificate: None, keys: None, signature: ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).sign(text.as_bytes()).to_bytes().to_vec() };
        let mail = |code: &str, signed: &teams::Signature| serde_json::from_slice::<Value>(&answer_mail("flowsta.mail.v1", code, signed)).unwrap();
        let good = sign(2, &answer_text(&code, &did(2), at));
        assert_eq!(answer_of(&mail(&code, &good), &none), Some((code.clone(), did(2))));
        // The same signature under another code, or another identity's name.
        assert_eq!(answer_of(&mail(&"d".repeat(43), &good), &none), None);
        let mut other = good.clone();
        other.signer = did(3);
        assert_eq!(answer_of(&mail(&code, &other), &none), None);
        assert_eq!(answer_of(&json!({ "code": code }), &none), None);
    }

    #[test]
    fn an_address_is_fingerprinted_as_flowsta_does_and_the_service_moves_an_invite_on() {
        assert_eq!(address_hash(" Dana@Acme.example "), address_hash("dana@acme.example"));
        assert_eq!(address_hash("dana@acme.example").len(), 64);
        assert_eq!(next_state("declined"), Some("declined"));
        assert_eq!(next_state("ran_out"), Some("ran_out"));
        assert_eq!(next_state("gone"), Some("ran_out"));
        assert_eq!(next_state("sent"), None);
        assert_eq!(next_state("used"), None);
    }
    #[test]
    fn a_team_page_lists_the_emailed_invites_nobody_has_opened() {
        let sent = |code: &str, team: Option<&str>, state: &str, at: u64| serde_json::from_value::<Sent>(json!({ "code": code, "email": format!("{code}@acme.example"), "kind": "team", "team": team, "roles": ["member"], "until": 7, "name": "Acme", "at": at, "state": state })).unwrap();
        let open = still_to_open(vec![sent("later", Some("t"), "sent", 2), sent("first", Some("t"), "sent", 1), sent("opened", Some("t"), "opened", 1), sent("back", Some("t"), "taken_back", 1), sent("draft", None, "sent", 1)]);
        assert_eq!(open.iter().map(|(team, one)| (team.as_str(), one.code.as_str())).collect::<Vec<_>>(), [("t", "first"), ("t", "later")]);
        assert_eq!((open[0].1.email.as_str(), open[0].1.roles.clone(), open[0].1.until), ("first@acme.example", vec!["member".to_string()], Some(7)));
    }

    #[test]
    fn an_answer_fills_the_first_open_place_of_its_role_once() {
        let draft = json!({ "title": "T", "blocks": [{ "block": "parties", "roles": { "host": [did(1)], "guest": [{ "open": "A guest" }, { "open": "Another" }] } }] });
        assert_eq!(open_places(&draft, "guest"), 2);
        assert_eq!(open_places(&draft, "host"), 0);
        assert_eq!(open_places(&draft, "nobody"), 0);
        let one = with_party(&draft, "guest", &did(2)).unwrap();
        assert_eq!(one["blocks"][0]["roles"]["guest"], json!([did(2), { "open": "Another" }]));
        assert_eq!(with_party(&one, "guest", &did(2)), None, "already a party");
        assert_eq!(with_party(&one, "guest", &did(1)), None, "a party in another role");
        assert_eq!(with_party(&draft, "host", &did(3)), None, "no open place");
        let two = with_party(&one, "guest", &did(3)).unwrap();
        assert_eq!(open_places(&two, "guest"), 0);
    }

    #[test]
    fn a_name_is_cleaned_as_the_service_cleans_it() {
        assert_eq!(one_line("  Ac\u{202e}me\u{200b} "), "Acme");
        assert_eq!(one_line("Sam\r\nLee"), "Sam Lee");
        assert_eq!(one_line("Caf\u{e9} \u{1F331}"), "Caf\u{e9} \u{1F331}");
    }

    #[test]
    fn an_opened_link_waits_until_its_invite_arrives_or_a_month_passes() {
        let open = |kind: &str, name: &str, at: u64| Opened { code: "c".repeat(43), from: did(1), kind: kind.into(), name: name.into(), at, answered: true, k: String::new(), closed: None, s: None };
        let opened = vec![open("team", "Acme", 1_000), open("agreement", "A loan", 1_000)];
        assert_eq!(still_waiting(&opened, &[], &[], 2_000).len(), 2);
        let left = still_waiting(&opened, &[(did(1), "Acme".into())], &[(did(2), "A loan".into())], 2_000);
        assert_eq!(left, vec![Waiting { kind: "agreement".into(), name: "A loan".into(), closed: false }], "the team's arrived; the agreement of that name is from someone else");
        assert!(still_waiting(&opened, &[], &[(did(1), "A loan".into())], 2_000).iter().all(|w| w.kind == "team"));
        assert!(still_waiting(&opened, &[], &[], 1_000 + SHOWN_FOR_MS).is_empty());
        // One that no longer stands says so for a few days, then goes.
        let closed = vec![Opened { closed: Some(2_000), answered: false, ..open("team", "Acme", 1_000) }];
        assert_eq!(still_waiting(&closed, &[], &[], 3_000), vec![Waiting { kind: "team".into(), name: "Acme".into(), closed: true }]);
        assert!(still_waiting(&closed, &[], &[], 2_000 + CLOSED_FOR_MS).is_empty());
    }

    #[test]
    fn an_address_is_noted_for_the_first_role_with_a_free_open_place() {
        let draft = json!({ "title": "T", "blocks": [{ "block": "parties", "roles": { "host": [did(1)], "guest": [{ "open": "A guest" }, { "open": "Another" }] } }] });
        assert_eq!(free_role(&draft, &[]), Some("guest".into()));
        assert_eq!(free_role(&draft, &["guest".into()]), Some("guest".into()));
        assert_eq!(free_role(&draft, &["guest".into(), "guest".into()]), None);
    }

    #[test]
    fn an_answer_sealed_to_the_invites_key_opens_with_its_seed_only() {
        let (seed, k) = new_invite_key();
        let seed: [u8; 32] = B64.decode(seed).unwrap().try_into().unwrap();
        let code = "c".repeat(43);
        let link = format!("https://flowsta.com/invite#{}.tokentokentokentoken", fragment(&did(1), &code, "team", "Acme", &k));
        assert_eq!(key_in(&link), Some(k.clone()));
        assert_eq!(key_in(&fragment(&did(1), &code, "team", "Acme", "short")), None);
        let body = sealed_answer(&k, br#"{"kind":"invite-answer","code":"x"}"#).unwrap();
        assert_eq!(opened_answer(&seed, &body).unwrap()["kind"], "invite-answer");
        assert_eq!(opened_answer(&[7u8; 32], &body), None, "another key reads nothing");
        assert_eq!(sealed_answer("not a key", b"x"), None);
    }

    #[test]
    fn a_locked_vault_finishes_the_one_agreement_its_invite_was_certified_for() {
        use flowsta_certificates::{Capability, DeviceCertificate};
        let (me, now) = (did(1), 1_800_000_000_000);
        let template = crate::agreements::TEMPLATES.iter().find(|t| t.id == "blank").unwrap();
        let draft = crate::agreements::draft_from_template(template, &me, "A loan", "", "We agree to try this out.");
        let prepared = prepared_document(&draft, "second_party", &me, now, None, 0).expect("one invited place");
        assert_eq!(prepared["blocks"][0]["roles"]["second_party"], json!([{ "open": flowsta_agreements::INVITED_PLACE }]));
        assert_eq!(prepared["made_by"], json!(me));
        assert!(prepared.get("made_at").is_some() && prepared.get("open_until").is_some());
        assert_eq!(prepared_document(&draft, "first_party", &me, now, None, 0), None, "no open place there");
        // What a team starts with is not prepared: it names everyone's keys, and theirs is not known yet.
        // Also as a draft leaves it, with no word of who makes it.
        let mut starts = teams::group_agreement("Acme", &[me.clone(), did(3)], "", "", &[]);
        for member in ["made_by", "made_at", "open_until"] {
            starts.as_object_mut().unwrap().remove(member);
        }
        let roles = starts["blocks"].as_array_mut().unwrap().iter_mut().find(|block| block["block"] == "parties").unwrap()["roles"].as_object_mut().unwrap();
        let (role, place) = roles.iter_mut().find_map(|(role, all)| all.as_array_mut()?.iter_mut().find(|who| **who == json!(did(3))).map(|place| (role.clone(), place))).expect("they are in it");
        *place = json!({ "open": "Invited by email" });
        // With the cover of a maker who has signatures free it does not read until it is whole.
        let mut covered = with_party(&starts, &role, &did(3)).unwrap();
        covered["cover"] = json!({ "when": "signer_is_out", "up_to": 1 });
        assert!(!crate::phrase_keys::starts_a_team(&covered));
        let whole = crate::agreements::final_document(&covered, &me, now).expect("it can be sent").0;
        assert!(crate::phrase_keys::starts_a_team(&whole));
        assert_eq!(prepared_document(&starts, &role, &me, now, None, 0), None);

        let (seed, k) = new_invite_key();
        let seed: [u8; 32] = B64.decode(seed).unwrap().try_into().unwrap();
        let key: [u8; 32] = B64URL.decode(&k).unwrap().try_into().unwrap();
        let grant = DeviceCertificate::issue(&[1; 32], key, &flowsta_agreements::invite_scope_as_it_stands(&prepared), &[Capability::Invite], now);
        let held = LockedInvite { code: "c".repeat(43), seed, role: "second_party".into(), maker: me.clone(), prepared: prepared.clone(), grant: grant.clone(), team: None };
        let (document, made) = made_by_invite(&held, &did(2), now + 60_000).expect("made");
        assert_eq!(document["blocks"][0]["roles"]["second_party"], json!([did(2)]));
        // As the other Vault takes it from the mail.
        let text = flowsta_agreements::write_file(&document, &[made]);
        let taken = crate::agreements::from_delivery(&text, &did(2), &[], &[]).expect("taken").0;
        assert_eq!(taken.signed.len(), 1);
        // The maker cannot be named, and a key certified for another document makes nothing.
        assert!(made_by_invite(&held, &me, now).is_err());
        let mut other = prepared.clone();
        other["title"] = json!("Something else");
        assert!(made_by_invite(&LockedInvite { prepared: other, ..held.clone() }, &did(2), now).is_err());
        // Long after it stopped being open, the key makes nothing.
        assert!(made_by_invite(&held, &did(2), now + 400 * 24 * 60 * 60 * 1000).is_err());
    }

    #[test]
    fn a_locked_vault_sends_the_one_team_invite_its_key_was_certified_for() {
        use flowsta_certificates::{Capability, DeviceCertificate};
        let (me, now) = (did(1), 1_800_000_000_000u64);
        let founding = teams::group_agreement("Acme", &[me.clone(), did(3)], "2027-01-01T00:00:00Z", "2027-02-01T00:00:00Z", &[]);
        let founding = crate::team_home::tests::named(&founding);
        let team = flowsta_agreements::check(&founding).expect("the founding agreement reads").hash;
        let signed = [(1u8, flowsta_agreements::Act::Made), (1, flowsta_agreements::Act::Sign), (3, flowsta_agreements::Act::Sign)]
            .iter()
            .map(|(seed, act)| {
                crate::team_home::tests::record(*act, *seed, &team, now - 1000)
            })
            .collect();
        let history = crate::team_home::History { founding, signed, ..Default::default() };
        let prepared = json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": { "act": "add", "member": "", "kind": "person", "roles": ["member"], "agreement": team }, "by": me, "at": now, "open_until": now + OPEN_FOR_MS });

        let (seed, k) = new_invite_key();
        let seed: [u8; 32] = B64.decode(seed).unwrap().try_into().unwrap();
        let key: [u8; 32] = B64URL.decode(&k).unwrap().try_into().unwrap();
        let scope = teams::invite_scope(&team_change(&prepared, &me).unwrap()).expect("a scope");
        // Made by the device of whoever invites, which their phrase vouches for.
        let alone = DeviceCertificate::issue(&[1; 32], key, &scope, &[Capability::Invite], now);
        let grant = alone.clone().with_approval(&crate::team_home::tests::device(1).to_bytes(), crate::team_home::tests::certificate(1));
        let held = LockedInvite { code: "c".repeat(43), seed, role: "member".into(), maker: me.clone(), prepared: prepared.clone(), grant, team: Some((team.clone(), history)) };

        let mail = invited_by_key(&held, &did(2), now + 60_000).expect("invited");
        assert_eq!(mail["kind"], crate::team_home::INVITE_KIND);
        // The change is the one the unlocked Vault proposes later: one hash.
        let sent = teams::Proposal::from_value(&mail["proposal"]).unwrap();
        assert_eq!(sent.hash(), team_change(&prepared, &did(2)).unwrap().hash());
        assert_eq!(sent.open_until, Some(now + OPEN_FOR_MS));
        // With the identity's key alone, which a stolen device has too, it invites nobody.
        assert!(invited_by_key(&LockedInvite { grant: alone, ..held.clone() }, &did(2), now + 60_000).is_err());
        // As the other Vault reads it from the mail: for them, and nobody else.
        let invite = crate::team_home::Invite { team: team.clone(), proposal: mail["proposal"].clone(), signatures: mail["signatures"].as_array().unwrap().clone(), history: serde_json::from_value(mail["history"].clone()).unwrap(), at: now, answer: None, sent_to: Vec::new(), declined: false, used: false };
        assert!(invite.reads(&did(2), &flowsta_certificates::NoRecords).is_ok());
        assert!(invite.reads(&did(4), &flowsta_certificates::NoRecords).is_err());
        // The key signs for nobody already in the team, and not for whoever sent it.
        assert!(invited_by_key(&held, &me, now).is_err());
        assert!(invited_by_key(&held, &did(3), now).is_err());
        // A key certified for one role does not invite to another.
        let mut other = prepared.clone();
        other["change"]["roles"] = json!(["owner"]);
        assert!(invited_by_key(&LockedInvite { prepared: other, ..held.clone() }, &did(2), now).is_err());
        // Once the change stopped being open, the key invites nobody.
        assert!(invited_by_key(&held, &did(2), now + OPEN_FOR_MS + 1).is_err());
        // An invite to an agreement sends no team invite.
        assert!(invited_by_key(&LockedInvite { team: None, ..held.clone() }, &did(2), now).is_err());
    }

    #[test]
    fn what_an_invite_carries_is_tried_again_before_the_answer_goes() {
        let hour = 60 * 60 * 1000;
        for busy in ["api_unreachable: timed out", "mail_failed", "rate_limited"] {
            assert!(worth_another_try(busy, 1_000, 2_000), "{busy}");
            // Not for ever: the sender's Vault can still send it.
            assert!(!worth_another_try(busy, 1_000, 1_000 + hour), "{busy}");
        }
        // It is gone, or is not what the link says: trying again changes nothing.
        for over in ["not_found", "What the invite carries is not what its link says."] {
            assert!(!worth_another_try(over, 1_000, 2_000), "{over}");
        }
        // A record kept before there was a secret in it still reads, and one without a secret does not name it.
        let old: Opened = serde_json::from_value(json!({ "code": "c", "from": "f", "kind": "team", "at": 1 })).unwrap();
        assert_eq!(old.s, None);
        assert!(serde_json::to_value(&old).unwrap().get("s").is_none());
    }

    #[test]
    fn an_invite_opened_without_waiting_is_made_by_the_receivers_vault_and_only_as_the_sender_fixed_it() {
        use flowsta_certificates::{Capability, DeviceCertificate};
        let (me, now) = (did(1), 1_800_000_000_000);
        let template = crate::agreements::TEMPLATES.iter().find(|t| t.id == "blank").unwrap();
        let draft = crate::agreements::draft_from_template(template, &me, "A loan", "", "We agree to try this out.");
        let prepared = prepared_document(&draft, "second_party", &me, now, None, 0).expect("one invited place");
        let (seed, k) = new_invite_key();
        let seed: [u8; 32] = B64.decode(seed).unwrap().try_into().unwrap();
        let key: [u8; 32] = B64URL.decode(&k).unwrap().try_into().unwrap();
        let grant = serde_json::to_value(DeviceCertificate::issue(&[1; 32], key, &flowsta_agreements::invite_scope_as_it_stands(&prepared), &[Capability::Invite], now)).unwrap();
        let code = "c".repeat(43);

        // The link carries the secret only when asked to.
        let s = B64URL.encode(seed);
        let link = format!("https://flowsta.com/invite#{}.tokentokentokentoken", fragment_with(&me, &code, "agreement", "A loan", &k, Some(&s)));
        assert_eq!(secret_in(&link), Some(seed));
        assert_eq!(read_fragment(&link), Some((me.clone(), code.clone(), "agreement".into())));
        assert_eq!(key_in(&link), Some(k.clone()));
        assert_eq!(secret_in(&fragment(&me, &code, "agreement", "A loan", &k)), None);

        let body = carried(&k, "second_party", &prepared, &grant, None).expect("sealed");
        let mail = carried_mail(&did(2), &me, &code, "agreement", seed, &body, now + 60_000).expect("made here");
        let mail: Value = serde_json::from_slice(&mail).unwrap();
        let taken = crate::agreements::from_delivery(mail["file"].as_str().unwrap(), &did(2), &[], &[]).expect("taken").0;
        assert_eq!(taken.document["blocks"][0]["roles"]["second_party"], json!([did(2)]));
        assert_eq!(taken.signed.len(), 1);
        // Another secret opens nothing; the sender cannot be named; a link
        // that names another sender makes nothing, since the grant is not theirs.
        assert!(carried_mail(&did(2), &me, &code, "agreement", [9; 32], &body, now).is_err());
        assert!(carried_mail(&me, &me, &code, "agreement", seed, &body, now).is_err());
        assert!(carried_mail(&did(2), &did(3), &code, "agreement", seed, &body, now).is_err());
        // What is carried cannot be swapped for another document.
        let mut other = prepared.clone();
        other["title"] = json!("Something else");
        let swapped = carried(&k, "second_party", &other, &grant, None).unwrap();
        assert!(carried_mail(&did(2), &me, &code, "agreement", seed, &swapped, now).is_err());
        // Nor passed off as another kind than the link and the email said.
        assert!(carried_mail(&did(2), &me, &code, "team", seed, &body, now).is_err());
        // Too much to carry is not sent at all.
        let mut long = prepared.clone();
        long["title"] = json!("x".repeat(MAX_CARRIED));
        assert_eq!(carried(&k, "second_party", &long, &grant, None), None);
    }

}
