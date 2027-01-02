//! Promises: one thing a party of an agreement is to do for another.
//!
//! Nothing makes anyone keep a promise. What the Vault does is keep the
//! record: the one who promised says "I have done this", and may name the
//! file they made, whose fingerprint goes under their signature; each party
//! it was for answers "Received", or says what is wrong. Every step is a
//! signed record of the agreement, sent to the other parties like a
//! signature is.
//!
//! The file itself never passes through here. Only its name and its
//! fingerprints are recorded: the SHA-256 of its bytes, and for a picture
//! a fingerprint of how it looks, so a copy that was resized or saved again
//! can still be told to be the same picture.
//!
//! Every time in these records is its signer's own clock. The record that
//! something was done is also sealed at once, unless the agreement asks for
//! no public record, so its date can later be shown from the public record.

use crate::agreements::{self, Kept};
use crate::commands::AppState;
use flowsta_agreements as format;
use flowsta_certificates::NoRecords;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

/// The largest file whose look is fingerprinted: it is read whole for that.
const LOOK_MAX: u64 = 64 * 1024 * 1024;

/// What was handed over, as the page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HandedOut {
    pub name: String,
    pub sha256: String,
    /// True when how it looks was recorded too (a picture).
    pub look: bool,
}

/// One party's answer to what was handed over.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AnswerOut {
    pub by: String,
    /// When, by their own clock.
    pub at: u64,
    /// What they say is wrong; `None` when they said it was received.
    pub problem: Option<String>,
    /// On a problem: when this same person had said this hand-over was
    /// received, if they had. A fault found later does not hide that.
    pub received_before: Option<u64>,
}

/// Where one promise stands, for the agreement's page.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PromiseOut {
    pub id: String,
    /// The role that is to do it, and the role it is for (`None`: everyone else).
    pub who: String,
    pub to: Option<String>,
    pub what: String,
    pub by: Option<u64>,
    /// "not_yet" (the agreement is not in force), "open", "done" (said
    /// done, no answer yet), "received", or "problem".
    pub state: &'static str,
    /// This person is the one to do it.
    pub mine: bool,
    /// This person is one it was made to.
    pub for_me: bool,
    /// Who said it was done, and when by their own clock.
    pub done_by: Option<String>,
    pub done_at: Option<u64>,
    pub handed: Option<HandedOut>,
    /// The date of this identity's own seal of the "done" record, when it
    /// made one. Nobody else is shown it: it does not travel with the record.
    pub sealed_at: Option<u64>,
    pub answers: Vec<AnswerOut>,
    /// This person's own answer is among them.
    pub answered: bool,
}

fn is_person(parties: &[&format::Party], me: &str) -> bool {
    parties.iter().any(|party| matches!(party, format::Party::Person(did) if did == me))
}

/// The records of an agreement that hold, and when it was complete.
fn read(agreement: &format::Agreement, kept: &Kept, now: u64) -> (Vec<format::Checked>, Option<u64>) {
    let records: Vec<format::Checked> = kept.signed.iter().filter_map(|record| format::check_signed(agreement, record, &NoRecords).ok()).collect();
    let complete = format::standing(agreement, &records, now, &|_, _, _| None).complete_at;
    (records, complete)
}

