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
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub at: u64,
    /// "sent", "opened", "declined", "ran_out", or "already_in".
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
}

/// What follows the `#` of an emailed link: who sent it, the one-time
/// code, what kind of thing it is, and its name, which the email also
/// says. The page the link opens shows these without asking anyone.
pub(crate) fn fragment(from: &str, code: &str, kind: &str, name: &str, k: &str) -> String {
    let name = one_line(name);
    B64URL.encode(json!({ "v": 1, "from": from, "code": code, "kind": kind, "name": name, "k": k }).to_string())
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
    B64.decode(sent.key.as_deref()?).ok()?.try_into().ok()
}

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
async fn send_email(state: &Arc<AppState>, me: &str, kind: &str, title: &str, email: &str, note: &str) -> Result<(String, u64, String), String> {
    let title = &one_line(title);
    let username = crate::agreements::my_username(state).ok_or("Inviting by email needs a username, so the email can say who you are. Choose one in your Vault first.")?;
    let mut raw = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut raw);
    let code = B64URL.encode(raw);
    let identity = B64.encode(flowsta_agreements::did_key(me).ok_or("no identity")?);
    let device = B64.encode(crate::device_registry::device_public().ok_or("Unlock your Vault first.")?);
    let at = crate::agreements::now_ms();
    let (seed, k) = new_invite_key();
    let link_part = fragment(me, &code, kind, title, &k);
    let mut over = vec![address_hash(email), code.clone()];
    over.extend(signed_parts(kind, title, note, &username, &username, &link_part));
    let (_, signature) = crate::device_registry::sign_as_device(crate::delivery::collect_message("invite-email", &identity, &device, at, &over).as_bytes()).ok_or("Unlock your Vault first.")?;
    let asked = crate::delivery::post_mail(
        "invite-email",
        json!({ "identity": me, "device": device, "at": at, "signature": B64.encode(signature), "email": email, "kind": kind, "name": title, "note": note, "sender_name": username, "username": username, "code": code, "fragment": link_part }),
    )
    .await;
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
            other => format!("The invite was not sent ({other})."),
        });
    }
    Ok((code, at, seed))
}

/// Invites someone to a team by their email address. Gives the code.
pub(crate) async fn invite_to_team(state: &Arc<AppState>, team: &str, email: &str, roles: Vec<String>, note: Option<String>) -> Result<String, String> {
    let email = address_reads(email)?;
    let (me, title) = crate::team_home::title_for(state, team).await?;
    crate::agreements::my_username(state).ok_or("Inviting by email needs a username, so the email can say who you are. Choose one in your Vault first.")?;
    if roles.is_empty() {
        return Err("Say which role they are invited to.".into());
    }
    if sent_all(state).await?.iter().any(|(have, _)| have.team.as_deref() == Some(team) && have.state == "sent" && address_hash(&have.email) == address_hash(&email)) {
        return Err("An invite to this address is already waiting.".into());
    }
    let note = note.map(|note| note.trim().to_string()).unwrap_or_default();
    let (code, at, key) = send_email(state, &me, "team", &title, &email, &note).await?;
    keep_sent(state, &Sent { code: code.clone(), email, kind: "team".into(), team: Some(team.to_string()), agreement: None, roles, name: title, note, at, state: "sent".into(), answered_by: None, proposal: None, problem: None, key: Some(key) }).await?;
    Ok(code)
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
    let (code, at, key) = send_email(state, &me, "agreement", &title, &email, &note).await?;
    keep_sent(state, &Sent { code: code.clone(), email, kind: "agreement".into(), team: None, agreement: Some(key.to_string()), roles: vec![role.to_string()], name: title, note, at, state: "sent".into(), answered_by: None, proposal: None, problem: None, key: Some(key) }).await?;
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
    keep_sent(state, &Sent { code: B64URL.encode(raw), email, kind: "agreement".into(), team: None, agreement: Some(key.to_string()), roles: vec![role], name: title, note: String::new(), at: crate::agreements::now_ms(), state: "to_send".into(), answered_by: None, proposal: None, problem: None, key: None }).await
}

