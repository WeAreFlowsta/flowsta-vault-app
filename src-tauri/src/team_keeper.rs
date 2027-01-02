//! A computer that keeps copies for a team.
//!
//! A team can add a computer that stores and passes on what the team
//! writes and can read none of it. In the team's record it is a member of
//! its own kind, with no role. Here is what the two Vaults do:
//!
//! - **The Vault of whoever added it** hands it the seed of each home of
//!   the team, and nothing else: never the team's key, never its history.
//!   The seed goes in mail sealed to that computer's identity and signed
//!   for it alone.
//! - **The computer's Vault** asks its person once whether to keep copies
//!   for whoever asked. After a yes it joins each home it is handed, under
//!   an app of its own, and never writes there. It cannot tell what the
//!   team is called, who is in it or what it writes: it holds no key.
//!
//! Mail carries no sender anyone can trust, so what this computer keeps is
//! kept per asker: each identity that asks is its own question to the
//! person, shown with who asks, and a yes to one is never a yes to
//! another. A stranger who learns a team's id can ask; they cannot take
//! the place of the person the team's member knows, and cannot use up the
//! room for real asks, because an unanswered ask gives way to a newer one.
//! Saying no, or stopping, forgets the ask: whoever looks after the
//! computer in the team can send it again.

use crate::commands::AppState;
use crate::team_home::Taken;
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// Mail that hands a home's seed to a computer that keeps copies.
pub(crate) const KIND: &str = "team-keep";
/// The entry type the computer's Vault keeps what it was handed in.
pub(crate) const ENTRY: &str = "team_kept";
const LABEL: &str = "flowsta-team-keep:v2:";
/// The apps a kept home runs as start with this, and no other app does.
pub(crate) const APP_PREFIX: &str = "team_kept_";
/// How many asks one identity keeps copies for, how many more wait for
/// an answer, and how many homes of one team are kept.
const MAX_KEPT: usize = 20;
const MAX_ASKS: usize = 20;
const MAX_HOMES: usize = 50;
/// A hand-over dated further ahead than this is not taken.
const AHEAD_MS: u64 = 10 * 60 * 1000;

/// One home of a team, as a computer that keeps copies holds it.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub(crate) struct KeptHome {
    pub generation: u32,
    /// What caused it: two homes of one team can carry one number (see
    /// `team_home::Secrets::cause`). Empty in what was kept before.
    #[serde(default)]
    pub cause: String,
    pub seed: String,
}

// Never printed: the seed is the door to the home.
impl std::fmt::Debug for KeptHome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "KeptHome {{ generation: {} }}", self.generation)
    }
}

/// What this identity keeps copies of for one team at one person's asking.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Kept {
    pub team: String,
    /// Who asked: the only identity whose hand-overs are added to this.
    pub by: String,
    pub asked_at: u64,
    /// The person here said yes.
    #[serde(default)]
    pub agreed: bool,
    /// Oldest first.
    #[serde(default)]
    pub homes: Vec<KeptHome>,
}

impl Kept {
    /// What names this ask in app ids and in the person's private data:
    /// made from the whole team id and the asker, so two asks never share
    /// one whatever their ids look like.
    pub(crate) fn tag(&self) -> String {
        tag_of(&self.team, &self.by)
    }
}

pub(crate) fn tag_of(team: &str, by: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"flowsta-team-kept:v1:");
    hash.update(team.as_bytes());
    hash.update([0]);
    hash.update(by.as_bytes());
    hex::encode(&hash.finalize()[..10])
}

/// What whoever hands a seed over signs: the team, the generation, what
/// caused it, the seed's fingerprint, the computer it is for, themselves and the time.
/// Naming the computer keeps one hand-over from being passed to another.
pub(crate) fn keep_text(team: &str, home: &KeptHome, to: &str, by: &str, at: u64) -> String {
    use sha2::{Digest, Sha256};
    format!("{LABEL}{team}:{}:{}:{}:{to}:{by}:{at}", home.generation, home.cause, hex::encode(Sha256::digest(home.seed.as_bytes())))
}