/// Where each promise of an agreement stands, as `me` sees it.
pub(crate) fn standing_of(kept: &Kept, me: Option<&str>, now: u64) -> Vec<PromiseOut> {
    if kept.draft {
        return Vec::new();
    }
    let Ok(agreement) = format::check(&kept.document) else { return Vec::new() };
    let (records, complete) = read(&agreement, kept, now);
    format::promises(&agreement, &records, complete, now)
        .into_iter()
        .map(|p| {
            let mine = me.is_some_and(|me| is_person(&agreement.holders(std::slice::from_ref(&p.who)), me));
            let for_me = !mine
                && me.is_some_and(|me| match &p.to {
                    Some(to) => is_person(&agreement.holders(std::slice::from_ref(to)), me),
                    None => is_person(&agreement.parties(), me),
                });
            let state = match (&p.done, complete) {
                (_, None) => "not_yet",
                (None, _) => "open",
                (Some(_), _) if p.answers.iter().any(|a| a.problem.is_some()) => "problem",
                (Some(_), _) if p.received() => "received",
                (Some(_), _) => "done",
            };
            let answered = me.is_some_and(|me| p.answers.iter().any(|a| a.by == me));
            PromiseOut {
                state,
                mine,
                for_me,
                answered,
                done_by: p.done.as_ref().map(|d| d.by.clone()),
                done_at: p.done.as_ref().map(|d| d.at),
                handed: p.done.as_ref().and_then(|d| d.handed.as_ref()).map(|h| HandedOut { name: h.name.clone(), sha256: h.sha256.clone(), look: h.perceptual.is_some() }),
                sealed_at: None,
                answers: p
                    .answers
                    .iter()
                    .map(|a| AnswerOut {
                        by: a.by.clone(),
                        at: a.at,
                        problem: a.problem.clone(),
                        received_before: a.problem.as_ref().and(p.done.as_ref()).and_then(|done| {
                            records
                                .iter()
                                .map(|c| &c.signed)
                                .filter(|s| s.act == format::Act::Received && s.signer == a.by && s.team().is_none())
                                .filter(|s| s.promise.as_deref() == Some(p.id.as_str()) && s.answers.as_deref() == Some(done.mark.as_str()))
                                .filter(|s| complete.is_some_and(|complete| s.at >= complete) && s.at < a.at)
                                .map(|s| s.at)
                                .max()
                        }),
                    })
                    .collect(),
                id: p.id,
                who: p.who,
                to: p.to,
                what: p.what,
                by: p.by,
            }
        })
        .collect()
}

/// The name a seal of a "done" record is kept under.
fn seal_about(key: &str, mark: &str) -> String {
    format!("promise:{key}:{mark}")
}

/// The "done" record that stands for a promise: its mark and its signature.
fn done_that_stands(agreement: &format::Agreement, kept: &Kept, promise: &str, now: u64) -> Option<(format::PromiseDone, Vec<u8>)> {
    let (records, complete) = read(agreement, kept, now);
    let done = format::promises(agreement, &records, complete, now).into_iter().find(|p| p.id == promise)?.done?;
    let signature = records.iter().map(|c| &c.signed).find(|s| s.act == format::Act::Done && format::done_mark(s) == done.mark)?.signature.clone();
    Some((done, signature))
}

/// [`standing_of`], with the public date of each "done" record this
/// identity sealed.
pub(crate) async fn shown(state: &Arc<AppState>, kept: &Kept, me: Option<&str>, now: u64) -> Vec<PromiseOut> {
    let mut out = standing_of(kept, me, now);
    if out.iter().all(|p| p.done_at.is_none()) {
        return out;
    }
    let Ok(agreement) = format::check(&kept.document) else { return out };
    for p in out.iter_mut().filter(|p| p.done_at.is_some()) {
        let Some((_, signature)) = done_that_stands(&agreement, kept, &p.id, now) else { continue };
        p.sealed_at = crate::seals::sealed_at(state, "promise", &format::sealed_of_signature(&agreement.hash, &signature)).await;
    }
    out
}

/// One file is fingerprinted at a time: a picture is held whole and decoded.
static ONE_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The most points a picture may have for its look to be worked out.
const LOOK_POINTS_MAX: u64 = 40_000_000;

