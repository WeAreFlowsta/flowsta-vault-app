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
    /// "team" (an agreement by email is not built yet).
    pub kind: String,
    #[serde(default)]
    pub team: Option<String>,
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
}

/// A link this identity opened, as the receiver keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Opened {
    pub code: String,
    pub from: String,
    pub kind: String,
    pub at: u64,
    /// The answer is in the sender's mailbox.
    #[serde(default)]
    pub answered: bool,
}

/// What follows the `#` of an emailed link: who sent it, the one-time
/// code, and what kind of thing it is.
pub(crate) fn fragment(from: &str, code: &str, kind: &str) -> String {
    B64URL.encode(json!({ "v": 1, "from": from, "code": code, "kind": kind }).to_string())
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

/// Invites someone to a team by their email address. Gives the code.
pub(crate) async fn invite_to_team(state: &Arc<AppState>, team: &str, email: &str, roles: Vec<String>, note: Option<String>) -> Result<String, String> {
    let email = email.trim().to_string();
    if !email.contains('@') || email.len() > 254 || email.chars().any(char::is_whitespace) {
        return Err("That does not read as an email address.".into());
    }
    let (me, title) = crate::team_home::title_for(state, team).await?;
    let username = crate::agreements::my_username(state).ok_or("Inviting by email needs a username, so the email can say who you are. Choose one in your Vault first.")?;
    if roles.is_empty() {
        return Err("Say which role they are invited to.".into());
    }
    if sent_all(state).await?.iter().any(|(have, _)| have.team.as_deref() == Some(team) && have.state == "sent" && address_hash(&have.email) == address_hash(&email)) {
        return Err("An invite to this address is already waiting.".into());
    }
    let mut raw = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut raw);
    let code = B64URL.encode(raw);
    let identity = B64.encode(flowsta_agreements::did_key(&me).ok_or("no identity")?);
    let device = B64.encode(crate::device_registry::device_public().ok_or("Unlock your Vault first.")?);
    let at = crate::agreements::now_ms();
    let note = note.map(|note| note.trim().to_string()).unwrap_or_default();
    let link_part = fragment(&me, &code, "team");
    let mut over = vec![address_hash(&email), code.clone()];
    over.extend(signed_parts("team", &title, &note, &username, &username, &link_part));
    let (_, signature) = crate::device_registry::sign_as_device(crate::delivery::collect_message("invite-email", &identity, &device, at, &over).as_bytes()).ok_or("Unlock your Vault first.")?;
    let asked = crate::delivery::post_mail(
        "invite-email",
        json!({ "identity": me, "device": device, "at": at, "signature": B64.encode(signature), "email": email, "kind": "team", "name": title, "note": note, "sender_name": username, "username": username, "code": code, "fragment": link_part }),
    )
    .await;
    if let Err(why) = asked {
        return Err(match why.as_str() {
            "asked_not_to_be_emailed" => "This address has asked not to be emailed by Flowsta. Send them the link yourself.".to_string(),
            "too_many_today" => "You have sent as many invites by email as one day allows. Try again tomorrow.".to_string(),
            "too_many_to_this_address" => "This address has been sent as many invites as one day allows. Try again tomorrow, or send them the link yourself.".to_string(),
            "try_later" => "Flowsta is not sending invite emails right now. Try again later.".to_string(),
            "words_not_allowed" => "The team's name, your username and your note cannot hold a web address or anything that reads as one. The only link in the email is the invite itself.".to_string(),
            "needs_confirmed_address_and_username" => "Inviting by email needs a confirmed email address and a username of your own.".to_string(),
            "invalid_email" => "That does not read as an email address.".to_string(),
            "email_not_sent" => "The email could not be sent. Nothing was changed; try again.".to_string(),
            other => format!("The invite was not sent ({other})."),
        });
    }
    keep_sent(state, &Sent { code: code.clone(), email, kind: "team".into(), team: Some(team.to_string()), roles, name: title, note, at, state: "sent".into(), answered_by: None, proposal: None, problem: None }).await?;
    Ok(code)
}

/// Opens an emailed link in this Vault: the answer goes to whoever sent it.
pub(crate) async fn open(state: &Arc<AppState>, link: &str) -> Result<Opened, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let (from, code, kind) = read_fragment(link).ok_or("That is not an invite link from Flowsta.")?;
    if from == me {
        return Err("This is an invite you sent yourself.".into());
    }
    let have = opened_all(state).await?.into_iter().find(|(have, _)| have.code == code);
    let mut opened = have.as_ref().map(|(have, _)| have.clone()).unwrap_or(Opened { code: code.clone(), from, kind, at: crate::agreements::now_ms(), answered: false });
    if have.is_none() {
        keep(state, OPENED_ENTRY, &code, &opened, None).await?;
    }
    answer(state, &me, &mut opened).await?;
    Ok(opened)
}

async fn answer(state: &Arc<AppState>, me: &str, opened: &mut Opened) -> Result<bool, String> {
    if opened.answered {
        return Ok(false);
    }
    let at = crate::agreements::now_ms();
    let signed = crate::team_home::sign_as(state, me, &answer_text(&opened.code, me, at), at)?;
    crate::delivery::leave(&opened.from, &answer_mail(crate::delivery::MAIL_FORMAT, &opened.code, &signed)).await?;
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
    keep_sent(state, &sent).await?;
    Ok(Taken::Yes)
}

/// Each round: an answer not yet left is left; invites still waiting are
/// asked after (declined, ran out). True when anything changed.
pub(crate) async fn round(state: &Arc<AppState>, me: &str) -> Result<bool, String> {
    let mut changed = false;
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
    pub roles: Vec<String>,
    pub name: String,
    pub state: String,
    pub answered_by: Option<String>,
    pub proposal: Option<String>,
    pub problem: Option<String>,
    /// The link the email carries, for "Copy link".
    pub link: String,
}

pub(crate) async fn sent_out(state: &Arc<AppState>) -> Result<Vec<SentOut>, String> {
    let me = crate::agreements::me(state).unwrap_or_default();
    Ok(sent_all(state)
        .await?
        .into_iter()
        .map(|(sent, _)| SentOut { link: format!("{}#{}", crate::delivery::invite_page_url(), fragment(&me, &sent.code, &sent.kind)), code: sent.code, email: sent.email, kind: sent.kind, team: sent.team, roles: sent.roles, name: sent.name, state: sent.state, answered_by: sent.answered_by, proposal: sent.proposal, problem: sent.problem })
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
        let part = fragment(&did(1), &code, "team");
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
        assert_eq!(read_fragment(&fragment("not an identity", &code, "team")), None);
        assert_eq!(read_fragment(&fragment(&did(1), "short", "team")), None);
        assert_eq!(read_fragment(&fragment(&did(1), &code, "something else")), None);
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
}