/// The mail that hands one home's seed over.
pub(crate) fn keep_mail(mail_format: &str, team: &str, home: &KeptHome, signed: &teams::Signature) -> Vec<u8> {
    json!({ "mail": mail_format, "kind": KIND, "team": team, "generation": home.generation, "cause": home.cause, "seed": home.seed, "signed": signed.to_value() }).to_string().into_bytes()
}

/// A hand-over as it reads, when it is whole and signed for `me`.
pub(crate) fn read_mail(mail: &Value, me: &str, now: u64) -> Option<(String, KeptHome, String, u64)> {
    if mail.get("kind").and_then(Value::as_str) != Some(KIND) {
        return None;
    }
    let team = mail.get("team")?.as_str().filter(|team| !team.is_empty() && team.len() <= 200)?.to_string();
    let home = KeptHome {
        generation: u32::try_from(mail.get("generation")?.as_u64()?).ok().filter(|generation| *generation >= 1)?,
        cause: mail.get("cause")?.as_str().filter(|cause| !cause.is_empty() && cause.len() <= 200 && !cause.contains(':'))?.to_string(),
        seed: mail.get("seed")?.as_str().filter(|seed| seed.len() >= 32 && seed.len() <= 200)?.to_string(),
    };
    let signed = teams::Signature::from_value(mail.get("signed")?).ok()?;
    if signed.at > now.saturating_add(AHEAD_MS) {
        return None;
    }
    signed.holds(&keep_text(&team, &home, me, &signed.signer, signed.at), &flowsta_certificates::NoRecords).ok()?;
    Some((team, home, signed.signer, signed.at))
}

/// What becomes of a hand-over.
#[derive(Debug, PartialEq)]
pub(crate) struct Change {
    /// The record to keep.
    pub keep: Kept,
    /// The person is asked: this asker has not asked for this team before.
    pub asks: bool,
    /// An older ask nobody answered, which gives way.
    pub gives_way: Option<Kept>,
}

/// What becomes of a hand-over, given what is held and the seeds this
/// identity already runs a home under (its own teams' and the kept ones').
pub(crate) fn taken(all: &[Kept], seeds: &[String], team: &str, home: KeptHome, by: &str, at: u64) -> Option<Change> {
    // One seed is one network: it is never joined twice under two names.
    if seeds.iter().any(|seed| *seed == home.seed) {
        return None;
    }
    match all.iter().find(|kept| kept.team == team && kept.by == by) {
        // The first word on a home stands.
        Some(kept) if kept.homes.iter().any(|have| have.generation == home.generation && (have.cause == home.cause || have.cause.is_empty())) => None,
        Some(kept) => {
            let mut keep = kept.clone();
            keep.homes.push(home);
            keep.homes.sort_by_key(|home| home.generation);
            // The oldest homes give way: a team that moved long ago is not there any more.
            while keep.homes.len() > MAX_HOMES {
                keep.homes.remove(0);
            }
            Some(Change { keep, asks: false, gives_way: None })
        }
        None => {
            let waiting: Vec<&Kept> = all.iter().filter(|kept| !kept.agreed).collect();
            let gives_way = if waiting.len() >= MAX_ASKS { waiting.iter().min_by_key(|kept| kept.asked_at).map(|kept| (*kept).clone()) } else { None };
            Some(Change { keep: Kept { team: team.to_string(), by: by.to_string(), asked_at: at, agreed: false, homes: vec![home] }, asks: true, gives_way })
        }
    }
}

/// The app a kept home runs as: one per ask, generation and cause, never
/// the app a member's own home runs as. One kept from before homes had a
/// cause keeps the name it runs under.
pub(crate) fn app_id(kept: &Kept, home: &KeptHome) -> String {
    use sha2::{Digest, Sha256};
    let plain = format!("{APP_PREFIX}{}_g{}", kept.tag(), home.generation);
    if home.cause.is_empty() {
        return plain;
    }
    format!("{plain}_{}", &hex::encode(Sha256::digest(home.cause.as_bytes()))[..32])
}