/// A file a person picked: its name and fingerprints. Only a file itself
/// is read, never a pipe or a device, which have no end.
pub(crate) fn fingerprints(path: &str) -> Result<format::Handed, String> {
    let _one = ONE_FILE.lock().unwrap_or_else(|held| held.into_inner());
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let path = std::path::Path::new(path);
    let unreadable = |e: std::io::Error| format!("The file could not be read: {e}");
    if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err("That is not a file.".into());
    }
    let mut file = std::fs::File::open(path).map_err(unreadable)?;
    let opened = file.metadata().map_err(unreadable)?;
    if !opened.is_file() {
        return Err("That is not a file.".into());
    }
    // A small enough file is read once, for both fingerprints.
    let look_too = opened.len() <= LOOK_MAX;
    let (mut hasher, mut piece, mut whole) = (Sha256::new(), vec![0u8; 1 << 16], Vec::new());
    loop {
        let n = file.read(&mut piece).map_err(unreadable)?;
        if n == 0 {
            break;
        }
        hasher.update(&piece[..n]);
        if look_too && whole.len() as u64 + n as u64 <= LOOK_MAX {
            whole.extend_from_slice(&piece[..n]);
        }
    }
    let perceptual = if look_too { look_of(&whole) } else { None };
    let name: String = path.file_name().map(|name| name.to_string_lossy().chars().filter(|c| !c.is_control()).take(200).collect()).unwrap_or_default();
    let name = name.trim().to_string();
    Ok(format::Handed { name: if name.is_empty() { "file".into() } else { name }, sha256: hex::encode(hasher.finalize()), perceptual })
}

/// How a picture looks, as hex. Other kinds of file have none here, and
/// neither has a picture too large to open safely: its size is read from
/// its header before anything is decoded.
fn look_of(data: &[u8]) -> Option<String> {
    let (wide, high) = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?.into_dimensions().ok()?;
    if u64::from(wide) * u64::from(high) > LOOK_POINTS_MAX {
        return None;
    }
    let found = crate::file_analyzer::generate_perceptual_hash(data)?;
    (found.hash_type == "ImagePHash" && (4..=64).contains(&found.hash_value.len())).then(|| hex::encode(found.hash_value))
}

/// How a file a person was given compares with what was handed over.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FileCheck {
    /// Byte for byte the file that was handed over.
    pub same: bool,
    /// When it is not, and both are pictures: how alike they look, 0 to 100.
    pub alike: Option<u32>,
}

pub(crate) fn compare(handed: &format::Handed, found: &format::Handed) -> FileCheck {
    if handed.sha256 == found.sha256 {
        return FileCheck { same: true, alike: None };
    }
    let alike = match (handed.perceptual.as_deref().and_then(|h| hex::decode(h).ok()), found.perceptual.as_deref().and_then(|h| hex::decode(h).ok())) {
        (Some(a), Some(b)) if a.len() == b.len() && !a.is_empty() => {
            let bits = (a.len() * 8) as u32;
            Some(crate::file_analyzer::similarity_percentage(crate::file_analyzer::hamming_distance(&a, &b), bits))
        }
        _ => None,
    };
    FileCheck { same: false, alike }
}

/// The agreement a promise step is taken on, once it is in force.
async fn held(state: &Arc<AppState>, key: &str) -> Result<(Kept, format::Agreement), String> {
    let Some((kept, _, _)) = agreements::find(state, key).await? else { return Err("This agreement is no longer here.".into()) };
    if kept.draft {
        return Err("A draft is sent before anything else can be done with it.".into());
    }
    let agreement = format::check(&kept.document).map_err(|_| "This agreement no longer passes the check.".to_string())?;
    Ok((kept, agreement))
}

/// Signs one record about a promise and keeps it. Gives back the agreement
/// as now held, and the record's signature.
async fn record(state: &Arc<AppState>, mut kept: Kept, agreement: &format::Agreement, signed: format::Signed) -> Result<(Kept, Vec<u8>), String> {
    let value = agreements::sign_as(agreement, signed, &|message| crate::device_registry::sign_as_device(message), crate::certificate::held(state))?;
    let signature = format::Signed::from_value(&value)?.signature;
    kept.signed.push(value);
    agreements::keep(state, &kept).await?;
    Ok((kept, signature))
}