/// Emails every address noted on a draft. Gives how many were sent. From
/// then until each is opened or taken back, the draft is not edited: it
/// goes out as it stands when the last of them opens their link.
pub(crate) async fn send_noted(state: &Arc<AppState>, key: &str, note: Option<String>) -> Result<usize, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let Some((draft, _, _)) = crate::agreements::find(state, key).await? else { return Err("This draft is no longer here.".into()) };
    if !draft.draft {
        return Err("This agreement was already sent.".into());
    }
    let title = draft.document.get("title").and_then(Value::as_str).unwrap_or("An agreement").to_string();
    let note = note.map(|note| note.trim().to_string()).unwrap_or_default();
    let mut sent_now = 0;
    for (noted, hash) in sent_all(state).await?.into_iter().filter(|(sent, _)| sent.agreement.as_deref() == Some(key) && sent.state == "to_send") {
        let (code, at, key) = send_email(state, &me, "agreement", &title, &noted.email, &note).await?;
        keep_sent(state, &Sent { code, at, state: "sent".into(), name: title.clone(), note: note.clone(), key: Some(key), ..noted }).await?;
        crate::sealed::sealed_delete_inner(state, &hash).await?;
        sent_now += 1;
    }
    Ok(sent_now)
}

/// Takes back the invites of a draft that nobody has opened yet, so it
/// can be edited again. Their links stop working; the addresses stay noted.
pub(crate) async fn take_back(state: &Arc<AppState>, key: &str) -> Result<usize, String> {
    let mut taken = 0;
    for (mut sent, _) in sent_all(state).await?.into_iter().filter(|(sent, _)| sent.agreement.as_deref() == Some(key) && sent.state == "sent") {
        // Best effort: without it the link still opens, and its answer finds no invite waiting.
        let _ = crate::delivery::post_mail("invite/decline", json!({ "code": sent.code })).await;
        sent.state = "to_send".into();
        keep_sent(state, &sent).await?;
        taken += 1;
    }
    Ok(taken)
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
}