pub(crate) async fn kept_all(state: &Arc<AppState>) -> Result<Vec<(Kept, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == ENTRY)
        .filter_map(|item| serde_json::from_value::<Kept>(item.body).ok().map(|kept| (kept, item.action_hash)))
        .collect())
}

async fn keep(state: &Arc<AppState>, kept: &Kept, all: &[(Kept, String)]) -> Result<(), String> {
    let body = serde_json::to_value(kept).map_err(|e| e.to_string())?;
    let now = crate::agreements::now_ms();
    match all.iter().find(|(have, _)| have.team == kept.team && have.by == kept.by) {
        Some((have, _)) if have == kept => Ok(()),
        Some((_, action_hash)) => crate::sealed::sealed_replace_inner(state, action_hash, ENTRY.to_string(), body, Vec::new(), now).await.map(|_| ()),
        None => crate::sealed::sealed_store_spec(state, crate::sealed::StoreSpec { entry_type: ENTRY.to_string(), body, refs: Vec::new(), created_at: now, id: Some(format!("{ENTRY}:{}", kept.tag())), updated_at: Some(now), deleted: false }, None).await.map(|_| ()),
    }
}

/// A hand-over arrived in the mail.
pub(crate) async fn take(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let Some((team, home, by, at)) = read_mail(mail, me, crate::agreements::now_ms()) else { return Ok(Taken::No) };
    let held = crate::team_home::held_all(state).await?;
    // Someone in the team holds its key: they do not also keep copies of it.
    if by == me || held.iter().any(|(held, _)| held.team == team) {
        return Ok(Taken::No);
    }
    if crate::delivery::blocked(state).await.unwrap_or_default().iter().any(|(did, _)| *did == by) {
        return Ok(Taken::No);
    }
    let all = kept_all(state).await?;
    let only: Vec<Kept> = all.iter().map(|(kept, _)| kept.clone()).collect();
    let seeds: Vec<String> = held.iter().flat_map(|(held, _)| held.generations.iter().map(|home| home.seed.clone())).chain(only.iter().flat_map(|kept| kept.homes.iter().map(|home| home.seed.clone()))).collect();
    let Some(change) = taken(&only, &seeds, &team, home, &by, at) else { return Ok(Taken::No) };
    if let Some(old) = &change.gives_way {
        if let Some((_, action_hash)) = all.iter().find(|(have, _)| have.team == old.team && have.by == old.by) {
            crate::sealed::sealed_delete_inner(state, action_hash).await?;
        }
    }
    keep(state, &change.keep, &all).await?;
    Ok(if change.asks { Taken::AskedToKeep } else { Taken::Yes })
}

/// The person's answer to one ask: yes keeps copies; no, or a later
/// stop, forgets the ask. What was kept is taken off by the next round,
/// on every device of this identity.
pub(crate) async fn answer(state: &Arc<AppState>, team: &str, by: &str, yes: bool) -> Result<(), String> {
    let all = kept_all(state).await?;
    let Some((kept, action_hash)) = all.iter().find(|(kept, _)| kept.team == team && kept.by == by) else { return Err("Nobody asked this device to keep those copies.".into()) };
    if !yes {
        return crate::sealed::sealed_delete_inner(state, action_hash).await.map(|_| ());
    }
    if !kept.agreed && all.iter().filter(|(kept, _)| kept.agreed).count() >= MAX_KEPT {
        return Err(format!("This device keeps copies for {MAX_KEPT} teams, which is the most it keeps. Stop one first."));
    }
    keep(state, &Kept { agreed: true, ..kept.clone() }, &all).await
}

/// The apps to run and the apps to take off, given what is agreed and
/// which kept-home apps are installed.
pub(crate) fn reconcile(all: &[Kept], installed: &[String]) -> (Vec<(String, String)>, Vec<String>) {
    let wanted: Vec<(String, String)> = all.iter().filter(|kept| kept.agreed).flat_map(|kept| kept.homes.iter().map(move |home| (app_id(kept, home), home.seed.clone()))).collect();
    let off = installed.iter().filter(|app| app.starts_with(APP_PREFIX) && !wanted.iter().any(|(want, _)| want == *app)).cloned().collect();
    (wanted, off)
}