fn blank(act: format::Act, me: &str, at: u64, username: Option<String>, promise: &str) -> format::Signed {
    format::Signed { act, party: me.to_string(), signer: me.to_string(), at, username, stated_name: None, note: None, covered: false, promise: Some(promise.to_string()), handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() }
}

/// "I have done this", with the file that was made when there is one.
#[tauri::command]
pub async fn agreement_promise_done(key: String, promise: String, file: Option<String>, state: State<'_, Arc<AppState>>) -> Result<Vec<PromiseOut>, String> {
    let me = agreements::me(&state).ok_or("Unlock your Vault first.")?;
    // Whether it is theirs to do, before any file is read.
    let may = |kept: &Kept| match standing_of(kept, Some(&me), agreements::now_ms()).into_iter().find(|p| p.id == promise) {
        None => Err("The agreement has no such promise.".to_string()),
        Some(p) if !p.mine => Err("Only the one who promised this can say it is done.".to_string()),
        Some(p) if p.state == "not_yet" => Err("A promise can be marked done once everyone has signed the agreement.".to_string()),
        Some(p) if p.state == "received" => Err("This was already received.".to_string()),
        Some(_) => Ok(()),
    };
    may(&held(&state, &key).await?.0)?;
    let handed = match file {
        Some(path) => Some(tokio::task::spawn_blocking(move || fingerprints(&path)).await.map_err(|e| e.to_string())??),
        None => None,
    };
    // Read again: a large file takes a while, and a record from another
    // party may have arrived meanwhile.
    let (kept, agreement) = held(&state, &key).await?;
    may(&kept)?;
    let now = agreements::now_ms();
    let mut signed = blank(format::Act::Done, &me, now, agreements::my_username(&state), &promise);
    signed.handed = handed;
    let (kept, signature) = record(&state, kept, &agreement, signed).await?;
    // This identity's seal of the record, unless the agreement asks for no
    // public record. The record stands without it. A seal that is queued
    // and cannot be written now is written in a later round; one that
    // could not be queued is not tried again.
    if agreement.public != format::Public::Nothing {
        let mark = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&signature)); // as `format::done_mark`
        let (state, about, sealed) = (state.inner().clone(), seal_about(&kept.key, &mark), format::sealed_of_signature(&agreement.hash, &signature));
        tauri::async_runtime::spawn(async move {
            if let Err(why) = crate::seals::seal_at_once(&state, "promise", &about, &sealed).await {
                log::warn!("promise: the seal was not written yet: {why}");
            }
        });
    }
    Ok(standing_of(&kept, Some(&me), now))
}

/// "Received", or what is wrong (`problem`), about what was handed over.
#[tauri::command]
pub async fn agreement_promise_answer(key: String, promise: String, problem: Option<String>, state: State<'_, Arc<AppState>>) -> Result<Vec<PromiseOut>, String> {
    let me = agreements::me(&state).ok_or("Unlock your Vault first.")?;
    let (kept, agreement) = held(&state, &key).await?;
    let now = agreements::now_ms();
    let Some((done, _)) = done_that_stands(&agreement, &kept, &promise, now) else { return Err("Nobody has said this is done yet.".into()) };
    let problem = problem.map(|text| text.trim().to_string());
    if problem.as_deref() == Some("") {
        return Err("Say what is wrong.".into());
    }
    let mut signed = blank(if problem.is_some() { format::Act::Problem } else { format::Act::Received }, &me, now, agreements::my_username(&state), &promise);
    signed.note = problem;
    signed.answers = Some(done.mark);
    let (kept, _) = record(&state, kept, &agreement, signed).await?;
    Ok(standing_of(&kept, Some(&me), now))
}