#[tauri::command]
pub async fn agreement_email_places(key: String, state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<PlaceOut>, String> {
    Ok(sent_all(&state)
        .await?
        .into_iter()
        .filter(|(sent, _)| sent.agreement.as_deref() == Some(key.as_str()))
        .map(|(sent, _)| PlaceOut { email: sent.email, role: sent.roles.first().cloned().unwrap_or_default(), state: sent.state })
        .collect())
}

#[tauri::command]
pub async fn agreement_email_note(key: String, email: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    note_for_agreement(&state, &key, &email).await
}

#[tauri::command]
pub async fn agreement_email_send(key: String, note: Option<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    send_noted(&state, &key, note).await
}

#[tauri::command]
pub async fn agreement_email_take_back(key: String, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    take_back(&state, &key).await
}

/// Opens an emailed link in this Vault: the answer goes to whoever sent it.
pub(crate) async fn open(state: &Arc<AppState>, link: &str) -> Result<Opened, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let (from, code, kind) = read_fragment(link).ok_or("That is not an invite link from Flowsta.")?;
    if from == me {
        return Err("This is an invite you sent yourself.".into());
    }
    let have = opened_all(state).await?.into_iter().find(|(have, _)| have.code == code);
    let mut opened = have.as_ref().map(|(have, _)| have.clone()).unwrap_or(Opened { code: code.clone(), from, kind, name: name_in(link).unwrap_or_default(), at: crate::agreements::now_ms(), answered: false, k: key_in(link).unwrap_or_default() });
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

async fn answer(state: &Arc<AppState>, me: &str, opened: &mut Opened) -> Result<bool, String> {
    if opened.answered {
        return Ok(false);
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
            Err(why) => return Err(why),
        },
        None => {
            crate::delivery::leave(&opened.from, &mail).await?;
        }
    }
    opened.answered = true;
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
        let change = json!({ "act": "add", "member": who, "kind": "person", "roles": sent.roles });
        match crate::team_home::propose(state, &team, change, None).await {
            Ok((proposal, _)) => sent.proposal = Some(proposal),
            Err(why) => {
                sent.state = if why.contains("already in the team") { "already_in".into() } else { sent.state };
                sent.problem = Some(why);
            }
        }
    }
    if let (Some(key), Some(role)) = (sent.agreement.clone(), sent.roles.first().cloned()) {
        match crate::agreements::find(state, &key).await? {
            Some((draft, _, _)) if draft.draft => match with_party(&draft.document, &role, &who) {
                Some(document) => {
                    crate::agreements::keep(state, &crate::agreements::Kept { document, ..draft }).await?;
                    keep_sent(state, &sent).await?;
                    // The last one in: the draft is whole, and goes out for
                    // signing. Its maker signs with the others, having
                    // seen who opened each link.
                    let still = sent_all(state).await?.iter().any(|(other, _)| other.agreement.as_deref() == Some(key.as_str()) && other.state == "sent");
                    if !still {
                        match crate::agreements::make_final(state, &key, false, None).await {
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
    for (mut opened, _) in opened_all(state).await?.into_iter().filter(|(opened, _)| !opened.answered) {
        changed |= answer(state, me, &mut opened).await.unwrap_or(false);
    }
    let waiting: Vec<Sent> = sent_all(state).await?.into_iter().map(|(sent, _)| sent).filter(|sent| sent.state == "sent").collect();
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
}

/// An invite whose link was opened here and which has not arrived yet.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Waiting {
    /// "team" or "agreement".
    pub kind: String,
    /// Its name, as the sender gave it.
    pub name: String,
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

/// Which opened links still wait, given what has arrived: (sender, name)
/// of every team invite and of every agreement that came from someone else.
pub(crate) fn still_waiting(opened: &[Opened], arrived_teams: &[(String, String)], arrived_agreements: &[(String, String)], now: u64) -> Vec<Waiting> {
    opened
        .iter()
        .filter(|open| open.at + SHOWN_FOR_MS > now)
        .filter(|open| {
            let arrived = if open.kind == "team" { arrived_teams } else { arrived_agreements };
            !arrived.iter().any(|(from, name)| *from == open.from && one_line(name) == open.name)
        })
        .map(|open| Waiting { kind: open.kind.clone(), name: open.name.clone() })
        .collect()
}

#[tauri::command]
pub async fn invites_waiting(state: tauri::State<'_, Arc<AppState>>) -> Result<WaitingOut, String> {
    let held = HELD.lock().unwrap().len();
    if crate::agreements::me(&state).is_none() {
        return Ok(WaitingOut { held, waiting: Vec::new() });
    }
    let opened: Vec<Opened> = opened_all(&state).await?.into_iter().map(|(opened, _)| opened).collect();
    if opened.is_empty() {
        return Ok(WaitingOut { held, waiting: Vec::new() });
    }
    let teams: Vec<(String, String)> = crate::team_home::invites_out(&state).await?.into_iter().map(|invite| (invite.by, invite.title)).collect();
    let agreements: Vec<(String, String)> = crate::agreements::all(&state)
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
        .map(|(sent, _)| SentOut { link: format!("{}#{}", crate::delivery::invite_page_url(), fragment(&me, &sent.code, &sent.kind, &sent.name, &seed_of(&sent).map(|seed| public_of(&seed)).unwrap_or_default())), code: sent.code, email: sent.email, kind: sent.kind, team: sent.team, agreement: sent.agreement, roles: sent.roles, name: sent.name, state: sent.state, answered_by: sent.answered_by, proposal: sent.proposal, problem: sent.problem })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn did(seed: u8) -> String {
        let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
        let mut raw = vec![0x84, 0x20, 0x24];
        raw.extend_from_slice(&key.verifying_key().to_bytes());
        raw.extend_from_slice(&[0; 4]);
        format!("did:flowsta:u{}", B64URL.encode(raw))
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
        let sign = |seed: u8, text: &str| teams::Signature { signer: did(seed), at, device_key: None, certificate: None, signature: ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).sign(text.as_bytes()).to_bytes().to_vec() };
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
        let open = |kind: &str, name: &str, at: u64| Opened { code: "c".repeat(43), from: did(1), kind: kind.into(), name: name.into(), at, answered: true, k: String::new() };
        let opened = vec![open("team", "Acme", 1_000), open("agreement", "A loan", 1_000)];
        assert_eq!(still_waiting(&opened, &[], &[], 2_000).len(), 2);
        let left = still_waiting(&opened, &[(did(1), "Acme".into())], &[(did(2), "A loan".into())], 2_000);
        assert_eq!(left, vec![Waiting { kind: "agreement".into(), name: "A loan".into() }], "the team's arrived; the agreement of that name is from someone else");
        assert!(still_waiting(&opened, &[], &[(did(1), "A loan".into())], 2_000).iter().all(|w| w.kind == "team"));
        assert!(still_waiting(&opened, &[], &[], 1_000 + SHOWN_FOR_MS).is_empty());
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

}