/// Joins every home this identity agreed to keep copies of, and takes
/// off every kept home it no longer agreed to: after a stop here or on
/// another device of this identity. True when something changed.
pub(crate) async fn round(state: &Arc<AppState>, resources: &std::path::Path) -> Result<bool, String> {
    let all: Vec<Kept> = kept_all(state).await?.into_iter().map(|(kept, _)| kept).collect();
    let (admin_port, _) = crate::hc::line_ports(state, crate::hc::Line::V07)?;
    let admin = flowsta_hc_lines::AdminClient::connect(crate::hc::Line::V07, admin_port, &crate::conductor::node_origin()).await.map_err(|e| format!("The network process did not answer: {}", e))?;
    let installed: Vec<String> = admin.list_apps().await.map_err(|e| format!("The network process did not list its apps: {}", e))?.into_iter().map(|app| app.app_id).collect();
    let (wanted, off) = reconcile(&all, &installed);
    let mut changed = false;
    for app in off {
        match admin.uninstall(&app, APP_PREFIX).await {
            Ok(()) => changed = true,
            Err(why) => log::info!("[team keeper] {} was not taken off (tried again next round): {}", app, why),
        }
    }
    for (app, seed) in wanted {
        match crate::team_home::join(state, resources, &app, &seed).await {
            Ok(new) => changed |= new,
            Err(why) => log::info!("[team keeper] a home was not joined (tried again next round): {}", why),
        }
    }
    Ok(changed)
}

/// What the person sees of one team this computer keeps copies for. It
/// has no name to show: the name is sealed with a key this computer does
/// not hold.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct KeptOut {
    pub team: String,
    pub by: String,
    pub asked_at: u64,
    pub agreed: bool,
    pub homes: usize,
    /// How many records it holds for the team now.
    pub records: usize,
}

pub(crate) async fn kept_out(state: &Arc<AppState>) -> Result<Vec<KeptOut>, String> {
    let mut out = Vec::new();
    for (kept, _) in kept_all(state).await? {
        let mut records = 0;
        if kept.agreed {
            for home in &kept.homes {
                records += crate::team_home::count_at(state, &app_id(&kept, home), &home.seed).await.unwrap_or(0);
            }
        }
        out.push(KeptOut { team: kept.team, by: kept.by, asked_at: kept.asked_at, agreed: kept.agreed, homes: kept.homes.len(), records });
    }
    out.sort_by(|a, b| b.asked_at.cmp(&a.asked_at));
    Ok(out)
}

/// Hands the team's current home to every computer that keeps copies and
/// that `me` added. True when something was left in the mailbox.
pub(crate) async fn hand_over(state: &Arc<AppState>, me: &str, held: &mut crate::team_home::Held, current: &crate::team_home::Secrets, record: &teams::Record) -> Result<bool, String> {
    let mut left = false;
    for keeper in looked_after(record, me) {
        if held.handed_to(current, &keeper) {
            continue;
        }
        let at = crate::agreements::now_ms();
        let home = KeptHome { generation: current.generation, cause: current.cause.clone(), seed: current.seed.clone() };
        let signed = crate::team_home::sign_in(state, &record.state, me, &keep_text(&current.team, &home, &keeper, me, at), at)?;
        match crate::delivery::leave(&keeper, &keep_mail(crate::delivery::MAIL_FORMAT, &current.team, &home, &signed)).await {
            Ok(receipt) => {
                held.handed.push(crate::team_home::Handed { to: keeper, generation: current.generation, cause: current.cause.clone(), receipt, at });
                left = true;
            }
            Err(why) => log::info!("[team keeper] a seed was not left in the mailbox (tried again next round): {}", why),
        }
    }
    Ok(left)
}

/// The computers that keep copies for the team and that `me` added: the
/// last change that added each one names who looks after it.
pub(crate) fn looked_after(record: &teams::Record, me: &str) -> Vec<String> {
    record
        .state
        .members
        .iter()
        .filter(|member| member.kind == teams::Kind::Keeper)
        .filter(|member| added_by(record, &member.did).as_deref() == Some(me))
        .map(|member| member.did.clone())
        .collect()
}