/// "Check the file I was given" against what was handed over.
#[tauri::command]
pub async fn agreement_promise_check_file(key: String, promise: String, path: String, state: State<'_, Arc<AppState>>) -> Result<FileCheck, String> {
    let (kept, agreement) = held(&state, &key).await?;
    let handed = done_that_stands(&agreement, &kept, &promise, agreements::now_ms()).and_then(|(done, _)| done.handed).ok_or("No file was handed over for this.")?;
    let found = tokio::task::spawn_blocking(move || fingerprints(&path)).await.map_err(|e| e.to_string())??;
    Ok(compare(&handed, &found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::{json, Value};

    const NOW: u64 = 1_800_000_000_000;

    fn did(seed: u8) -> String {
        format::did_of(&SigningKey::from_bytes(&[seed; 32]).verifying_key().to_bytes())
    }

    fn document() -> Value {
        json!({
            "format": "flowsta.agreement.v1",
            "title": "A logo",
            "made_by": did(1),
            "made_at": agreements::moment_text(NOW - 60_000),
            "open_until": agreements::moment_text(NOW + 86_400_000),
            "blocks": [
                { "block": "parties", "roles": { "client": [did(1)], "contractor": [did(2)] } },
                { "block": "promise", "id": "logo", "who": "contractor", "to": "client", "what": "Deliver the logo", "by": agreements::moment_text(NOW + 86_400_000) },
            ],
        })
    }

    fn sign(agreement: &format::Agreement, seed: u8, signed: format::Signed) -> Value {
        agreements::sign_as(agreement, signed, &|message| Some((SigningKey::from_bytes(&[seed; 32]).verifying_key().to_bytes(), SigningKey::from_bytes(&[seed; 32]).sign(message).to_bytes().to_vec())), None).expect("the record holds")
    }

    fn plain(act: format::Act, seed: u8, at: u64) -> format::Signed {
        format::Signed { promise: None, ..blank(act, &did(seed), at, None, "") }
    }

    fn kept(signed: Vec<Value>) -> Kept {
        let document = document();
        let agreement = format::check(&document).expect("the document passes");
        Kept { key: agreement.hash.clone(), draft: false, document, signed, came: agreements::Came::Here, sent_at: Some(NOW), sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None }
    }

    #[test]
    fn a_promise_goes_from_open_to_done_to_received_or_a_problem() {
        let agreement = format::check(&document()).expect("the document passes");
        let (client, contractor) = (did(1), did(2));
        let made = sign(&agreement, 1, plain(format::Act::Made, 1, NOW - 50_000));
        let one = sign(&agreement, 1, plain(format::Act::Sign, 1, NOW - 40_000));
        // Before everyone has signed, nothing can be done under it.
        let waiting = standing_of(&kept(vec![made.clone(), one.clone()]), Some(&contractor), NOW);
        assert_eq!((waiting.len(), waiting[0].state, waiting[0].mine, waiting[0].for_me), (1, "not_yet", true, false));

        let two = sign(&agreement, 2, plain(format::Act::Sign, 2, NOW - 30_000));
        let signed = vec![made, one, two];
        let open = standing_of(&kept(signed.clone()), Some(&client), NOW);
        assert_eq!((open[0].state, open[0].mine, open[0].for_me, open[0].answered), ("open", false, true, false));

        // The contractor says it is done, with the file.
        let mut done = blank(format::Act::Done, &contractor, NOW - 20_000, None, "logo");
        done.handed = Some(format::Handed { name: "logo.png".into(), sha256: "ab".repeat(32), perceptual: Some("0f".repeat(8)) });
        let done = sign(&agreement, 2, done);
        let mut with_done = signed.clone();
        with_done.push(done.clone());
        let said = standing_of(&kept(with_done.clone()), Some(&client), NOW);
        assert_eq!((said[0].state, said[0].done_by.as_deref(), said[0].done_at), ("done", Some(contractor.as_str()), Some(NOW - 20_000)));
        assert_eq!(said[0].handed, Some(HandedOut { name: "logo.png".into(), sha256: "ab".repeat(32), look: true }));
        let (stands, signature) = done_that_stands(&agreement, &kept(with_done.clone()), "logo", NOW).expect("a done record stands");
        assert_eq!(signature, format::Signed::from_value(&done).unwrap().signature);

        // The client answers that very hand-over.
        let mut received = blank(format::Act::Received, &client, NOW - 10_000, None, "logo");
        received.answers = Some(stands.mark.clone());
        let mut with_answer = with_done.clone();
        with_answer.push(sign(&agreement, 1, received));
        let got = standing_of(&kept(with_answer.clone()), Some(&client), NOW);
        assert_eq!((got[0].state, got[0].answered, got[0].answers.len()), ("received", true, 1));

        let mut problem = blank(format::Act::Problem, &client, NOW - 5_000, None, "logo");
        problem.note = Some("It will not open.".into());
        problem.answers = Some(stands.mark);
        let mut with_problem = with_done;
        with_problem.push(sign(&agreement, 1, problem));
        let wrong = standing_of(&kept(with_problem.clone()), Some(&contractor), NOW);
        assert_eq!((wrong[0].state, wrong[0].answers[0].problem.as_deref(), wrong[0].answered), ("problem", Some("It will not open."), false));
        assert_eq!(wrong[0].answers[0].received_before, None);

        // Received first, a fault found later: it reads as a problem, and the earlier "received" is still told.
        let mut both = with_answer.clone();
        both.push(with_problem.last().unwrap().clone());
        let later = standing_of(&kept(both), Some(&contractor), NOW);
        assert_eq!((later[0].state, later[0].answers.len(), later[0].answers[0].received_before), ("problem", 1, Some(NOW - 10_000)));

        // Someone who is no party sees it and can do nothing with it.
        let outside = standing_of(&kept(signed), Some(&did(9)), NOW);
        assert!(!outside[0].mine && !outside[0].for_me);
    }

    #[test]
    fn a_file_is_known_by_its_bytes_and_a_picture_by_its_look() {
        let folder = std::env::temp_dir().join(format!("promise-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let text = folder.join("notes.txt");
        std::fs::write(&text, b"what was made").unwrap();
        let found = fingerprints(text.to_str().unwrap()).expect("a file");
        assert_eq!((found.name.as_str(), found.sha256.len(), found.perceptual.is_none()), ("notes.txt", 64, true));
        assert!(compare(&found, &found).same);
        // A folder is not a file; a missing file says so.
        assert!(fingerprints(folder.to_str().unwrap()).is_err());
        assert!(fingerprints(folder.join("nothing").to_str().unwrap()).is_err());

        // The same picture, saved again at another size, is not the same file but looks alike.
        let picture = |side: u32| {
            let image = image::RgbImage::from_fn(side, side, |x, y| if (x * 8 / side + y * 8 / side) % 2 == 0 { image::Rgb([240, 240, 240]) } else { image::Rgb([20, 60, 200]) });
            let path = folder.join(format!("logo-{side}.png"));
            image.save(&path).unwrap();
            fingerprints(path.to_str().unwrap()).expect("a picture")
        };
        let (large, small) = (picture(256), picture(128));
        assert!(large.perceptual.is_some() && small.perceptual.is_some());
        // A picture whose header claims more points than are opened has no look taken.
        let mut header = std::fs::read(folder.join("logo-128.png")).unwrap();
        header[16..24].copy_from_slice(&[0, 0, 0x40, 0, 0, 0, 0x40, 0]);
        assert!(look_of(&header).is_none());
        let check = compare(&large, &small);
        assert!(!check.same);
        assert!(check.alike.is_some_and(|alike| alike >= 90), "{check:?}");
        // A file that is no picture has nothing to compare by look.
        assert_eq!(compare(&large, &found), FileCheck { same: false, alike: None });
        let _ = std::fs::remove_dir_all(&folder);
    }
}