/// Who added the computer that is in the team now.
pub(crate) fn added_by(record: &teams::Record, keeper: &str) -> Option<String> {
    record.applied.iter().rev().find_map(|applied| match &applied.entry.proposal.act {
        teams::Act::Add { member, kind: teams::Kind::Keeper, .. } if member == keeper => Some(applied.entry.proposal.by.clone()),
        _ => None,
    })
}

#[tauri::command]
pub(crate) async fn team_kept(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<KeptOut>, String> {
    kept_out(state.inner()).await
}

#[tauri::command]
pub(crate) async fn team_keep_answer(team: String, by: String, yes: bool, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    answer(state.inner(), &team, &by, yes).await
}

/// Adds a computer that keeps copies to a team: `who` is its identity.
#[tauri::command]
pub(crate) async fn team_add_keeper(team: String, who: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    add(state.inner(), &team, &who).await
}

/// Hands a team's home to a computer that keeps copies once more: for
/// when its person said no, or the mail never reached it.
#[tauri::command]
pub(crate) async fn team_keeper_send_again(team: String, who: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    send_again(state.inner(), &team, &who).await
}

pub(crate) async fn add(state: &Arc<AppState>, team: &str, who: &str) -> Result<(), String> {
    if flowsta_agreements::did_key(who).is_none() {
        return Err("That is not a Flowsta identity.".into());
    }
    // Said now: a change that cannot apply would otherwise wait and apply later.
    let (_, _, _, _, record) = crate::team_home::open_team(state, team).await?;
    if record.state.member(who).is_some() {
        return Err("They are already in the team.".into());
    }
    crate::team_home::propose(state, team, json!({ "act": "add", "member": who, "kind": "keeper", "roles": [] }), None).await.map(|_| ())
}

pub(crate) async fn send_again(state: &Arc<AppState>, team: &str, who: &str) -> Result<(), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let (_, mut held, _, _, record) = crate::team_home::open_team(state, team).await?;
    if !looked_after(&record, &me).iter().any(|keeper| keeper == who) {
        return Err("Whoever added that device to the team sends it the team's home.".into());
    }
    held.handed.retain(|handed| handed.to != who);
    crate::team_home::keep_held(state, &me, &held).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(generation: u32) -> KeptHome {
        KeptHome { generation, cause: format!("change {generation}"), seed: format!("flowsta-team-home-{}", "ab".repeat(32)) }
    }

    fn ask(team: &str, by: &str, at: u64) -> Kept {
        Kept { team: team.into(), by: by.into(), asked_at: at, agreed: false, homes: vec![home(1)] }
    }

    fn other(generation: u32, n: usize) -> KeptHome {
        KeptHome { generation, cause: format!("change {generation}"), seed: format!("flowsta-team-home-{n:064}") }
    }

    #[test]
    fn each_asker_is_their_own_question_and_none_takes_anothers_place() {
        // The first hand-over from someone for a team asks the person.
        let first = taken(&[], &[], "team-1", home(1), "did:key:zSam", 10).unwrap();
        assert!(first.asks && !first.keep.agreed && first.gives_way.is_none());
        let held = [Kept { agreed: true, ..first.keep.clone() }];
        // The next home of the same team from the same person is taken without asking again.
        let second = taken(&held, &[], "team-1", other(2, 2), "did:key:zSam", 20).unwrap();
        assert!(!second.asks && second.keep.agreed);
        assert_eq!(second.keep.homes.iter().map(|home| home.generation).collect::<Vec<_>>(), [1, 2]);
        // A generation held is not replaced.
        assert_eq!(taken(&held, &[], "team-1", other(1, 3), "did:key:zSam", 20), None);
        // Another home of the same number, for another change, is kept beside it.
        let beside = taken(&held, &[], "team-1", KeptHome { cause: "another change".into(), ..other(1, 3) }, "did:key:zSam", 20).unwrap();
        assert!(!beside.asks && beside.keep.homes.len() == 2);
        assert_ne!(app_id(&beside.keep, &beside.keep.homes[0]), app_id(&beside.keep, &beside.keep.homes[1]));
        // Someone else asking for the same team is another question, and the yes given to Sam is not theirs.
        let squatter = taken(&held, &[], "team-1", other(1, 4), "did:key:zMallory", 20).unwrap();
        assert!(squatter.asks && !squatter.keep.agreed && squatter.keep.by == "did:key:zMallory");
        assert_ne!(app_id(&squatter.keep, &home(1)), app_id(&held[0], &home(1)));
        // A seed already run here, as a member or as a keeper, is never joined under another name.
        assert_eq!(taken(&held, &[home(1).seed], "team-9", home(1), "did:key:zMallory", 20), None);
        // Asks nobody answered give way, oldest first, so they never crowd a real one out; a yes is never dropped for one.
        let mut many: Vec<Kept> = (0..MAX_ASKS).map(|n| ask(&format!("junk-{n}"), "did:key:zMallory", 100 + n as u64)).collect();
        many.push(held[0].clone());
        let real = taken(&many, &[], "team-2", other(1, 5), "did:key:zSam", 500).unwrap();
        assert_eq!(real.gives_way.as_ref().map(|old| old.team.as_str()), Some("junk-0"));
        assert!(real.asks);
        // A team that moved many times: the oldest homes give way.
        let full = [Kept { agreed: true, homes: (1..=MAX_HOMES as u32).map(|g| other(g, g as usize)).collect(), ..first.keep.clone() }];
        let next = taken(&full, &[], "team-1", other(MAX_HOMES as u32 + 1, 999), "did:key:zSam", 20).unwrap();
        assert_eq!((next.keep.homes.len(), next.keep.homes[0].generation), (MAX_HOMES, 2));
    }

    #[test]
    fn what_runs_is_what_was_agreed_and_everything_else_kept_is_taken_off() {
        let yes = Kept { agreed: true, homes: vec![home(1), other(2, 2)], ..ask("team-1", "did:key:zSam", 1) };
        let waiting = ask("team-2", "did:key:zSam", 2);
        let installed = vec![app_id(&yes, &home(1)), app_id(&waiting, &home(1)), format!("{APP_PREFIX}gone_g1"), "team_home_abc_g1".to_string(), "private".to_string()];
        let (wanted, off) = reconcile(&[yes.clone(), waiting.clone()], &installed);
        assert_eq!(wanted.iter().map(|(app, _)| app.clone()).collect::<Vec<_>>(), [app_id(&yes, &home(1)), app_id(&yes, &home(2))]);
        // Never a member's own home, never the person's own data.
        assert_eq!(off, [app_id(&waiting, &home(1)), format!("{APP_PREFIX}gone_g1")]);
        // After a stop (the ask is forgotten) its homes come off.
        assert_eq!(reconcile(&[], &installed).1.len(), 3);
    }

    #[test]
    fn a_kept_home_never_shares_an_app_with_a_members_home_and_its_seed_is_not_printed() {
        let team = "sha256-0123456789abcdef0123456789abcdef";
        let kept = Kept { team: team.into(), by: "did:key:zSam".into(), asked_at: 1, agreed: true, homes: vec![home(2)] };
        assert!(app_id(&kept, &home(2)).starts_with(APP_PREFIX) && !app_id(&kept, &home(2)).starts_with("team_home_") && app_id(&kept, &KeptHome { cause: String::new(), ..home(2) }).ends_with("_g2"));
        // Team ids that end alike do not share an app, and the id is not in it.
        assert_ne!(tag_of(&format!("x{team}"), "did:key:zSam"), kept.tag());
        assert!(!app_id(&kept, &home(2)).contains("cdef0123"));
        assert!(!format!("{:?}", home(1)).contains("abab"));
        // The text signed names the computer: the same seed for another computer is another text.
        assert_ne!(keep_text(team, &home(1), "did:key:zNas", "did:key:zSam", 5), keep_text(team, &home(1), "did:key:zOther", "did:key:zSam", 5));
        assert!(!keep_text(team, &home(1), "did:key:zNas", "did:key:zSam", 5).contains(&home(1).seed));
    }
}
