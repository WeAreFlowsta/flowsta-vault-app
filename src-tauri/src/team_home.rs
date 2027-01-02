//! A team's home: one small private network per team, run by its members'
//! Vaults.
//!
//! The home is the private-data bundle under the team's own network seed.
//! Whoever holds the seed can join it, so the seed is the door, and every
//! record in it is sealed with the team key before it is written. What a
//! record holds is one of the team library's signed statements (the
//! founding agreement and its signatures, a proposed change, a signature
//! on one, a placed change, a daily head), so a record written by someone
//! who should not write is either unreadable or refused by the library's
//! own check: the home itself decides nothing.
//!
//! Someone who is no longer in the team is ignored at once by the library,
//! and then the home moves to a new seed and key that they never receive. Each
//! generation of the seed and key has a number; a record says which one it
//! was written with, and the old home keeps one pointer to the new one,
//! sealed with the new key.
//!
//! This file holds what needs no conductor: the secrets, the mail that
//! hands them to a member, the record a person's own devices share them
//! through, the pieces a home holds, and reading a home's pieces into the
//! team's history.

use crate::team_rules::role_says;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use flowsta_teams as teams;
use lair_keystore_api::dependencies::sodoken;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The format of a piece in a home.
pub(crate) const PIECE_FORMAT: &str = "flowsta.team-home.v1";
/// The kind of mail that hands a home's seed and key to a member.
pub(crate) const MAIL_KIND: &str = "team-key";
/// The entry type a person's own devices share a team's secrets through.
pub(crate) const SECRETS_ENTRY: &str = "team_secrets";

const NONCE_BYTES: usize = 24;
const MAC_BYTES: usize = 16;

/// What opens one generation of a team's home.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub(crate) struct Secrets {
    /// The team: the hash of its founding agreement.
    pub team: String,
    /// 1 for the home the team was founded in; one more after each move.
    pub generation: u32,
    /// What caused this home: the team itself for the first, the change
    /// someone went with for a later one. The number alone does not name a
    /// home: a change can lose its place to another after the home moved
    /// for it, and the home that follows the other carries the same
    /// number. Empty in what was kept before homes were named so, until
    /// the history fills it in ([`Held::stands`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cause: String,
    /// True for one whose cause was filled in: it runs under the name it had.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unnamed: bool,
    /// The home's network seed.
    pub seed: String,
    /// The team key, base64.
    pub key: String,
}

// Never printed: a log line with a seed or a key in it would hand the home over.
impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secrets {{ team: {}, generation: {} }}", self.team, self.generation)
    }
}

impl Secrets {
    /// A new seed and key for a team, from the system's random source.
    pub(crate) fn new(team: &str, generation: u32) -> Secrets {
        use rand::RngCore;
        let (mut seed, mut key) = ([0u8; 32], [0u8; 32]);
        rand::thread_rng().fill_bytes(&mut seed);
        rand::thread_rng().fill_bytes(&mut key);
        Secrets { team: team.to_string(), generation, cause: if generation == 1 { team.to_string() } else { format!("the change before home {generation}") }, unnamed: false, seed: format!("flowsta-team-home-{}", hex::encode(seed)), key: B64.encode(key) }
    }

    /// The seed and key one identity makes for a generation of a team's
    /// home, worked out from a secret every device of that identity holds
    /// (`own`, the key of its private data) and from what caused the
    /// generation (`cause`: the team itself for the first, the change that
    /// removed someone for a later one). Two devices of the person who
    /// makes a home therefore make the same one, and nobody without that
    /// secret can work it out.
    pub(crate) fn derived(own: &[u8; 32], team: &str, generation: u32, cause: &str) -> Secrets {
        use sha2::{Digest, Sha256};
        let part = |label: &[u8]| {
            let mut hash = Sha256::new();
            hash.update(label);
            hash.update(own);
            hash.update(format!(":{team}:{generation}:{cause}").as_bytes());
            hash.finalize()
        };
        Secrets { team: team.to_string(), generation, cause: cause.to_string(), unnamed: false, seed: format!("flowsta-team-home-{}", hex::encode(part(b"flowsta-team-home-seed:v1:"))), key: B64.encode(part(b"flowsta-team-home-key:v1:")) }
    }

    pub(crate) fn key_bytes(&self) -> Option<[u8; 32]> {
        B64.decode(&self.key).ok()?.try_into().ok()
    }

    /// Holds a team, a generation, a seed and a key of the right length.
    pub(crate) fn holds(&self) -> bool {
        !self.team.is_empty() && self.team.len() <= 200 && self.generation >= 1 && self.seed.len() >= 32 && self.seed.len() <= 200 && self.key_bytes().is_some()
    }

    /// The home's app on the conductor: one per team, generation and cause.
    pub(crate) fn app_id(&self) -> String {
        home_app_id(&self.team, self.generation, &self.cause, self.unnamed)
    }
}

/// [`Secrets::app_id`], for a home whose key is held no more.
pub(crate) fn home_app_id(team: &str, generation: u32, cause: &str, unnamed: bool) -> String {
    let short: String = team.chars().filter(|c| c.is_ascii_alphanumeric()).rev().take(20).collect::<Vec<_>>().into_iter().rev().collect();
    if generation == 1 || unnamed || cause.is_empty() {
        return format!("team_home_{short}_g{generation}");
    }
    use sha2::{Digest, Sha256};
    format!("team_home_{short}_g{generation}_{}", &hex::encode(Sha256::digest(cause.as_bytes()))[..32])
}

/// The label of what a member signs when handing a home's secrets over.
pub(crate) const HAND_OVER_LABEL: &str = "flowsta-team-key:v2:";

/// What whoever hands secrets over signs: the team, the generation, what
/// caused it, and the fingerprints of the seed and the key. Mail carries no sender, so
/// without this anyone could mail a member a seed and key of their own
/// and have the member write the team's content into a network they read.
pub(crate) fn hand_over_text(secrets: &Secrets, by: &str, at: u64) -> String {
    use sha2::{Digest, Sha256};
    let print = |bytes: &[u8]| hex::encode(Sha256::digest(bytes));
    format!("{HAND_OVER_LABEL}{}:{}:{}:{}:{}:{}:{}", secrets.team, secrets.generation, secrets.cause, print(secrets.seed.as_bytes()), print(secrets.key.as_bytes()), by, at)
}

/// The plain text sealed to a member's identity key and left in the
/// mailbox: the secrets of one generation of the home, signed by the
/// member handing them over.
pub(crate) fn key_mail(mail_format: &str, secrets: &Secrets, signed: &teams::Signature, history: Option<&History>) -> Vec<u8> {
    let mut mail = json!({ "mail": mail_format, "kind": MAIL_KIND, "team": secrets.team, "generation": secrets.generation, "cause": secrets.cause, "seed": secrets.seed, "key": secrets.key, "signed": signed.to_value() });
    if let Some(history) = history {
        mail["history"] = serde_json::to_value(history).unwrap_or(Value::Null);
    }
    mail.to_string().into_bytes()
}

/// Mail that invites a person to a team.
pub(crate) const INVITE_KIND: &str = "team-invite";
/// Mail in which the invited person's signature comes back.
pub(crate) const ACCEPT_KIND: &str = "team-accept";
/// The private record an invite is kept in until it is answered.
pub(crate) const INVITE_ENTRY: &str = "team_invite";

/// True for the kinds of mail this module takes.
pub(crate) fn is_team_mail(kind: &str) -> bool {
    [MAIL_KIND, INVITE_KIND, ACCEPT_KIND, crate::email_invites::ANSWER_KIND, crate::pause_asks::KIND, crate::team_keeper::KIND, crate::team_join::KIND, crate::team_join::NO_KIND, crate::team_join::OPEN_KIND, crate::team_past::ASK_KIND, crate::team_past::ANSWER_KIND].contains(&kind)
}

/// A team's history as mail carries it to someone who cannot read the
/// home: the founding agreement, its signatures, and every change in the
/// history. Whoever receives it reads it with the team library, which
/// trusts none of it unchecked.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct History {
    pub founding: Value,
    #[serde(default)]
    pub signed: Vec<Value>,
    #[serde(default)]
    pub entries: Vec<Value>,
    /// The proofs of a time the history rests on, and the notes on where
    /// the history stood that some of them are about.
    #[serde(default)]
    pub timed: Vec<crate::node_time::Timed>,
    #[serde(default)]
    pub heads: Vec<Value>,
}

impl History {
    pub(crate) fn of(pieces: &Pieces, record: &teams::Record) -> Option<History> {
        let about: std::collections::BTreeSet<&str> = pieces.timed.iter().map(|timed| timed.about.as_str()).collect();
        let heads: Vec<&teams::Head> = pieces.heads.iter().filter(|head| about.contains(head_about(head).as_str())).collect();
        let wanted: std::collections::BTreeSet<String> =
            record.applied.iter().map(|applied| applied.hash.clone()).chain(record.applied.iter().map(|applied| proposal_about(&applied.entry.proposal.hash()))).chain(heads.iter().map(|head| head_about(head))).collect();
        let timed = pieces.telling(&|about| wanted.contains(about));
        Some(History { founding: pieces.founding.clone()?, signed: pieces.founding_signed.clone(), entries: record.applied.iter().map(|applied| applied.entry.to_value()).collect(), timed, heads: heads.into_iter().map(head_value).collect() })
    }

    pub(crate) fn pieces(&self) -> Pieces {
        Pieces {
            founding: Some(self.founding.clone()),
            founding_signed: self.signed.clone(),
            entries: self.entries.iter().filter_map(|entry| teams::Entry::from_value(entry).ok()).collect(),
            heads: self.heads.iter().filter_map(head_of).collect(),
            // No cap: what is read of them is bounded where it is read.
            timed: self.timed.clone(),
            holders: crate::node_time::in_use(),
            ..Default::default()
        }
    }
}

/// How many changes that lost their place go along to a new home. More
/// than any team makes at one moment with another.
const BESIDE_MAX: usize = 500;

/// And how many that one person proposed: whoever was put out still writes
/// to the home before, and would fill the place of everyone's with theirs.
const BESIDE_EACH: usize = 16;

/// True once whoever proposed this change took it back: it is in the
/// history that they did, and nobody else's word for it counts.
fn was_taken_back(record: &teams::Record, hash: &str, by: &str) -> bool {
    record.applied.iter().any(|applied| applied.entry.proposal.by == by && matches!(&applied.entry.proposal.act, teams::Act::TakeBack { proposal } if proposal == hash))
}

/// An invite as the invited person keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Invite {
    pub team: String,
    /// The change that adds this person, as proposed.
    pub proposal: Value,
    /// The signatures it came with.
    #[serde(default)]
    pub signatures: Vec<Value>,
    pub history: History,
    pub at: u64,
    /// This person's signature, once they accept.
    #[serde(default)]
    pub answer: Option<Value>,
    /// The members the answer was left in the mailbox for.
    #[serde(default)]
    pub sent_to: Vec<String>,
    #[serde(default)]
    pub declined: bool,
    /// True once the team's history held here has this person joining by
    /// it. From then on it is neither shown nor answered: whether they are
    /// still in the team is the team's own page to say.
    #[serde(default)]
    pub used: bool,
}

impl Invite {
    /// Everything the agreement it is to says, with the rules in force in
    /// `team`. `None` where it holds something no page shows.
    pub(crate) fn says(&self, team: &teams::State) -> Option<crate::team_words::Said> {
        let pieces = self.history.pieces();
        let record = pieces.read(&self.team, &flowsta_certificates::NoRecords).ok()?;
        crate::team_words::said(&current_agreement(&pieces, &record)?, Some(&crate::team_words::Stands::of(team)))
    }

    /// True when `record` has this invite's change in it.
    pub(crate) fn used_in(&self, record: &teams::Record) -> bool {
        self.team == record.state.team && teams::Proposal::from_value(&self.proposal).is_ok_and(|proposal| record.applied.iter().any(|applied| applied.entry.proposal.hash() == proposal.hash()))
    }

    /// Reads an invite for `me`: the history must read as a team, the
    /// change must add this person and nobody else, and whoever proposes
    /// it must be a person in that team whose signature on it holds. Mail
    /// carries no sender; this is what stands in for one.
    pub(crate) fn reads(&self, me: &str, records: &impl flowsta_certificates::Records) -> Result<(teams::Proposal, teams::State), String> {
        let record = self.history.pieces().read(&self.team, records)?;
        let proposal = teams::Proposal::from_value(&self.proposal)?;
        if proposal.team != record.state.team {
            return Err("The invite is for another team than the history it carries.".into());
        }
        if was_taken_back(&record, &proposal.hash(), &proposal.by) {
            return Err("Whoever invited you took the invite back.".into());
        }
        let state = record.state;
        let teams::Act::Add { member, kind: teams::Kind::Person, agreement, .. } = &proposal.act else { return Err("This is not an invite for this identity.".into()) };
        if member != me {
            return Err("This is not an invite for this identity.".into());
        }
        // What is accepted is the agreement shown here: an invite made under another version is not answered.
        if *agreement != state.rules.hash {
            return Err("The team's agreement changed since this invite was made. Ask to be invited again.".into());
        }
        if state.ended {
            return Err("The team has ended.".into());
        }
        if state.member(me).is_some() {
            return Err("You are already in this team.".into());
        }
        if state.person(&proposal.by).is_none() {
            return Err("The invite is from someone who is not in the team.".into());
        }
        let signatures: Vec<teams::Signature> = self.signatures.iter().filter_map(|signature| teams::Signature::from_value(signature).ok()).collect();
        signed_by_its_maker(&state, &proposal, &signatures, records)?;
        Ok((proposal, state))
    }

    /// True when the history it carries says whoever invites took it back.
    fn says_taken_back(&self) -> bool {
        let Ok(proposal) = teams::Proposal::from_value(&self.proposal) else { return false };
        self.history.pieces().read(&self.team, &flowsta_certificates::NoRecords).is_ok_and(|record| was_taken_back(&record, &proposal.hash(), &proposal.by))
    }
}

/// Whether the signature of whoever proposes a change is with it, and holds.
/// Asked by whoever gets an invite, and before one is sent: a change and the
/// signature on it are two writes, and an invite sent between them is refused
/// where it arrives and never sent again. Any of theirs that holds will do:
/// anyone in the team can write one in their name that does not.
///
/// An invite by email can be signed by the invite's own key, which the
/// person's device made for it; every other signature counts as it does in
/// the team.
fn signed_by_its_maker(team: &teams::State, proposal: &teams::Proposal, signatures: &[teams::Signature], records: &impl flowsta_certificates::Records) -> Result<(), String> {
    let mut why = "Whoever invites has not signed the invite.".to_string();
    for signature in signatures.iter().filter(|signature| signature.signer == proposal.by) {
        match if signature.by_invite().is_some() { by_its_invite(team, proposal, signature, records) } else { team.would_take(proposal, signature) } {
            Ok(()) => return Ok(()),
            Err(not) => why = not,
        }
    }
    Err(why)
}

/// Whether the key of an invite by email signed for whoever proposes the
/// change: the person's device certified it for this change, and that
/// device is one the recovery phrase the team knows them by vouches for.
fn by_its_invite(team: &teams::State, proposal: &teams::Proposal, signature: &teams::Signature, records: &impl flowsta_certificates::Records) -> Result<(), String> {
    signature.holds_on(proposal, records)?;
    let keys = team.keys_of(&signature.signer).ok_or("The team does not know whoever invites.")?;
    let (Some(identity), Some(key)) = (flowsta_agreements::did_key(&signature.signer), signature.device_key) else { return Err("The signature does not read.".into()) };
    let text = signature.agreed_text(&proposal.team, &proposal.hash());
    let claim = flowsta_certificates::Claim { identity: &identity, signer: &key, payload: text.as_bytes(), signature: &signature.signature, certificate: signature.certificate.as_ref(), needs: flowsta_certificates::Capability::Invite, at_ms: signature.at };
    flowsta_certificates::verify_device(&claim, &keys.phrase_key, &keys.off).map_err(|why| format!("The invite's signature does not hold: {why}"))
}

/// Whether a signature by `who` that counts in the team as it stands is
/// among those written for a change. One in their name that does not count
/// is nothing: made with their identity's key alone, for one.
pub(crate) fn has_signed(team: &teams::State, proposal: &teams::Proposal, who: &str, signatures: &[(String, teams::Signature)]) -> bool {
    let hash = proposal.hash();
    signatures.iter().any(|(of, signature)| *of == hash && signature.signer == who && team.would_take(proposal, signature).is_ok())
}

/// The secrets a piece of mail hands over and who signed for them, if it
/// is that kind and whole. The signature is NOT checked here: see
/// [`handed_over_by`].
pub(crate) fn read_key_mail(value: &Value) -> Option<(Secrets, teams::Signature)> {
    if value.get("kind").and_then(Value::as_str) != Some(MAIL_KIND) {
        return None;
    }
    let secrets = Secrets {
        team: value.get("team")?.as_str()?.to_string(),
        generation: u32::try_from(value.get("generation")?.as_u64()?).ok()?,
        cause: value.get("cause")?.as_str().filter(|cause| !cause.is_empty() && cause.len() <= 200 && !cause.contains(':'))?.to_string(),
        unnamed: false,
        seed: value.get("seed")?.as_str()?.to_string(),
        key: value.get("key")?.as_str()?.to_string(),
    };
    let signed = teams::Signature::from_value(value.get("signed")?).ok()?;
    secrets.holds().then_some((secrets, signed))
}

/// Who handed these secrets over, when their signature on them holds.
/// The caller then asks the team's history whether that person is in the
/// team: a removed member's hand-over is not taken.
pub(crate) fn handed_over_by(secrets: &Secrets, signed: &teams::Signature, records: &impl flowsta_certificates::Records) -> Option<String> {
    signed.holds(&hand_over_text(secrets, &signed.signer, signed.at), records).ok().map(|_| signed.signer.clone())
}

/// What a person holds of one team, in their private data: every
/// generation of the home's secrets they were given. A new device of
/// theirs reads it from there and needs no teammate.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Held {
    pub team: String,
    /// Oldest first.
    pub generations: Vec<Secrets>,
    /// The cause of the home the team is in, as the history last read on
    /// this device. Not always the one with the highest number: see
    /// [`Secrets::cause`]. Worked out by each device and never shared: two
    /// devices that have read different histories would overwrite each other.
    #[serde(skip)]
    pub now: Option<String>,
    /// The homes this identity made itself, by their cause: it is the one
    /// that hands them to the others.
    #[serde(default)]
    pub made: Vec<String>,
    /// The same by number, from before homes were named by their cause.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mine: Vec<u32>,
    /// Who each generation made here was left in the mailbox for.
    #[serde(default)]
    pub handed: Vec<Handed>,
    /// The invites (by the hash of their change) already left in the
    /// mailbox for the person invited.
    #[serde(default)]
    pub invited: Vec<String>,
    /// Those of them this identity took back, once the person invited was told.
    #[serde(default)]
    pub closed: Vec<String>,
    /// Changes of this identity's own (by hash) that can no longer be
    /// made and that it took off its list.
    #[serde(default)]
    pub cleared: Vec<String>,
    /// When this person last said they had looked at who can be a member,
    /// where the agreement has the team look again every so often.
    #[serde(default)]
    pub looked_at: Option<u64>,
    /// What was let go of, once this person was no longer in the team: its
    /// history, and the homes whose keys are held no more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<crate::team_left::Left>,
    /// "Keep everything", said on one of this person's devices or taken
    /// back there: the word given last, for all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<crate::team_past::Keep>,
}

/// One hand-over left in the mailbox.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Handed {
    pub to: String,
    pub generation: u32,
    /// Which home, where more than one carries the number.
    #[serde(default)]
    pub cause: String,
    #[serde(default)]
    pub receipt: Option<String>,
    pub at: u64,
}

impl Held {
    /// The home to write to: the one the history says the team is in, or,
    /// before it was read, the newest.
    pub(crate) fn current(&self) -> Option<&Secrets> {
        self.now.as_ref().and_then(|now| self.generations.iter().find(|home| home.cause == *now)).or_else(|| self.generations.iter().max_by_key(|home| home.generation))
    }

    /// True for a home that was let go of when this person was no longer in
    /// the team. It is never taken in again.
    pub(crate) fn has_let_go(&self, home: &Secrets) -> bool {
        !self.keeps_all() && self.left.as_ref().is_some_and(|left| left.covers(&home.cause, home.generation))
    }

    /// True while the person's word is to keep everything of it.
    pub(crate) fn keeps_all(&self) -> bool {
        self.keep.as_ref().is_some_and(|keep| keep.on)
    }

    /// The same record, whichever home this device last read the team in.
    pub(crate) fn same_as(&self, other: &Held) -> bool {
        Held { now: None, ..self.clone() } == Held { now: None, ..other.clone() }
    }

    /// Lets go of the homes `left` covers: their keys, and what was noted
    /// of them. A newer one stays.
    pub(crate) fn let_go(&mut self, left: crate::team_left::Left) {
        let left = match self.left.take() {
            Some(before) => before.with(left),
            None => left,
        };
        // Its history stays either way; the keys too, where the person said so.
        if self.keeps_all() {
            self.left = Some(left);
            return;
        }
        let went: Vec<String> = self.generations.iter().filter(|home| left.covers(&home.cause, home.generation)).map(|home| home.cause.clone()).collect();
        self.generations.retain(|home| !left.covers(&home.cause, home.generation));
        self.made.retain(|cause| !went.contains(cause));
        self.handed.retain(|handed| !left.covers(&handed.cause, handed.generation));
        self.now.take_if(|now| went.contains(now));
        if !went.is_empty() && self.generations.is_empty() {
            *self = Held { team: std::mem::take(&mut self.team), keep: self.keep.take(), ..Default::default() };
        }
        self.left = Some(left);
    }

    /// True for a home this identity made.
    pub(crate) fn made_here(&self, home: &Secrets) -> bool {
        self.made.contains(&home.cause)
    }

    /// True once this home was left in the mailbox for `to`.
    pub(crate) fn handed_to(&self, home: &Secrets, to: &str) -> bool {
        self.handed.iter().any(|handed| handed.to == to && handed.generation == home.generation && handed.cause == home.cause)
    }

    /// Takes in what the history says of the team's homes (each with what
    /// caused it, oldest first; `lost`: the causes another change took the
    /// place of): which of those held here the team is in, and the cause of
    /// each one kept from before they were named by it. True when that
    /// changed anything.
    ///
    /// The team is in the newest home held whose change did not lose its
    /// place. A cause the history does not have is not a lost one: the
    /// change may not have arrived on this device yet, and stepping back
    /// then would write to a home somebody who is out of the team can read.
    /// Nor is a lost one left for an older one while the home that follows
    /// it has not arrived: whoever went last knows the older one. A home
    /// that is left is still read: what was written there is the team's.
    pub(crate) fn stands(&mut self, causes: &[(Option<String>, String)], lost: &[String]) -> bool {
        let before = self.clone();
        for home in self.generations.iter_mut().filter(|home| home.cause.is_empty()) {
            let Some((_, cause)) = (home.generation as usize).checked_sub(1).and_then(|at| causes.get(at)) else { continue };
            home.cause = cause.clone();
            home.unnamed = true;
            if self.mine.contains(&home.generation) {
                self.mine.retain(|made| *made != home.generation);
                self.made.push(cause.clone());
            }
            for handed in self.handed.iter_mut().filter(|handed| handed.generation == home.generation && handed.cause.is_empty()) {
                handed.cause = cause.clone();
            }
        }
        let known = |home: &Secrets| causes.iter().any(|(_, cause)| *cause == home.cause);
        let newest = |lost_ones: bool| self.generations.iter().filter(|home| lost.contains(&home.cause) == lost_ones).max_by_key(|home| (home.generation, known(home)));
        let now = match (newest(false), newest(true)) {
            // The home that follows is the last the history names, and is
            // not here: the one being written to goes on.
            (Some(stands), Some(left)) if left.generation > stands.generation && known(stands) && causes.last().is_some_and(|(_, last)| *last != stands.cause) => Some(left),
            (Some(stands), _) => Some(stands),
            (None, left) => left,
        };
        self.now = now.map(|home| home.cause.clone()).or(before.now.clone());
        *self != before
    }

    /// [`Held::stands`], by what was read here. A home none of whose own
    /// records is here yet is not left for an older one: what says its
    /// change stands may be in it. It stays so a day at most, since each
    /// member's Vault writes where the history stands into the home it is in.
    fn placed(&mut self, pieces: &Pieces, record: &teams::Record, homes: &[(Option<String>, String)]) -> bool {
        let last = homes.last().and_then(|(_, cause)| self.generations.iter().find(|home| home.cause == *cause)).filter(|home| !pieces.unread.contains(&home.cause)).map_or(0, |home| home.generation);
        let may_go: Vec<&str> = self.generations.iter().filter(|home| !pieces.unread.contains(&home.cause) || home.generation <= last).map(|home| home.cause.as_str()).collect();
        let lost = pieces.lost(record, may_go);
        self.stands(homes, &lost)
    }

    /// The home in use, when it is the last one the history read here
    /// names: only then is its key handed over. By a history that has not
    /// all arrived, or that went another way, the people in the team
    /// include whoever that home was made to keep out.
    pub(crate) fn to_hand_over(&self, homes: &[(Option<String>, String)]) -> Option<&Secrets> {
        self.current().filter(|home| homes.last().is_some_and(|(_, cause)| *cause == home.cause))
    }

    /// The home to write to by what was read just now, for whoever asks
    /// before this device's first round said which it is.
    pub(crate) fn current_by(&self, pieces: &Pieces, record: &teams::Record) -> Option<Secrets> {
        if self.now.is_some() {
            return self.current().cloned();
        }
        let mut read = self.clone();
        read.placed(pieces, record, &pieces.makers_and_causes(record, &flowsta_certificates::NoRecords));
        read.current().cloned()
    }

    /// This, with the homes that are kept already and are not in it.
    pub(crate) fn beside(&self, have: &Held) -> Held {
        let mut all = self.clone();
        // First: it decides whether what was let go of stays away.
        all.keep = crate::team_past::Keep::last(self.keep.as_ref(), have.keep.as_ref(), crate::agreements::now_ms());
        for home in &have.generations {
            all.take(home.clone());
        }
        all.made.extend(have.made.iter().filter(|cause| !self.made.contains(cause) && all.generations.iter().any(|home| home.cause == **cause)).cloned());
        // Let go of on another device meanwhile, or here: no key of it is written back.
        if let Some(left) = &have.left {
            all.let_go(left.clone());
        } else if let Some(left) = self.left.clone() {
            all.let_go(left);
        }
        all
    }

    /// Takes secrets in. True when they were not held already. Secrets for
    /// a home already held never replace it: the first word stands,
    /// so mail arriving later cannot point a member at another network.
    /// Nor is one network held as two homes.
    pub(crate) fn take(&mut self, secrets: Secrets) -> bool {
        let held = |home: &Secrets| home.seed == secrets.seed || (home.generation == secrets.generation && (home.cause == secrets.cause || home.cause.is_empty()));
        if secrets.team != self.team || !secrets.holds() || self.has_let_go(&secrets) || self.generations.iter().any(held) {
            return false;
        }
        self.generations.push(secrets);
        self.generations.sort_by_key(|s| s.generation);
        true
    }
}

/// One thing a home holds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    /// The founding agreement.
    Founding(Value),
    /// A signed record on the founding agreement (made, sign).
    FoundingSigned(Value),
    /// A change someone proposes.
    Proposal(teams::Proposal),
    /// A signature on a proposal, by its hash.
    Signature { proposal: String, signature: teams::Signature },
    /// A change placed in the history.
    Entry(teams::Entry),
    /// A change that held and lost its place to another, taken along from
    /// the home before. Never read as part of the history: a device that
    /// has only some of a home yet could take it for the one that stands.
    /// It says only where the history was when somebody made something
    /// in an app ([`could_in`]).
    Aside(teams::Entry),
    /// A member's device saying where the history stands.
    Head(teams::Head),
    /// Left in the old home when the team moves: the next generation's
    /// secrets. Sealed with the NEW key, so only who was given it reads it.
    Moved(Secrets),
    /// The proof of when a placed change, or a member's note on where the
    /// history stands, existed: a time from the network's nodes, which a
    /// wait or a date is read from (`node_time`).
    Timed(crate::node_time::Timed),
    /// One of the team's secrets as someone set it, its value sealed to
    /// each identity that may use it (`team_secrets`).
    Secret(Value),
    /// A secret's value handed on to someone given its power later.
    SecretShared(Value),
    /// The record of one use of a secret.
    SecretUsed(Value),
    /// What a person says they think of a proposed change: beside the
    /// history, in nobody's count.
    Signal(teams::Signal),
}

/// What a note on where the history stands is called when its time is
/// asked for: what its signer signed, with the signature. Nobody but the
/// signer can know this before the note exists, so a time for it cannot
/// be got in advance by someone who guesses what the note will say.
pub(crate) fn head_about(head: &teams::Head) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(teams::head_text(&head.team, head.number, &head.head, &head.signed.signer, head.signed.at).as_bytes());
    hash.update([0u8]);
    hash.update(&head.signed.signature);
    format!("head:{}", hex::encode(hash.finalize()))
}

/// True for a change that does nothing until the network's nodes give it
/// a time: the end of a wait, or a stage whose date is said to have come.
/// What the time of a change that needs one is about: its proposal. So
/// the time is got before the change is placed, nothing is placed and
/// left waiting, and a change placed again keeps its time.
pub(crate) fn proposal_about(proposal: &str) -> String {
    format!("proposal:{proposal}")
}

///
/// So does a change the agreement says is shown to the team first, while
/// not every person in the team has signed it (`agreed` are those who
/// have): it is made once it has been shown for its days.
fn needs_time(state: &teams::State, proposal: &teams::Proposal, agreed: &[String]) -> bool {
    match &proposal.act {
        // The end of a role's time rests on the network's time too. This
        // Vault writes none and looks for no time for one: no agreement it
        // writes has a role end by itself.
        // A person's own joining through a link: the link's time and the
        // joining's own are read from the network's time for it.
        teams::Act::ReplaceFinish { .. } | teams::Act::EndTerm { .. } | teams::Act::EndMember { .. } | teams::Act::Ended { .. } | teams::Act::Join { .. } => true,
        teams::Act::Happened { event, .. } => state.rules.later.iter().any(|stage| stage.id == *event && matches!(stage.when, teams::When::From(_))),
        // A leaving on notice rests on the time the notice was given.
        teams::Act::Leave if leaves_on_notice(state, proposal, agreed) => true,
        // So does giving up a role that carries notice.
        teams::Act::TakeRole { member, role } if gives_up_on_notice(state, proposal, member, role, agreed) => true,
        act => matches!(state.showing(act, &proposal.hash(), agreed), teams::Showing::Wait { .. }) || tie_signed(state, proposal, agreed),
    }
}

/// True for a person's leaving that waits on the notice they gave: the
/// agreement asks it of them, and the people who could remove them have
/// not signed their leaving.
fn leaves_on_notice(state: &teams::State, proposal: &teams::Proposal, agreed: &[String]) -> bool {
    state.people() > 1 && state.owes_notice(&proposal.by).is_some() && !removers_signed(state, &proposal.by, agreed)
}

/// True when the people who could remove this person have signed. Of a
/// pair who can remove someone, neither removes the other, so nobody's
/// signature stands in for the notice of one of them.
fn removers_signed(state: &teams::State, member: &str, agreed: &[String]) -> bool {
    let progress = state.progress(&teams::Act::Remove { member: member.to_string() }, agreed);
    progress.needed > 0 && progress.complete()
}

/// True once this person's notice has stood for its days and can still
/// be used, by the times known here.
fn notice_due(state: &teams::State, known: &BTreeMap<String, u64>, by: &str, now: u64) -> bool {
    state.notice_of(by).and_then(|(since, days)| Some(known.get(since)?.saturating_add(u64::from(days) * DAY_MS))).is_some_and(|from| from <= now && now <= from.saturating_add(teams::NOTICE_KEEPS_DAYS * DAY_MS))
}

/// True for a person giving up a role of their own that carries notice
/// before leaving, where the people who could remove them have not
/// signed it: it waits on the notice they gave, as a leaving does.
fn gives_up_on_notice(state: &teams::State, proposal: &teams::Proposal, member: &str, role: &str, agreed: &[String]) -> bool {
    member == proposal.by && state.rules.leave_notice.as_ref().is_some_and(|notice| notice.roles.iter().any(|listed| listed == role)) && leaves_on_notice(state, proposal, agreed)
}

/// True where giving this role would bring this member under notice
/// before leaving: it then takes their own signature too.
fn brings_notice(state: &teams::State, member: &str, role: &str) -> bool {
    let (Some(notice), Some(target)) = (state.rules.leave_notice.as_ref(), state.member(member)) else { return false };
    match notice.roles.is_empty() {
        true => target.kind == teams::Kind::ByLink,
        false => matches!(target.kind, teams::Kind::Person | teams::Kind::ByLink) && notice.roles.iter().any(|listed| listed == role) && !target.roles.iter().any(|held| notice.roles.contains(held)),
    }
}

/// True for a change that stands at a tie and carries the signature of
/// the person the agreement names to settle one: it is made once it has
/// been shown for the agreement's days, read from the network's time.
fn tie_signed(state: &teams::State, proposal: &teams::Proposal, agreed: &[String]) -> bool {
    state.rules.tie_breaker.as_ref().is_some_and(|tie| agreed.contains(&tie.who)) && state.at_a_tie(&proposal.act, agreed)
}

/// True when a change has every signature the team's rules count for it.
/// A person's own joining through a link is counted by nobody: it takes
/// their own signature, and the link's inside it.
fn has_its_number(state: &teams::State, proposal: &teams::Proposal, agreed: &[String]) -> bool {
    match &proposal.act {
        teams::Act::Join { .. } => agreed.contains(&proposal.by),
        // A role that brings notice before leaving waits for whoever gets it.
        teams::Act::GiveRole { member, role, .. } if brings_notice(state, member, role) && !agreed.contains(member) => false,
        // Giving up a role of one's own is counted by nobody.
        teams::Act::TakeRole { member, .. } if *member == proposal.by => agreed.contains(member),
        act => state.progress(act, agreed).complete() || tie_signed(state, proposal, agreed),
    }
}

/// For a change that waits to have been shown to the team: when it can be
/// made from, once the time its showing began is known.
fn shown_from(state: &teams::State, known: &BTreeMap<String, u64>, proposal: &teams::Proposal, agreed: &[String]) -> Option<u64> {
    let teams::Showing::Wait { since, days } = state.showing(&proposal.act, &proposal.hash(), agreed) else { return None };
    Some(known.get(&since)?.saturating_add(u64::from(days) * DAY_MS))
}

pub(crate) fn head_value(head: &teams::Head) -> Value {
    json!({ "team": head.team, "number": head.number, "head": head.head, "signed": head.signed.to_value() })
}

fn head_of(value: &Value) -> Option<teams::Head> {
    Some(teams::Head {
        team: value.get("team")?.as_str()?.to_string(),
        number: value.get("number")?.as_u64()?,
        head: value.get("head")?.as_str()?.to_string(),
        signed: teams::Signature::from_value(value.get("signed")?).ok()?,
    })
}

impl Piece {
    fn to_value(&self, generation: u32) -> Value {
        let (kind, body) = match self {
            Piece::Founding(document) => ("founding", document.clone()),
            Piece::FoundingSigned(record) => ("founding-signed", record.clone()),
            Piece::Proposal(proposal) => ("proposal", proposal.to_value()),
            Piece::Signature { proposal, signature } => ("signature", json!({ "proposal": proposal, "signature": signature.to_value() })),
            Piece::Entry(entry) => ("entry", entry.to_value()),
            Piece::Aside(entry) => ("aside", entry.to_value()),
            Piece::Head(head) => ("head", head_value(head)),
            Piece::Moved(next) => ("moved", serde_json::to_value(next).unwrap_or(Value::Null)),
            Piece::Timed(timed) => ("timed", serde_json::to_value(timed).unwrap_or(Value::Null)),
            Piece::Secret(secret) => ("secret", secret.clone()),
            Piece::SecretShared(shared) => ("secret-shared", shared.clone()),
            Piece::SecretUsed(used) => ("secret-used", used.clone()),
            Piece::Signal(signal) => ("signal", signal.to_value()),
        };
        json!({ "home": PIECE_FORMAT, "generation": generation, "piece": kind, "body": body })
    }

    /// A piece read back. `None` for anything that is not one: a kind a
    /// later Vault writes, or a body that does not read.
    fn from_value(value: &Value) -> Option<Piece> {
        if value.get("home").and_then(Value::as_str) != Some(PIECE_FORMAT) {
            return None;
        }
        let body = value.get("body")?;
        Some(match value.get("piece")?.as_str()? {
            "founding" => Piece::Founding(body.clone()),
            "founding-signed" => Piece::FoundingSigned(body.clone()),
            "proposal" => Piece::Proposal(teams::Proposal::from_value(body).ok()?),
            "signature" => Piece::Signature { proposal: body.get("proposal")?.as_str()?.to_string(), signature: teams::Signature::from_value(body.get("signature")?).ok()? },
            "entry" => Piece::Entry(teams::Entry::from_value(body).ok()?),
            "aside" => Piece::Aside(teams::Entry::from_value(body).ok()?),
            "head" => Piece::Head(head_of(body)?),
            "moved" => {
                let next: Secrets = serde_json::from_value(body.clone()).ok()?;
                next.holds().then_some(Piece::Moved(next))?
            }
            "timed" => Piece::Timed(serde_json::from_value(body.clone()).ok()?),
            "secret" => Piece::Secret(body.clone()),
            "secret-shared" => Piece::SecretShared(body.clone()),
            "secret-used" => Piece::SecretUsed(body.clone()),
            "signal" => Piece::Signal(teams::Signal::from_value(body).ok()?),
            _ => return None,
        })
    }

    /// Seals a piece with the key of the generation it is written in.
    /// Gives (cipher, nonce) as the private-data cell stores them.
    pub(crate) fn seal(&self, with: &Secrets) -> Result<(Vec<u8>, [u8; NONCE_BYTES]), String> {
        let key = with.key_bytes().ok_or("This team's key does not read.")?;
        let plain = self.to_value(with.generation).to_string().into_bytes();
        let mut nonce = [0u8; NONCE_BYTES];
        sodoken::random::randombytes_buf(&mut nonce).map_err(|e| e.to_string())?;
        let mut cipher = vec![0u8; plain.len() + MAC_BYTES];
        sodoken::secretbox::xsalsa_easy(&mut cipher, &nonce, &plain, &key).map_err(|e| e.to_string())?;
        Ok((cipher, nonce))
    }

    /// Opens a record of a home with the key of one generation. `None`
    /// when the key does not open it or it is not a piece: a record
    /// written by someone without the key is not told from noise.
    pub(crate) fn open(cipher: &[u8], nonce: &[u8; NONCE_BYTES], with: &Secrets) -> Option<Piece> {
        let key = with.key_bytes()?;
        if cipher.len() < MAC_BYTES {
            return None;
        }
        let mut plain = vec![0u8; cipher.len() - MAC_BYTES];
        sodoken::secretbox::xsalsa_open_easy(&mut plain, cipher, nonce, &key).ok()?;
        Piece::from_value(&serde_json::from_slice(&plain).ok()?)
    }
}

/// Everything read out of a home, before the library places it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pieces {
    pub founding: Option<Value>,
    pub founding_signed: Vec<Value>,
    pub proposals: Vec<teams::Proposal>,
    /// (proposal hash, signature).
    pub signatures: Vec<(String, teams::Signature)>,
    pub entries: Vec<teams::Entry>,
    /// Changes that lost their place in an earlier home ([`Piece::Aside`]).
    pub aside: Vec<teams::Entry>,
    pub heads: Vec<teams::Head>,
    pub moved: Vec<Secrets>,
    pub timed: Vec<crate::node_time::Timed>,
    /// The team's secrets as written, the values handed on, and the uses
    /// on record: read by `team_secrets`, which checks each.
    pub secrets: Vec<Value>,
    pub secrets_shared: Vec<Value>,
    pub secrets_used: Vec<Value>,
    /// What people said they think of proposed changes, as written: the
    /// library reads which of them stand ([`teams::signals`]).
    pub signals: Vec<teams::Signal>,
    /// The nodes whose word on a time this Vault counts. Without it no
    /// time is read, and a change that needs one waits.
    pub holders: Option<crate::node_time::Holders>,
    /// The homes, by their cause, of which nothing is here yet.
    pub unread: Vec<String>,
    /// True when a home that runs here did not answer: what is here may
    /// not be all there is, so nothing is done for good on it.
    pub missed: bool,
}

impl Pieces {
    /// Gathers pieces in any order. The same piece held twice (two devices
    /// wrote it, or it arrived twice) is one.
    pub(crate) fn gather(pieces: impl IntoIterator<Item = Piece>) -> Pieces {
        let mut out = Pieces::default();
        // Signals have no bound on how many are written: seen by a set,
        // never by a walk of the list for each one.
        let mut signals_seen: std::collections::HashSet<(String, String, Vec<u8>)> = std::collections::HashSet::new();
        for piece in pieces {
            match piece {
                // The team is the hash of its founding agreement: a second
                // document in the home is not this team's and is left out
                // by `read`, which checks the hash against the secrets'.
                Piece::Founding(document) => {
                    if out.founding.is_none() {
                        out.founding = Some(document);
                    }
                }
                Piece::FoundingSigned(record) => {
                    if !out.founding_signed.contains(&record) {
                        out.founding_signed.push(record);
                    }
                }
                Piece::Proposal(proposal) => {
                    if !out.proposals.contains(&proposal) {
                        out.proposals.push(proposal);
                    }
                }
                Piece::Signature { proposal, signature } => {
                    if !out.signatures.iter().any(|(p, s)| *p == proposal && *s == signature) {
                        out.signatures.push((proposal, signature));
                    }
                }
                Piece::Entry(entry) => {
                    if !out.entries.contains(&entry) {
                        out.entries.push(entry);
                    }
                }
                Piece::Aside(entry) => {
                    if !out.aside.contains(&entry) {
                        out.aside.push(entry);
                    }
                }
                Piece::Head(head) => {
                    if !out.heads.contains(&head) {
                        out.heads.push(head);
                    }
                }
                Piece::Moved(next) => {
                    if !out.moved.contains(&next) {
                        out.moved.push(next);
                    }
                }
                Piece::Timed(timed) => {
                    // No cap here: one that junk could fill would shut out
                    // every real proof. What is read is bounded where it
                    // is read ([`Pieces::words`]).
                    out.timed.push(timed);
                }
                // No cap here, as for times: one that junk could fill
                // would shut out what is real. `team_secrets` bounds what it reads.
                Piece::Secret(secret) => {
                    if !out.secrets.contains(&secret) {
                        out.secrets.push(secret);
                    }
                }
                Piece::SecretShared(shared) => {
                    if !out.secrets_shared.contains(&shared) {
                        out.secrets_shared.push(shared);
                    }
                }
                Piece::SecretUsed(used) => {
                    if !out.secrets_used.contains(&used) {
                        out.secrets_used.push(used);
                    }
                }
                Piece::Signal(signal) => {
                    if signals_seen.insert((signal.proposal.clone(), signal.signed.signer.clone(), signal.signed.signature.clone())) {
                        out.signals.push(signal);
                    }
                }
            }
        }
        out
    }

    /// The times the nodes give, by what each is about: every proof in the
    /// home for the same thing counts together, each node once.
    pub(crate) fn times(&self) -> BTreeMap<String, crate::node_time::Times> {
        let Some(holders) = &self.holders else { return BTreeMap::new() };
        let words = self.words(holders);
        words.into_iter().filter_map(|(about, words)| crate::node_time::agreed(&words, holders).map(|times| (about.to_string(), times))).collect()
    }

    /// The nodes' words in the home, by what each is about. Only proofs
    /// about a change or a note that is in the home are read: anything
    /// else in there times nothing and costs nothing.
    pub(crate) fn words(&self, holders: &crate::node_time::Holders) -> BTreeMap<String, Vec<([u8; 32], u64)>> {
        if self.timed.is_empty() {
            return BTreeMap::new();
        }
        let about: std::collections::BTreeSet<String> = self
            .entries
            .iter()
            .map(teams::Entry::hash)
            .chain(self.heads.iter().map(head_about))
            .chain(self.proposals.iter().map(|proposal| proposal_about(&proposal.hash())))
            .chain(self.entries.iter().map(|entry| proposal_about(&entry.proposal.hash())))
            .collect();
        // Of each node, its earliest word and its latest: all a time is
        // read from, and a bound no number of proofs can pass.
        let mut ends: BTreeMap<(&str, [u8; 32]), (u64, u64)> = BTreeMap::new();
        for timed in self.timed.iter().filter(|timed| about.contains(&timed.about)) {
            for (node, at) in timed.words(holders) {
                let have = ends.entry((timed.about.as_str(), node)).or_insert((at, at));
                *have = (have.0.min(at), have.1.max(at));
            }
        }
        let mut words: BTreeMap<String, Vec<([u8; 32], u64)>> = BTreeMap::new();
        for ((about, node), (first, last)) in ends {
            let of = words.entry(about.to_string()).or_default();
            of.push((node, first));
            if last != first {
                of.push((node, last));
            }
        }
        words
    }

    /// The proofs worth passing on for the things `wanted` names: for each
    /// thing and node, one proof that holds the node's earliest word and
    /// one that holds its latest. Read with the same list, they give the
    /// same times as everything in the home.
    pub(crate) fn telling(&self, wanted: &dyn Fn(&str) -> bool) -> Vec<crate::node_time::Timed> {
        let Some(holders) = &self.holders else { return Vec::new() };
        let mut ends: BTreeMap<(&str, [u8; 32]), ((u64, usize), (u64, usize))> = BTreeMap::new();
        for (index, timed) in self.timed.iter().enumerate().filter(|(_, timed)| wanted(&timed.about)) {
            for (node, at) in timed.words(holders) {
                let have = ends.entry((timed.about.as_str(), node)).or_insert(((at, index), (at, index)));
                if at < have.0.0 {
                    have.0 = (at, index);
                }
                if at > have.1.0 {
                    have.1 = (at, index);
                }
            }
        }
        let keep: std::collections::BTreeSet<usize> = ends.values().flat_map(|(first, last)| [first.1, last.1]).collect();
        keep.into_iter().map(|index| self.timed[index].clone()).collect()
    }

    /// True when a note on where the history stands names a point at or
    /// after the change `hash` (placed as number `number`) in the same
    /// history: whoever wrote it had seen that change.
    fn follows(&self, chain: &Chain, head: &teams::Head, hash: &str, number: u64) -> bool {
        let (mut at, mut n) = (head.head.as_str(), head.number);
        while n > number {
            let Some((previous, placed)) = chain.get(at) else { return false };
            if *placed != n {
                return false;
            }
            at = previous;
            n -= 1;
        }
        n == number && at == hash
    }

    /// Every placed change by its hash: the point before it and its number.
    fn chain(&self) -> Chain {
        self.entries.iter().map(|entry| (entry.hash(), (entry.previous.clone(), entry.number))).collect()
    }

    /// When the wait to replace an owner began, for the change that began
    /// it, with the team as it stood then.
    ///
    /// Not before the nodes held that change, and not before another
    /// person in the team had seen it: the later of the nodes' time on the
    /// change and the nodes' time on the first note, by someone other than
    /// the two people concerned, that follows it. So a wait cannot run out
    /// before anyone else knew of it. In a team of only those two there is
    /// nobody else, and the note is the owner's own: the wait counts from
    /// when their own Vault had seen it, and never starts while it has not.
    fn began(&self, chain: &Chain, start: &teams::Entry, state: &teams::State, times: &BTreeMap<String, crate::node_time::Times>, records: &impl flowsta_certificates::Records) -> Option<u64> {
        // A change shown to the team is timed the same way: its days count
        // from when the Vault of someone other than whoever showed it had
        // seen it, so nobody runs a showing down alone.
        let owner = match &start.proposal.act {
            teams::Act::ReplaceStart { who, .. } => Some(who.as_str()),
            teams::Act::Open { .. } => None,
            _ => return None,
        };
        let hash = start.hash();
        let held = times.get(&hash)?.from;
        let others: Vec<&str> = state.members.iter().filter(|member| member.kind == teams::Kind::Person && member.did != start.proposal.by && Some(member.did.as_str()) != owner).map(|member| member.did.as_str()).collect();
        // With nobody else in the team, the owner it is about is the one
        // who must have seen it: their own Vault's note. A showing in a
        // team of one holds nothing: that person has signed.
        let others = match (others.is_empty(), owner) {
            (false, _) => others,
            (true, Some(owner)) => vec![owner],
            (true, None) => return Some(held),
        };
        let seen = self
            .heads
            .iter()
            .filter(|head| head.team == state.team && others.contains(&head.signed.signer.as_str()) && self.follows(chain, head, &hash, start.number))
            .filter(|head| state.counts(&head.signed, &head.text(), records).is_ok())
            .filter_map(|head| times.get(&head_about(head)).map(|times| times.from))
            .min()?;
        Some(held.max(seen))
    }

    /// When a count of days that starts at this change began: someone
    /// saying they will leave, or the change that took the team below the
    /// number of people its agreement asks for.
    ///
    /// Not before the nodes held the change as it stands in the history,
    /// and not before the Vaults of two different people in the team had
    /// seen it: the later of the nodes' time on the change and the second
    /// earliest of each person's first note that follows it. Whoever made
    /// the change can write a note of their own, so this asks for at
    /// least one person besides them, whoever proposed or placed it; and
    /// nobody has a change timed alone and uses that time later. Where
    /// one person is left, it is their own first note: someone who left
    /// cannot have had the change timed ahead and bring the days forward.
    /// Only with nobody left does the nodes' time on it stand alone.
    ///
    /// Known limits, as for a wait ([`Pieces::began`]): two people acting
    /// together can start the days with nobody else having seen it, and a
    /// note's time released late can move a start earlier. The people are
    /// those in the team once the change is made, so someone it adds, or
    /// a second identity of one human, counts as another person. Where
    /// the only other person never opens their Vault again, the days
    /// never start.
    fn since(&self, chain: &Chain, start: &teams::Entry, state: &teams::State, times: &BTreeMap<String, crate::node_time::Times>, records: &impl flowsta_certificates::Records) -> Option<u64> {
        let hash = start.hash();
        let held = times.get(&hash)?.from;
        let people: Vec<&str> = state.members.iter().filter(|member| member.kind == teams::Kind::Person).map(|member| member.did.as_str()).collect();
        // As many people's notes as there are people, up to two.
        let wanted = people.len().min(2);
        if wanted == 0 {
            return Some(held);
        }
        let mut firsts: Vec<u64> = people
            .iter()
            .filter_map(|person| {
                self.heads
                    .iter()
                    .filter(|head| head.team == state.team && head.signed.signer == *person && self.follows(chain, head, &hash, start.number))
                    .filter(|head| state.counts(&head.signed, &head.text(), records).is_ok())
                    .filter_map(|head| times.get(&head_about(head)).map(|times| times.from))
                    .min()
            })
            .collect();
        firsts.sort_unstable();
        Some(held.max(*firsts.get(wanted - 1)?))
    }

    /// The team's history as the library reads it: who is in the team now,
    /// what was applied and what was set aside. `team` is the team these
    /// secrets are for; a home whose founding agreement is another one is
    /// refused.
    pub(crate) fn read(&self, team: &str, records: &impl flowsta_certificates::Records) -> Result<teams::Record, String> {
        self.read_timed(team, records).map(|(record, _)| record)
    }

    /// The history, and the time each change that asks for one is given:
    /// for the change that begins a wait, when the wait began
    /// ([`Pieces::began`]); for any other, the time enough nodes held it
    /// by. Every time comes from the proofs in the home, so two Vaults
    /// holding the same home read the same history, online or not; a
    /// change whose time is not known yet waits, and is read again when it
    /// is.
    pub(crate) fn read_timed(&self, team: &str, records: &impl flowsta_certificates::Records) -> Result<(teams::Record, BTreeMap<String, u64>), String> {
        let document = self.founding.as_ref().ok_or("This team's founding agreement has not arrived yet.")?;
        let times = self.times();
        let starts: Vec<String> = self.entries.iter().filter(|entry| matches!(entry.proposal.act, teams::Act::ReplaceStart { .. } | teams::Act::Open { .. } | teams::Act::Notice { .. })).map(teams::Entry::hash).collect();
        let mut began: BTreeMap<String, u64> = BTreeMap::new();
        let chain = self.chain();
        // A change other than the start of a wait has the time of its proposal.
        let proposals: BTreeMap<String, String> = self.entries.iter().map(|entry| (entry.hash(), proposal_about(&entry.proposal.hash()))).collect();
        let mut passes = 0;
        let record = loop {
            let sealed = |hash: &str| if hash.starts_with("since:") || starts.iter().any(|start| start == hash) { began.get(hash).copied() } else { proposals.get(hash).and_then(|about| times.get(about)).map(|times| times.by) };
            let record = teams::read(document, &self.founding_signed, &self.entries, &self.heads, records, &sealed)?;
            // Nothing to find where no wait, showing or notice is in the
            // history and the team is not below its number of people.
            let says_too_few = |entry: &teams::Entry| matches!(&entry.proposal.act, teams::Act::Ended { rule, .. } if rule == teams::TEAM_ENDS_BELOW);
            if times.is_empty() || (starts.is_empty() && record.state.below_since.is_none() && !self.entries.iter().any(says_too_few)) {
                break record;
            }
            // When each wait in this history began is read with the team as
            // it stood at that point, so who joins or leaves afterwards
            // changes nothing about a wait that is over. A wait found now
            // may let the change that ends it in: read again until nothing
            // new is found.
            let mut found: BTreeMap<String, u64> = BTreeMap::new();
            let mut state = teams::found(document, &self.founding_signed, records)?;
            for applied in &record.applied {
                let Ok(next) = teams::apply(&state, &applied.entry, records, &sealed) else { break };
                state = next;
                let at = match applied.entry.proposal.act {
                    teams::Act::Notice { .. } => self.since(&chain, &applied.entry, &state, &times, records),
                    _ => self.began(&chain, &applied.entry, &state, &times, records),
                };
                if let Some(at) = at {
                    found.insert(applied.hash.clone(), at);
                }
                // The change that took the team below its number: the days
                // count from it, under a name of their own.
                if state.below_since.as_deref() == Some(applied.hash.as_str()) {
                    if let Some(at) = self.since(&chain, &applied.entry, &state, &times, records) {
                        found.insert(teams::since_key(&applied.hash), at);
                    }
                }
            }
            passes += 1;
            if found == began || passes > starts.len() + 2 {
                break record;
            }
            began = found;
        };
        if record.state.team != team {
            return Err("This home holds another team's founding agreement.".into());
        }
        // By a placed change's hash, and by what a proposal's time is about.
        let mut known = began;
        known.extend(proposals.iter().filter(|(hash, _)| !starts.contains(hash)).filter_map(|(hash, about)| times.get(about).map(|times| (hash.clone(), times.by))));
        known.extend(times.iter().filter(|(about, _)| about.starts_with("proposal:")).map(|(about, times)| (about.clone(), times.by)));
        Ok((record, known))
    }

    /// The changes proposed and not yet in the history, each with the
    /// signatures gathered for it so far.
    pub(crate) fn waiting(&self, record: &teams::Record) -> Vec<(teams::Proposal, Vec<teams::Signature>)> {
        // Not one that is in the history, nor one that held and lost its
        // place to another change (that is the person's to make again, or
        // [`timed_waiting`]'s). An entry that carries a proposal and does
        // not hold takes nothing out of here: anyone could write one.
        // Nor one its proposer took back: it can never be made.
        let placed: Vec<String> = record.applied.iter().map(|applied| applied.entry.proposal.hash()).chain(record.set_aside.iter().filter(|aside| aside.went_first.is_some()).map(|aside| aside.entry.proposal.hash())).collect();
        self.proposals
            .iter()
            .filter(|proposal| {
                let hash = proposal.hash();
                !placed.contains(&hash) && !was_taken_back(record, &hash, &proposal.by)
            })
            .map(|proposal| {
                let hash = proposal.hash();
                (proposal.clone(), self.signatures.iter().filter(|(of, _)| *of == hash).map(|(_, signature)| signature.clone()).collect())
            })
            .collect()
    }
}

/// True when someone who was in the team before a change is not in it
/// after: the home then moves to a new seed and key. Read from who is in
/// the team and not from the kind of change, since more than a removal and
/// a leaving end someone's place: a new version or a later step without
/// the role of whoever came in through a link, and a person's AI going
/// with a role of theirs.
fn someone_went(before: &teams::State, after: &teams::State) -> bool {
    before.members.iter().any(|member| after.member(&member.did).is_none())
}

/// Who makes the home that follows a change someone went with: whoever
/// proposed the change, when they are still a person in the team who can
/// act, and otherwise the person who can whose identity sorts first. Not
/// whoever placed it: two people may each place the same change, and which
/// copy a Vault reads first would then decide who the maker is. Someone
/// marked away or suspended is chosen only where there is nobody else.
fn maker_after(state: &teams::State, by: &str) -> Option<String> {
    let acts = |member: &&teams::Member| member.kind == teams::Kind::Person && member.away.is_none() && !state.is_suspended(&member.did);
    if state.member(by).filter(acts).is_some() {
        return Some(by.to_string());
    }
    let first = |can: &dyn Fn(&&teams::Member) -> bool| state.members.iter().filter(can).map(|member| member.did.clone()).min();
    first(&acts).or_else(|| first(&|member| member.kind == teams::Kind::Person))
}

impl Pieces {
    /// Who makes each generation of the home, oldest first: the first is
    /// made by whoever made the founding agreement; one more follows each
    /// change after which someone is no longer in the team ([`maker_after`]).
    /// One rule every member's Vault works out alike from the history, so
    /// two people never make two homes for one team, and nobody who has
    /// been removed can hand the others a home of their own.
    #[cfg(test)]
    pub(crate) fn makers(&self, record: &teams::Record, records: &impl flowsta_certificates::Records) -> Vec<Option<String>> {
        self.makers_and_causes(record, records).into_iter().map(|(maker, _)| maker).collect()
    }

    /// The same, each with what caused that generation: the team's id for
    /// the first, then the hash of the change someone went with.
    pub(crate) fn makers_and_causes(&self, record: &teams::Record, records: &impl flowsta_certificates::Records) -> Vec<(Option<String>, String)> {
        // Read with the times the history was read with: a change that
        // rests on its time (someone joining with the team's link, the end
        // of a wait, a day that came) applies here as it did there, so a
        // leaving that follows one still moves the home.
        let known = self.read_timed(&record.state.team, records).map(|(_, known)| known).unwrap_or_default();
        self.homes(record, &known, records)
    }

    /// Which of these causes lost their place: the history has another
    /// change where that one, or one it follows, would stand. One that is
    /// not among the pieces here says nothing, and is not among them.
    pub(crate) fn lost<'a>(&self, record: &teams::Record, causes: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let all: BTreeMap<String, &teams::Entry> = self.entries.iter().map(|entry| (entry.hash(), entry)).collect();
        let stands: BTreeMap<u64, &str> = record.applied.iter().map(|applied| (applied.entry.number, applied.hash.as_str())).collect();
        let lost = |cause: &str| {
            let mut at = cause.to_string();
            // No further than there are entries: a chain that turns on itself ends.
            for _ in 0..=all.len() {
                let Some(entry) = all.get(&at) else { return false };
                if let Some(there) = stands.get(&entry.number) {
                    return *there != at;
                }
                at = entry.previous.clone();
            }
            false
        };
        causes.into_iter().filter(|cause| lost(cause)).map(str::to_string).collect()
    }

    /// These pieces with a history someone sent: its changes, notes and
    /// times beside what is held. It counts only as far as it reads.
    pub(crate) fn with(&self, history: &History) -> Pieces {
        fn add<T: PartialEq>(to: &mut Vec<T>, more: Vec<T>) {
            for one in more {
                if !to.contains(&one) {
                    to.push(one);
                }
            }
        }
        let (mut all, more) = (self.clone(), history.pieces());
        add(&mut all.entries, more.entries);
        add(&mut all.heads, more.heads);
        add(&mut all.timed, more.timed);
        all
    }

    /// The changes that held and lost their place to another, each with
    /// those made after it: the history as it stood for somebody for a
    /// while. What they made in an app then names one of these
    /// ([`could_in`]). Those an earlier home took along are among them.
    /// Only changes that hold where they stand, and so many at most, in all
    /// and of one person, counting those that are `there` already: gives
    /// the ones that still have to go.
    pub(crate) fn beside(&self, record: &teams::Record, known: &BTreeMap<String, u64>, there: &[teams::Entry], records: &impl flowsta_certificates::Records) -> Vec<teams::Entry> {
        let line: std::collections::BTreeSet<&str> = record.applied.iter().map(|applied| applied.hash.as_str()).collect();
        // (hash, change, whether it may stand beside the line by itself)
        let mut all: Vec<(String, &teams::Entry, bool)> = record.set_aside.iter().map(|aside| (aside.hash.clone(), &aside.entry, aside.went_first.is_some())).collect();
        all.extend(self.aside.iter().map(|entry| (entry.hash(), entry, true)).filter(|(hash, _, _)| !line.contains(hash.as_str())));
        if !all.iter().any(|(_, _, beside)| *beside) {
            return Vec::new();
        }
        let Some(mut state) = self.founding.as_ref().and_then(|document| teams::found(document, &self.founding_signed, records).ok()) else { return Vec::new() };
        let sealed = |hash: &str| known.get(hash).copied();
        // By its hash: the same change placed again by somebody else is the same one.
        let is_there: std::collections::BTreeSet<String> = there.iter().map(teams::Entry::hash).collect();
        let mut of: BTreeMap<&str, usize> = BTreeMap::new();
        for entry in there {
            *of.entry(&entry.proposal.by).or_default() += 1;
        }
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        let mut out: Vec<teams::Entry> = Vec::new();
        for next in record.applied.iter().map(Some).chain([None]) {
            // From each point of the line, along what was set aside there.
            let mut points = vec![(state.clone(), true)];
            while let Some((at, on_line)) = points.pop() {
                for (hash, entry, _) in all.iter().filter(|(_, entry, beside)| entry.previous == at.head && (!on_line || *beside)) {
                    if seen.contains(hash.as_str()) {
                        continue;
                    }
                    let is_there = is_there.contains(hash);
                    let by = of.entry(&entry.proposal.by).or_default();
                    if !is_there && (*by >= BESIDE_EACH || there.len() + out.len() >= BESIDE_MAX) {
                        continue;
                    }
                    let Ok(after) = teams::apply(&at, entry, records, &sealed) else { continue };
                    seen.insert(hash);
                    if !is_there {
                        *by += 1;
                        out.push((*entry).clone());
                    }
                    points.push((after, false));
                }
            }
            let Some(next) = next else { break };
            let Ok(after) = teams::apply(&state, &next.entry, records, &sealed) else { break };
            state = after;
        }
        out
    }

    /// [`Pieces::makers_and_causes`], for whoever read the times already.
    pub(crate) fn homes(&self, record: &teams::Record, known: &BTreeMap<String, u64>, records: &impl flowsta_certificates::Records) -> Vec<(Option<String>, String)> {
        let Some(document) = &self.founding else { return Vec::new() };
        let mut out = vec![(document.get("made_by").and_then(Value::as_str).map(str::to_string), record.state.team.clone())];
        let Ok(mut state) = teams::found(document, &self.founding_signed, records) else { return out };
        for applied in &record.applied {
            let Ok(next) = teams::apply(&state, &applied.entry, records, &|hash: &str| known.get(hash).copied()) else { break };
            let went = someone_went(&state, &next);
            state = next;
            if went {
                out.push((maker_after(&state, &applied.entry.proposal.by), applied.hash.clone()));
            }
        }
        out
    }
}

// ── On the conductor ─────────────────────────────────────────────────────

use crate::commands::AppState;
use std::sync::Arc;

/// The tag every piece of a home is linked under.
const HOME_TAG: &[u8] = b"th1";

/// Where a home's pieces are linked from: an address every member works
/// out from the seed, so each finds what the others wrote.
fn base_of(secrets: &Secrets) -> holochain_types::prelude::AgentPubKey {
    base_of_seed(&secrets.seed)
}

fn base_of_seed(seed: &str) -> holochain_types::prelude::AgentPubKey {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"flowsta-team-home-base:v1:");
    hash.update(seed.as_bytes());
    holochain_types::prelude::AgentPubKey::from_raw_32(hash.finalize().to_vec())
}

/// How many records this Vault holds of the current home of one of the
/// person's teams.
pub(crate) async fn home_count(state: &Arc<AppState>, team: &str) -> Result<usize, String> {
    let held = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team).ok_or("You are in no such team.")?;
    let current = held.current().ok_or("This team's home has not reached this device yet.")?;
    count_at(state, &current.app_id(), &current.seed).await
}

/// How many records the app `app_id` holds of the home under `seed`.
/// Counted, never opened: a computer that keeps copies holds no key.
pub(crate) async fn count_at(state: &Arc<AppState>, app_id: &str, seed: &str) -> Result<usize, String> {
    crate::sealed::list_in_app(state, app_id, base_of_seed(seed), HOME_TAG.to_vec()).await.map(|records| records.len())
}

/// Installs and joins this generation of a team's home on the 0.7
/// conductor if it is not there. True when it was installed now. No
/// restart: on our build a new home joins at once (measured 12-06).
pub(crate) async fn ensure(state: &Arc<AppState>, resources: &std::path::Path, secrets: &Secrets) -> Result<bool, String> {
    if !secrets.holds() {
        return Err("This team's seed and key do not read.".into());
    }
    join(state, resources, &secrets.app_id(), &secrets.seed).await
}

/// Installs and joins a home's network as the app `app_id`, from its seed
/// alone, if it is not there. True when it was installed now. A member's
/// Vault joins this way and so does a computer that keeps copies; what
/// tells them apart is the key, which only the member holds.
pub(crate) async fn join(state: &Arc<AppState>, resources: &std::path::Path, app_id: &str, seed: &str) -> Result<bool, String> {
    use flowsta_hc_lines::{AdminClient, InstallRequest};
    let (admin_port, _) = crate::hc::line_ports(state, crate::hc::Line::V07)?;
    let admin = AdminClient::connect(crate::hc::Line::V07, admin_port, &crate::conductor::node_origin()).await.map_err(|e| format!("The network process did not answer: {}", e))?;
    let apps = admin.list_apps().await.map_err(|e| format!("The network process did not list its apps: {}", e))?;
    if apps.iter().any(|app| app.app_id == app_id) {
        admin.enable(app_id).await.map_err(|e| format!("The team's home did not start: {}", e))?;
        return Ok(false);
    }
    // A home runs as the same conductor key as the person's own private data.
    let own = crate::dna::private_v2_app_id_07();
    let agent = apps.iter().find(|app| app.app_id == own).map(|app| app.agent_key.clone()).ok_or("This Vault's private data is not on the 0.7 line yet, so a team's home cannot start.")?;
    // A home's own version of the private data bundle: there a record's
    // link is removed only by whoever made it.
    let bundle = resources.join(crate::dna::BUNDLED_TEAM_HOME_HAPP_FILE);
    if !bundle.exists() {
        return Err(format!("{} is not among the Vault's files.", crate::dna::BUNDLED_TEAM_HOME_HAPP_FILE));
    }
    admin.install(&InstallRequest { app_id, bundle: &bundle, agent_key: &agent, network_seed: Some(seed) }).await.map_err(|e| format!("The team's home was not installed: {}", e))?;
    admin.enable(app_id).await.map_err(|e| format!("The team's home did not start: {}", e))?;
    log::info!("[team home] {} installed and joined", app_id);
    Ok(true)
}

/// One home's records as this conductor holds them, still sealed: what an
/// install takes with it when it is given a key of its own. The new key
/// starts with an empty home, and a team nobody else holds a copy of (a
/// team of one, or everyone else away) would otherwise read as it was founded.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub(crate) struct HomeCarried {
    pub app_id: String,
    pub seed: String,
    /// (cipher, nonce) of every record.
    pub records: Vec<(Vec<u8>, Vec<u8>)>,
}

// Never printed: the seed opens the home's network.
impl std::fmt::Debug for HomeCarried {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HomeCarried {{ app_id: {}, records: {} }}", self.app_id, self.records.len())
    }
}

/// Every home of the person's teams that runs here, with what it holds.
/// A generation whose home is not installed here holds nothing to take.
pub(crate) async fn carry_out(state: &Arc<AppState>) -> Result<Vec<HomeCarried>, String> {
    let mut out = Vec::new();
    for (held, _) in held_all(state).await? {
        for home in &held.generations {
            match crate::sealed::list_in_app(state, &home.app_id(), base_of(home), HOME_TAG.to_vec()).await {
                Ok(records) => out.push(HomeCarried { app_id: home.app_id(), seed: home.seed.clone(), records: records.into_iter().map(|(cipher, nonce)| (cipher, nonce.to_vec())).collect() }),
                Err(e) if e.contains("is not installed") => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(out)
}

/// Which carried records a home does not hold yet.
fn missing_here<'a>(carried: &'a [(Vec<u8>, Vec<u8>)], here: &[(Vec<u8>, [u8; crate::sealed::NONCE_BYTES])]) -> Vec<&'a (Vec<u8>, Vec<u8>)> {
    carried.iter().filter(|(cipher, nonce)| !here.iter().any(|(c, n)| c == cipher && n.as_slice() == nonce.as_slice())).collect()
}

/// Joins each carried home under this conductor's key and writes the
/// records it does not hold, as they were sealed: a piece counts by the
/// signature inside it, whoever writes it. Each home by itself: one that
/// fails is counted and does not stop the others. (written, already
/// here, homes not finished).
pub(crate) async fn carry_in(state: &Arc<AppState>, resources: &std::path::Path, homes: &[HomeCarried]) -> (usize, usize, usize) {
    let (mut written, mut already, mut not_yet) = (0usize, 0usize, 0usize);
    for home in homes {
        let one = async {
            join(state, resources, &home.app_id, &home.seed).await?;
            let base = base_of_seed(&home.seed);
            let here = crate::sealed::list_in_app(state, &home.app_id, base.clone(), HOME_TAG.to_vec()).await?;
            let missing = missing_here(&home.records, &here);
            already += home.records.len() - missing.len();
            for (cipher, nonce) in missing {
                crate::sealed::create_in_app(state, &home.app_id, base.clone(), cipher.clone(), nonce.clone(), HOME_TAG.to_vec()).await?;
                written += 1;
            }
            Ok::<_, String>(())
        }
        .await;
        if let Err(why) = one {
            log::info!("[team home] {} did not take all its records back this round: {}", home.app_id, why.chars().take(160).collect::<String>());
            not_yet += 1;
        }
    }
    (written, already, not_yet)
}

#[cfg(test)]
mod carried_tests {
    #[test]
    fn only_the_records_a_home_does_not_hold_are_written_back() {
        let nonce = |n: u8| [n; crate::sealed::NONCE_BYTES];
        let carried = vec![(vec![1u8, 2], nonce(1).to_vec()), (vec![3u8], nonce(2).to_vec()), (vec![1u8, 2], nonce(3).to_vec())];
        let here = vec![(vec![3u8], nonce(2)), (vec![9u8], nonce(9))];
        let missing = super::missing_here(&carried, &here);
        assert_eq!(missing.len(), 2);
        assert!(missing.iter().all(|(cipher, _)| cipher == &vec![1u8, 2]));
        assert!(super::missing_here(&carried, &[(vec![1u8, 2], nonce(1)), (vec![3u8], nonce(2)), (vec![1u8, 2], nonce(3))]).is_empty());
    }
}

/// The conductors were replaced (this install was given a key of its
/// own): no home runs yet, and the counts read from the old ones are not
/// compared with what the new ones hold while the history arrives.
pub(crate) fn forget_conductor() {
    RUNNING.lock().unwrap().clear();
    crate::team_past::forget_conductor();
    *STAGES.lock().unwrap() = (Vec::new(), false);
    *VERSIONS.lock().unwrap() = (Vec::new(), false);
}

/// Whether a home was started since this Vault started, and not stopped again.
pub(crate) fn is_running(app_id: &str) -> bool {
    RUNNING.lock().unwrap().iter().any(|running| running == app_id)
}

/// A home that was stopped: one started again later is started whole.
pub(crate) fn runs_no_more(app_id: &str) {
    RUNNING.lock().unwrap().retain(|running| running != app_id);
}

/// Writes one piece into a generation of the home, sealed with its key.
pub(crate) async fn write(state: &Arc<AppState>, secrets: &Secrets, piece: &Piece) -> Result<(), String> {
    write_in(state, secrets, secrets, piece).await
}

/// Writes one piece into `home`, sealed with the key of `with`: the two
/// differ only for the pointer an old home keeps to the next.
async fn write_in(state: &Arc<AppState>, home: &Secrets, with: &Secrets, piece: &Piece) -> Result<(), String> {
    let (cipher, nonce) = piece.seal(with)?;
    crate::sealed::create_in_app(state, &home.app_id(), base_of(home), cipher, nonce.to_vec(), HOME_TAG.to_vec()).await.map(|_| ())
}

/// The pieces one generation's home holds here, opened with any key held.
async fn read_one(state: &Arc<AppState>, home: &Secrets, keys: &[Secrets]) -> Result<Vec<Piece>, String> {
    let records = crate::sealed::list_in_app(state, &home.app_id(), base_of(home), HOME_TAG.to_vec()).await?;
    Ok(records.iter().filter_map(|(cipher, nonce)| keys.iter().find_map(|with| Piece::open(cipher, nonce, with))).collect())
}

/// Everything this conductor holds of a team's home, across the
/// generations this person was given. Each home's records are tried with
/// every key held: a pointer to the next home is sealed with the next key.
/// A generation whose home is not installed here is skipped.
pub(crate) async fn read(state: &Arc<AppState>, held: &Held) -> Result<Pieces, String> {
    let mut found = Vec::new();
    let mut reached = false;
    let mut last_error = String::new();
    let mut unread = Vec::new();
    let mut missed = false;
    let newest = held.generations.iter().map(|home| home.generation).max();
    for home in &held.generations {
        let before = found.len();
        match read_one(state, home, &held.generations).await {
            Ok(pieces) => {
                reached = true;
                found.extend(pieces);
            }
            Err(e) => {
                // An earlier home is not on a device set up after the team
                // left it, and the one after it holds its history.
                missed |= Some(home.generation) == newest || !e.contains("is not installed");
                last_error = e;
            }
        }
        if found.len() == before {
            unread.push(home.cause.clone());
        }
    }
    if !reached && !held.generations.is_empty() {
        return Err(last_error);
    }
    let mut pieces = Pieces::gather(found);
    // What was kept of the homes that were let go of.
    if let Some(history) = held.left.as_ref().filter(|left| left.reads()).and_then(crate::team_left::Left::history) {
        if pieces.founding.is_none() {
            pieces.founding = Some(history.founding.clone());
            pieces.founding_signed = history.signed.clone();
        }
        pieces = pieces.with(&history);
    }
    pieces.holders = crate::node_time::holders(&state.data_dir);
    pieces.unread = unread;
    pieces.missed = missed;
    Ok(pieces)
}

/// Every team this identity holds secrets for, with its record's hash.
pub(crate) async fn held_all(state: &Arc<AppState>) -> Result<Vec<(Held, String)>, String> {
    let me = crate::agreements::me(state);
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == SECRETS_ENTRY)
        .filter_map(|item| serde_json::from_value::<Held>(item.body).ok().map(|held| (held, item.action_hash)))
        .map(|(mut held, hash)| {
            held.now = NOW.lock().unwrap().get(&now_key(state, &held.team)).cloned();
            // What says that homes were let go of counts as far as its own history says so.
            if let (Some(left), Some(me)) = (held.left.as_mut(), me.as_ref()) {
                left.check(&held.team, me);
            }
            (held, hash)
        })
        .collect())
}

/// A team this device holds no home of any more.
pub(crate) fn stands_nowhere(state: &AppState, team: &str) {
    NOW.lock().unwrap().remove(&now_key(state, team));
}

/// Which home each team is in, as its history last read on this device.
/// Only a round writes it ([`stand`]), one at a time.
static NOW: std::sync::Mutex<BTreeMap<String, String>> = std::sync::Mutex::new(BTreeMap::new());

/// By identity too: two of a person's identities can be in one team.
fn now_key(state: &AppState, team: &str) -> String {
    format!("{}\0{team}", state.identity_root().display())
}

/// Writes what this identity holds of a team into its private data, where
/// its other devices read it. A home another device took in meanwhile is
/// kept: its mail is cleared, so it would not come again. `me`: whose it
/// is. With another identity open by now it is not written.
pub(crate) async fn keep_held(state: &Arc<AppState>, me: &str, held: &Held) -> Result<(), String> {
    let now = crate::agreements::now_ms();
    let have = held_all(state).await?.into_iter().find(|(have, _)| have.team == held.team);
    // Another identity was opened while that was read: this is not its.
    if crate::agreements::me(state).as_deref() != Some(me) {
        return Err("Another identity was opened.".into());
    }
    let held = &have.as_ref().map_or_else(|| held.clone(), |(have, _)| held.beside(have));
    let body = serde_json::to_value(held).map_err(|e| e.to_string())?;
    match have {
        Some((have, _)) if have.same_as(held) => Ok(()),
        Some((_, action_hash)) => crate::sealed::sealed_replace_inner(state, &action_hash, SECRETS_ENTRY.to_string(), body, Vec::new(), now).await.map(|_| ()),
        None => crate::sealed::sealed_store_spec(
            state,
            crate::sealed::StoreSpec { entry_type: SECRETS_ENTRY.to_string(), body, refs: Vec::new(), created_at: now, id: Some(format!("{SECRETS_ENTRY}:{}", held.team)), updated_at: Some(now), deleted: false },
            None,
        )
        .await
        .map(|_| ()),
    }
}

/// This device's signature for handing secrets over, as the identity.
fn sign_hand_over(state: &AppState, me: &str, secrets: &Secrets, at: u64) -> Result<teams::Signature, String> {
    sign_as(state, me, &hand_over_text(secrets, me, at), at)
}

const LOCKED: &str = "Unlock your Vault first.";
const NOT_REGISTERED: &str = "This device has not finished registering with your identity yet.";

/// This device's signature over `text`, as the identity, dated `at`.
pub(crate) fn sign_as(state: &AppState, me: &str, text: &str, at: u64) -> Result<teams::Signature, String> {
    let (device_key, signature) = crate::device_registry::sign_as_device(text.as_bytes()).ok_or(LOCKED)?;
    let mut signed = teams::Signature { signer: me.to_string(), at, device_key: None, certificate: None, keys: None, signature };
    if flowsta_agreements::did_key(me) != Some(device_key) {
        signed.device_key = Some(device_key);
        signed.certificate = Some(crate::certificate::held(state).ok_or(NOT_REGISTERED)?);
    }
    Ok(signed)
}

/// The same, in a team this identity is in: only where the team counts what
/// this device signs. Anything else it wrote there would be nothing, and
/// would be taken for done by the devices that count.
pub(crate) fn sign_in(state: &AppState, team: &teams::State, me: &str, text: &str, at: u64) -> Result<teams::Signature, String> {
    if !crate::phrase_keys::counts_in(state, team, me) {
        return Err(crate::phrase_keys::why_not(state, team.keys_of(me)).into());
    }
    sign_as(state, me, text, at)
}

/// This device's signature on the change that brings this identity into a
/// team, with the keys it names: from then on the team knows it by them.
pub(crate) fn sign_coming_in(state: &AppState, me: &str, team: &str, proposal: &str, keys: teams::PersonKeys, at: u64) -> Result<teams::Signature, String> {
    let signed = sign_as(state, me, &teams::accept_text(team, proposal, &keys, me, at), at)?;
    Ok(teams::Signature { keys: Some(keys), ..signed })
}

/// The teams this identity's own agreements found: each agreement it holds
/// that the team library reads as a team's founding agreement, signed by
/// everyone who starts it, with this identity in the team. Not one that
/// somebody declined, or that was taken back, before it was in force: the
/// team library reads who signed and nothing else.
async fn founded(state: &Arc<AppState>, me: &str) -> Result<Vec<(crate::agreements::Kept, teams::State)>, String> {
    let now = crate::agreements::now_ms();
    Ok(crate::agreements::all(state)
        .await?
        .into_iter()
        .filter(|(kept, _, _)| !kept.draft)
        .filter_map(|(kept, _, _)| {
            let team = teams::found(&kept.document, &kept.signed, &flowsta_certificates::NoRecords).ok().filter(|team| team.person(me).is_some())?;
            came_into_force(&kept.document, &kept.signed, now).then_some((kept, team))
        })
        .collect())
}

/// Whether an agreement came into force, by every record this Vault holds of it.
fn came_into_force(document: &Value, signed: &[Value], now: u64) -> bool {
    let Ok(agreement) = flowsta_agreements::check(document) else { return false };
    let checked = crate::agreements::checked(document, &agreement, signed);
    !matches!(flowsta_agreements::standing(&agreement, &checked, now, &|_, _, _| None).state, flowsta_agreements::State::Waiting | flowsta_agreements::State::PartlySigned | flowsta_agreements::State::Declined | flowsta_agreements::State::Withdrawn | flowsta_agreements::State::Expired)
}

/// What became of a hand-over that arrived in the mail.
#[derive(Debug, PartialEq)]
pub(crate) enum Taken {
    /// Kept: this identity now holds that generation.
    Yes,
    /// Kept, and it asks this person for something: they are told.
    Asked,
    /// Kept, and it asks whether this computer keeps copies for a team.
    AskedToKeep,
    /// Not mail this Vault can stand behind yet (the founding agreement or
    /// the invite it belongs to has not arrived): left in the mailbox.
    NotYet,
    /// The same, for a home the history here gives no reason for yet. Only
    /// so many of one kind, from one person about one team or from everyone
    /// about it, wait at once (`most`).
    Waits { from: String, most: usize },
    /// Not taken, for good: nobody in the team signed for it, or another
    /// seed for that generation is already held.
    No,
}

/// Takes in a team's seed and key that arrived in the mail. Mail carries no
/// sender, so the hand-over is taken only when its signature holds AND the
/// signer is in the team: by the founding agreement this identity holds,
/// or, for a team it is already in, by the history in the home.
pub(crate) async fn take_mail(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    match mail.get("kind").and_then(Value::as_str) {
        Some(INVITE_KIND) => return take_invite(state, me, mail).await,
        Some(ACCEPT_KIND) => return take_accept(state, me, mail).await,
        Some(crate::email_invites::ANSWER_KIND) => return crate::email_invites::take_answer(state, me, mail).await,
        Some(crate::pause_asks::KIND) => return crate::pause_asks::take(state, me, mail).await,
        Some(crate::team_keeper::KIND) => return crate::team_keeper::take(state, me, mail).await,
        Some(crate::team_join::KIND) => return Box::pin(crate::team_join::take(state, me, mail)).await,
        Some(crate::team_join::NO_KIND) => return Box::pin(crate::team_join::take_no(state, me, mail)).await,
        Some(crate::team_past::ASK_KIND) => return Box::pin(crate::team_past::take_question(state, me, mail)).await,
        Some(crate::team_past::ANSWER_KIND) => return Box::pin(crate::team_past::take_answer(state, me, mail)).await,
        Some(crate::team_join::OPEN_KIND) => return Box::pin(crate::team_join::take_open(state, me, mail)).await,
        _ => {}
    }
    let Some((secrets, signed)) = read_key_mail(mail) else { return Ok(Taken::No) };
    let Some(by) = handed_over_by(&secrets, &signed, &flowsta_certificates::NoRecords) else { return Ok(Taken::No) };
    let have = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == secrets.team);
    // Each generation has one maker, read from the history (`makers`), and
    // only their hand-over of it is taken. A generation the history held
    // here gives no reason for yet is left waiting: the change that causes
    // it may not have arrived.
    let records = flowsta_certificates::NoRecords;
    // Every device of a person holds their identity's key, also a stolen one:
    // a hand-over counts as anything else they sign in the team does.
    let text = hand_over_text(&secrets, &signed.signer, signed.at);
    let counts = |team: &teams::State| team.counts(&signed, &text, &records).is_ok();
    let by_their_device;
    // The people a history that came along names, whose keys are not known
    // here: looked up before anything rests on them.
    let mut new_people: Option<Vec<(String, [u8; 32])>> = Some(Vec::new());
    let maker = match &have {
        // Already in this team: its history is read from its home.
        Some(held) => {
            if held.generations.iter().any(|home| home.cause == secrets.cause) || held.has_let_go(&secrets) {
                return Ok(Taken::No);
            }
            let Ok(pieces) = read(state, held).await else { return Ok(Taken::NotYet) };
            let Ok(record) = pieces.read(&held.team, &records) else { return Ok(Taken::NotYet) };
            let carried = mail.get("history").and_then(|history| serde_json::from_value::<History>(history.clone()).ok());
            // By what is held here where it knows them, else by what came along.
            by_their_device = Some(match record.state.keys_of(&by) {
                Some(_) => counts(&record.state),
                None => carried.as_ref().and_then(|carried| carried.pieces().read(&held.team, &records).ok()).is_some_and(|carried| {
                    new_people = crate::phrase_keys::new_in(&carried.state.keys, &record.state.keys);
                    counts(&carried.state)
                }),
            });
            match held_maker(&pieces, &record, carried.as_ref(), &secrets, &by, me, &records) {
                Maker::Is(maker) => Some(maker),
                Maker::Later => {
                    crate::team_past::key_waits(me, &secrets.team);
                    return Ok(Taken::Waits { from: format!("{by} {}", secrets.team), most: 10 });
                }
                Maker::No => return Ok(Taken::No),
            }
        }
        // Not yet: only the first home of a team this identity helped found.
        None => match founded(state, me).await?.into_iter().find(|(_, team)| team.team == secrets.team) {
            Some((kept, team)) if secrets.generation == 1 && secrets.cause == secrets.team => {
                by_their_device = Some(counts(&team));
                kept.document.get("made_by").and_then(Value::as_str).map(str::to_string)
            }
            Some(_) => return Ok(Taken::NotYet),
            // Someone who joined later: the hand-over carries the history,
            // which must read with this identity in the team.
            None => match mail.get("history").and_then(|history| serde_json::from_value::<History>(history.clone()).ok()) {
                Some(history) => match joiner_maker(&history, &secrets, me, &records) {
                    Some(maker) => {
                        let carried = history.pieces().read(&secrets.team, &records).ok();
                        by_their_device = carried.as_ref().map(|record| counts(&record.state));
                        // All but those of the invite this person took: they were looked up then.
                        let invited: Vec<(String, teams::KnownKeys)> = invites_all(state).await?.into_iter().filter(|(invite, _)| invite.team == secrets.team && invite.answer.is_some()).filter_map(|(invite, _)| invite.history.pieces().read(&invite.team, &records).ok()).flat_map(|record| record.state.keys).collect();
                        new_people = carried.and_then(|record| crate::phrase_keys::new_in(&record.state.keys, &invited)).map(|people| people.into_iter().filter(|(did, _)| *did != me).collect());
                        Some(maker)
                    }
                    None => return Ok(Taken::No),
                },
                // Every maker sends it along.
                None => return Ok(Taken::No),
            },
        },
    };
    if maker.as_deref() != Some(by.as_str()) {
        log::info!("[team home] a hand-over signed by someone other than that home's maker was not taken");
        return Ok(Taken::No);
    }
    if by_their_device != Some(true) {
        log::info!("[team home] a hand-over not signed by a device of that home's maker was not taken");
        return Ok(Taken::No);
    }
    let compared = match new_people {
        Some(people) => crate::phrase_keys::are_their_own(people).await,
        None => crate::phrase_keys::Theirs::Another,
    };
    match compared {
        crate::phrase_keys::Theirs::Yes => {}
        crate::phrase_keys::Theirs::NotAsked => return Ok(Taken::NotYet),
        crate::phrase_keys::Theirs::Another => {
            log::warn!("[team home] a hand-over waits: its history names another recovery phrase's key for somebody than that person's");
            return Ok(Taken::Waits { from: format!("{by} {}", secrets.team), most: 10 });
        }
    }
    let mut held = have.unwrap_or_else(|| Held { team: secrets.team.clone(), ..Default::default() });
    if !held.take(secrets.clone()) {
        return Ok(Taken::No);
    }
    // Here too: its mail is cleared, and another device writing at the same
    // moment can put the record back to one without it.
    crate::team_past::took_key(state, secrets);
    keep_held(state, me, &held).await?;
    Ok(Taken::Yes)
}

/// What someone who holds the team already makes of a hand-over.
#[derive(Debug, PartialEq)]
enum Maker {
    /// The one person whose hand-over of this home is taken.
    Is(String),
    /// The history here gives no reason for the home yet, and the one that
    /// came with it does not settle it.
    Later,
    /// It is no home of this team: nothing that came with it says so.
    No,
}

/// For someone who holds the team already: who makes the home being handed
/// over by `by`, by the history in their own home. Where that one has no
/// such home yet, or has another in its place, the history the hand-over
/// carries is read: first alone, since a real maker's names the home and
/// its maker, and then together with what is held, so that what either
/// leaves out is there. Someone who was let in again, or who joined where
/// the history then went another way, learns of it so.
fn held_maker(pieces: &Pieces, own: &teams::Record, carried: Option<&History>, secrets: &Secrets, by: &str, me: &str, records: &impl flowsta_certificates::Records) -> Maker {
    if let Some(maker) = maker_of(pieces, own, secrets, records) {
        return maker.map_or(Maker::No, Maker::Is);
    }
    let Some(carried) = carried else { return Maker::No };
    if joiner_maker(carried, secrets, me, records).as_deref() != Some(by) {
        return Maker::No;
    }
    let all = pieces.with(carried);
    let Ok(record) = all.read(&secrets.team, records) else { return Maker::Later };
    // Someone who is out of the team by this history does not take it
    // another way by what they send along.
    let here = own.applied.iter().all(|mine| record.applied.iter().any(|applied| applied.hash == mine.hash));
    if !here && own.state.member(by).is_none() {
        return Maker::Later;
    }
    match maker_of(&all, &record, secrets, records) {
        Some(Some(maker)) if record.state.member(me).is_some() => Maker::Is(maker),
        _ => Maker::Later,
    }
}

/// True when this identity is in the team now, as its history reads here.
/// A team someone left stays in their Vault, so holding it is not being
/// in it. One that cannot be read just now counts as one they are in.
pub(crate) async fn is_in(state: &Arc<AppState>, me: &str, team: &str) -> Result<bool, String> {
    let Some(held) = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team) else { return Ok(false) };
    let Ok(pieces) = read(state, &held).await else { return Ok(true) };
    let Ok(record) = pieces.read(team, &flowsta_certificates::NoRecords) else { return Ok(true) };
    Ok(record.state.member(me).is_some())
}

/// For someone who was not in the team when it was founded: who made the
/// generation being handed over, by the history the hand-over carries.
/// `None` unless that history reads, is this team's, shows this identity
/// as a person in it, and names a maker for that generation.
pub(crate) fn joiner_maker(history: &History, secrets: &Secrets, me: &str, records: &impl flowsta_certificates::Records) -> Option<String> {
    let pieces = history.pieces();
    let record = pieces.read(&secrets.team, records).ok()?;
    record.state.member(me).filter(|mine| matches!(mine.kind, teams::Kind::Person | teams::Kind::ByLink))?;
    maker_of(&pieces, &record, secrets, records).flatten()
}

/// Who makes this home by this history. `None` when the history has no
/// such home: none of that number, or the one of that number has another
/// cause.
fn maker_of(pieces: &Pieces, record: &teams::Record, secrets: &Secrets, records: &impl flowsta_certificates::Records) -> Option<Option<String>> {
    let (maker, cause) = (secrets.generation as usize).checked_sub(1).and_then(|at| pieces.makers_and_causes(record, records).get(at).cloned())?;
    (cause == secrets.cause).then_some(maker)
}

/// Every invite this identity keeps, with its record's hash.
pub(crate) async fn invites_all(state: &Arc<AppState>) -> Result<Vec<(Invite, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == INVITE_ENTRY)
        .filter_map(|item| serde_json::from_value::<Invite>(item.body).ok().map(|invite| (invite, item.action_hash)))
        .collect())
}

fn invite_hash(invite: &Invite) -> Option<String> {
    teams::Proposal::from_value(&invite.proposal).ok().map(|proposal| proposal.hash())
}

async fn keep_invite(state: &Arc<AppState>, invite: &Invite) -> Result<(), String> {
    let hash = invite_hash(invite).ok_or("The invite does not read.")?;
    let body = serde_json::to_value(invite).map_err(|e| e.to_string())?;
    let now = crate::agreements::now_ms();
    match invites_all(state).await?.into_iter().find(|(have, _)| invite_hash(have).as_deref() == Some(hash.as_str())) {
        Some((have, _)) if have == *invite => Ok(()),
        Some((_, action_hash)) => crate::sealed::sealed_replace_inner(state, &action_hash, INVITE_ENTRY.to_string(), body, Vec::new(), now).await.map(|_| ()),
        None => crate::sealed::sealed_store_spec(
            state,
            crate::sealed::StoreSpec { entry_type: INVITE_ENTRY.to_string(), body, refs: Vec::new(), created_at: now, id: Some(format!("{INVITE_ENTRY}:{hash}")), updated_at: Some(now), deleted: false },
            None,
        )
        .await
        .map(|_| ()),
    }
}

/// An invite arrived in the mail: kept when it reads, dropped when not.
async fn take_invite(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let read = || -> Option<Invite> {
        Some(Invite {
            team: mail.get("team")?.as_str()?.to_string(),
            proposal: mail.get("proposal")?.clone(),
            signatures: mail.get("signatures")?.as_array()?.clone(),
            history: serde_json::from_value(mail.get("history")?.clone()).ok()?,
            at: crate::agreements::now_ms(),
            answer: None,
            sent_to: Vec::new(),
            declined: false,
            used: false,
        })
    };
    let Some(invite) = read() else { return Ok(Taken::No) };
    // One held already comes again when it was taken back: the history it
    // now carries says so, and the invite kept here closes.
    let hash = invite_hash(&invite);
    if let Some((mut have, _)) = invites_all(state).await?.into_iter().find(|(have, _)| hash.is_some() && invite_hash(have) == hash) {
        if !invite.says_taken_back() || have.says_taken_back() {
            return Ok(Taken::No);
        }
        have.history = invite.history;
        keep_invite(state, &have).await?;
        return Ok(Taken::Yes);
    }
    if let Err(why) = invite.reads(me, &flowsta_certificates::NoRecords) {
        log::info!("[team home] an invite was not kept: {}", why);
        return Ok(Taken::No);
    }
    keep_invite(state, &invite).await?;
    Ok(Taken::Yes)
}

/// An invited person's signature arrived in the mail: written into the
/// home beside the change it accepts, when it is theirs and holds.
async fn take_accept(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let (Some(team), Some(hash), Some(signature)) = (mail.get("team").and_then(Value::as_str), mail.get("proposal").and_then(Value::as_str), mail.get("signature").and_then(|signature| teams::Signature::from_value(signature).ok())) else { return Ok(Taken::No) };
    let Some(held) = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team) else { return Ok(Taken::No) };
    let Ok(pieces) = read(state, &held).await else { return Ok(Taken::NotYet) };
    let Ok(record) = pieces.read(team, &flowsta_certificates::NoRecords) else { return Ok(Taken::NotYet) };
    let Some(current) = held.current_by(&pieces, &record) else { return Ok(Taken::No) };
    if record.state.person(me).is_none() {
        return Ok(Taken::No);
    }
    if signature.holds(&signature.agreed_text(team, hash), &flowsta_certificates::NoRecords).is_err() {
        return Ok(Taken::No);
    }
    // The change may not have reached this device yet. Counted for the
    // team as a whole: whoever sends these to fill the mailbox can sign
    // each as somebody new.
    let Some(proposal) = pieces.proposals.iter().find(|proposal| proposal.hash() == hash) else { return Ok(Taken::Waits { from: format!("answers {team}"), most: 20 }) };
    if !matches!(&proposal.act, teams::Act::Add { member, kind: teams::Kind::Person, .. } if *member == signature.signer) {
        return Ok(Taken::No);
    }
    // The team takes it only with the keys it names, and only those it knows
    // them by already, where they were in it before.
    if let Err(why) = record.state.would_take(proposal, &signature) {
        log::info!("[team home] an answer to an invite was not taken: {}", why);
        return Ok(Taken::No);
    }
    if has_signed(&record.state, proposal, &signature.signer, &pieces.signatures) {
        return Ok(Taken::No);
    }
    match crate::phrase_keys::names_their_own(&record.state, &signature).await {
        crate::phrase_keys::Theirs::Yes => {}
        crate::phrase_keys::Theirs::NotAsked => return Ok(Taken::NotYet),
        crate::phrase_keys::Theirs::Another => {
            log::info!("[team home] an answer to an invite was not taken: it names another recovery phrase's key than that person's");
            return Ok(Taken::No);
        }
    }
    write(state, &current, &Piece::Signature { proposal: hash.to_string(), signature }).await?;
    Ok(Taken::Yes)
}

/// Leaves this identity's answer to an invite for the people in the team,
/// each once. Any one of them writing it into the home is enough.
async fn send_answer(state: &Arc<AppState>, me: &str, invite: &mut Invite) -> Result<bool, String> {
    let (Some(answer), Ok((proposal, team))) = (invite.answer.clone(), invite.reads(me, &flowsta_certificates::NoRecords)) else { return Ok(false) };
    let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": ACCEPT_KIND, "team": invite.team, "proposal": proposal.hash(), "signature": answer }).to_string().into_bytes();
    let before = invite.sent_to.len();
    for member in team.members.iter().filter(|member| member.kind == teams::Kind::Person) {
        if invite.sent_to.contains(&member.did) {
            continue;
        }
        match crate::delivery::leave(&member.did, &mail).await {
            Ok(_) => invite.sent_to.push(member.did.clone()),
            Err(why) => log::info!("[team home] an answer to an invite was not left in the mailbox (tried again next round): {}", why),
        }
    }
    if invite.sent_to.len() == before {
        return Ok(false);
    }
    keep_invite(state, invite).await?;
    Ok(true)
}

/// Accepts an invite: this identity signs the change that adds it, and the
/// signature goes to the team through the mailbox. The team's key follows
/// once the change is in the team's history.
pub(crate) async fn accept(state: &Arc<AppState>, proposal: &str) -> Result<(), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let (mut invite, _) = invites_all(state).await?.into_iter().find(|(invite, _)| invite_hash(invite).as_deref() == Some(proposal)).ok_or("This Vault holds no invite by that id.")?;
    if invite.used {
        return Err("You joined with this invite already. Ask to be invited again.".into());
    }
    let (found, team) = invite.reads(&me, &flowsta_certificates::NoRecords)?;
    if invite.answer.is_none() {
        // Nobody joins a team by an agreement that was not shown whole.
        invite.says(&team).ok_or(crate::team_words::NOT_SHOWN)?;
        let now = crate::agreements::now_ms().max(found.at);
        if found.open_until.is_some_and(|until| now > until) {
            return Err("This invite is no longer open.".into());
        }
        let keys = crate::phrase_keys::mine(state, &me).await?;
        let others = team.keys.iter().filter(|(did, _)| *did != me).map(|(did, keys)| (did.clone(), keys.phrase_key)).collect();
        crate::phrase_keys::all_their_own(state, others).await?;
        invite.answer = Some(sign_coming_in(state, &me, &team.team, proposal, keys, now)?.to_value());
        invite.declined = false;
        keep_invite(state, &invite).await?;
    }
    send_answer(state, &me, &mut invite).await.map(|_| ())
}

/// Declines an invite: nothing is signed and nothing is sent.
pub(crate) async fn decline(state: &Arc<AppState>, proposal: &str) -> Result<(), String> {
    let (mut invite, _) = invites_all(state).await?.into_iter().find(|(invite, _)| invite_hash(invite).as_deref() == Some(proposal)).ok_or("This Vault holds no invite by that id.")?;
    if invite.answer.is_some() {
        return Err("You accepted this invite already. Leave the team to undo that.".into());
    }
    invite.declined = true;
    keep_invite(state, &invite).await
}

/// Puts away an invite its sender took back, once this person has read that.
pub(crate) async fn clear_invite(state: &Arc<AppState>, proposal: &str) -> Result<(), String> {
    let (invite, action_hash) = invites_all(state).await?.into_iter().find(|(invite, _)| invite_hash(invite).as_deref() == Some(proposal)).ok_or("This Vault holds no invite by that id.")?;
    if !invite.says_taken_back() {
        return Err("This invite was not taken back.".into());
    }
    crate::sealed::sealed_delete_inner(state, &action_hash).await
}

/// An invite as a page or a test sees it.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct InviteOut {
    pub proposal: String,
    pub team: String,
    pub title: String,
    pub by: String,
    pub roles: Vec<String>,
    /// The day they would be in the team until, when the invite names one.
    pub until: Option<u64>,
    pub members: Vec<String>,
    /// "waiting", "accepted" or "declined".
    pub state: &'static str,
    pub answer_sent_to: Vec<String>,
    /// Why it no longer reads, when it does not.
    pub problem: Option<String>,
    /// Whoever sent it took it back: said once, until this person has read it.
    pub taken_back: bool,
    /// What the team's agreement says about leaving, being removed and the
    /// team ending, for the person to read before they accept.
    pub keeping: Option<KeepingOut>,
    /// The team's tools and how each role holds them, as the agreement stands.
    pub works: Option<WorksOut>,
    /// What the team calls itself, in its own word, when its agreement says.
    pub is_a: Option<String>,
    /// What the agreement says changes later, and where each stands.
    pub later: Vec<LaterOut>,
    /// Where the team's agreement says someone new is shown to the team
    /// before they join, and there is more than one person to show it to:
    /// for how many days.
    pub shown_days: Option<u32>,
    /// The few rules a page shows first, each in a few words.
    pub facts: Vec<crate::team_rules::Fact>,
    /// Everything the team's agreement says: its rules, a sentence each,
    /// the words its people wrote, and what each role is there for.
    pub sentences: Vec<crate::team_rules::Sentence>,
    pub words: Vec<crate::team_words::WordsOut>,
    pub about: Vec<crate::team_words::AboutOut>,
    /// Who the agreement names, where a sentence says only "the person it names".
    pub named: Vec<crate::team_words::NamedOut>,
}

pub(crate) async fn invites_out(state: &Arc<AppState>) -> Result<Vec<InviteOut>, String> {
    let me = crate::agreements::me(state).unwrap_or_default();
    Ok(invites_all(state)
        .await?
        .into_iter()
        .filter(|(invite, _)| !invite.used)
        .map(|(invite, _)| {
            let read = invite.reads(&me, &flowsta_certificates::NoRecords);
            // One taken back does not read as an invite any more: what it was to, and from whom, is still said.
            let taken_back = !invite.declined && invite.says_taken_back();
            let was_to = if taken_back { invite.history.pieces().read(&invite.team, &flowsta_certificates::NoRecords).ok().map(|record| record.state.rules.title) } else { None };
            let was_by = if taken_back { teams::Proposal::from_value(&invite.proposal).ok().map(|proposal| proposal.by) } else { None };
            let (roles, until) = match read.as_ref().map(|(proposal, _)| &proposal.act) {
                Ok(teams::Act::Add { roles, until, .. }) => (roles.clone(), *until),
                _ => (Vec::new(), None),
            };
            let said = read.as_ref().ok().and_then(|(_, team)| invite.says(team));
            let not_shown = read.is_ok() && said.is_none();
            InviteOut {
                proposal: invite_hash(&invite).unwrap_or_default(),
                team: invite.team.clone(),
                title: read.as_ref().ok().map(|(_, team)| team.rules.title.clone()).or(was_to).unwrap_or_default(),
                by: read.as_ref().ok().map(|(proposal, _)| proposal.by.clone()).or(was_by).unwrap_or_default(),
                taken_back,
                roles,
                until,
                members: read.as_ref().map(|(_, team)| team.members.iter().map(|member| member.did.clone()).collect()).unwrap_or_default(),
                state: if invite.answer.is_some() { "accepted" } else if invite.declined { "declined" } else { "waiting" },
                answer_sent_to: invite.sent_to.clone(),
                keeping: read.as_ref().ok().map(|(_, team)| keeping(&team.rules)),
                works: read.as_ref().ok().map(|(_, team)| works(team, &me)),
                is_a: read.as_ref().ok().and_then(|(_, team)| team.rules.is_a.clone()),
                later: read.as_ref().map(|(_, team)| later_out(team, &me)).unwrap_or_default(),
                shown_days: read.as_ref().ok().and_then(|(_, team)| match team.rules.objection {
                    teams::Objection::Holds { notice_days, .. } | teams::Objection::Stops { notice_days } if team.members.iter().filter(|member| member.kind == teams::Kind::Person).count() > 1 => Some(notice_days),
                    _ => None,
                }),
                facts: read.as_ref().map(|(_, team)| crate::team_rules::facts(&team.rules)).unwrap_or_default(),
                sentences: said.as_ref().map(|said| said.sentences.clone()).unwrap_or_default(),
                words: said.as_ref().map(|said| said.words.clone()).unwrap_or_default(),
                named: said.as_ref().map(|said| said.named.clone()).unwrap_or_default(),
                about: said.map(|said| said.about).unwrap_or_default(),
                problem: read.err().or_else(|| not_shown.then(|| crate::team_words::NOT_SHOWN.to_string())),
            }
        })
        .collect())
}

/// The homes already seen running in this process, so the minute's round
/// does not ask the conductor for its list each time.
static RUNNING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// How many later stages each team had in force when this process last
/// read it, and whether a notice is owed for one that came since.
static STAGES: std::sync::Mutex<(Vec<(String, usize)>, bool)> = std::sync::Mutex::new((Vec::new(), false));

/// True when a later stage came into force since `before` stages were in
/// force, through a change someone else proposed. A person is not told
/// of what they brought about themselves, and nothing is owed for what
/// was already so the first time a team is read (`before` is None).
pub(crate) fn stage_came(record: &teams::Record, me: &str, before: Option<usize>) -> bool {
    let Some(before) = before else { return false };
    record.state.happened.iter().skip(before).any(|(_, with)| !record.applied.iter().any(|applied| applied.hash == *with && applied.entry.proposal.by == me))
}

/// How many new versions of its agreement each team had when this
/// process last read it, and whether a notice is owed for one since.
static VERSIONS: std::sync::Mutex<(Vec<(String, usize)>, bool)> = std::sync::Mutex::new((Vec::new(), false));

/// The new versions of its agreement a team has taken, oldest first:
/// who proposed each.
fn versions(record: &teams::Record) -> Vec<&str> {
    record.applied.iter().filter(|applied| matches!(applied.entry.proposal.act, teams::Act::ChangeAgreement { .. })).map(|applied| applied.entry.proposal.by.as_str()).collect()
}

/// True when the team's agreement changed since it had `before` new
/// versions, through a change someone else proposed. Nothing is owed
/// for what was already so the first time a team is read.
pub(crate) fn version_came(record: &teams::Record, me: &str, before: Option<usize>) -> bool {
    let Some(before) = before else { return false };
    versions(record).iter().skip(before).any(|by| *by != me)
}

/// True once for each time some team's agreement changed since the last
/// ask: the mail's round shows the notice.
pub(crate) fn take_version_notice() -> bool {
    std::mem::take(&mut VERSIONS.lock().unwrap().1)
}

/// Notes where a team's stages and agreement stand, and owes a notice
/// when a stage came or the agreement changed.
fn note_stages(record: &teams::Record, me: &str) {
    {
        let mut held = VERSIONS.lock().unwrap();
        let team = &record.state.team;
        let before = held.0.iter().find(|(known, _)| known == team).map(|(_, count)| *count);
        if version_came(record, me, before) {
            held.1 = true;
        }
        held.0.retain(|(known, _)| known != team);
        held.0.push((team.clone(), versions(record).len()));
    }
    let mut held = STAGES.lock().unwrap();
    let team = &record.state.team;
    let before = held.0.iter().find(|(known, _)| known == team).map(|(_, count)| *count);
    if stage_came(record, me, before) {
        held.1 = true;
    }
    held.0.retain(|(known, _)| known != team);
    held.0.push((team.clone(), record.state.happened.len()));
}

/// True once for each time a stage came into force in some team since
/// the last ask: the mail's round shows the notice.
pub(crate) fn take_stage_notice() -> bool {
    std::mem::take(&mut STAGES.lock().unwrap().1)
}

/// One round for teams, run with the mail's round while unlocked. A team
/// this identity's agreement founded gets its home (made by the
/// agreement's maker). Then, for each team held: its home is installed and
/// joined; the founding agreement and its signatures are written into it
/// once; a change everyone needed has signed is placed in the history;
/// after someone is no longer in the team the home moves to a new seed and key, made
/// by the one person the history names for it; this device says once a
/// day where the history stands; and what this identity made is handed to
/// the others. Someone no longer in a team writes nothing more to it. True
/// when anything changed.
pub(crate) async fn round(state: &Arc<AppState>, resources: &std::path::Path) -> Result<bool, String> {
    let Some(me) = crate::agreements::me(state) else { return Ok(false) };
    // An install just given a key of its own first gets back what it held:
    // a round before that would found its teams' homes anew over them.
    if crate::own_key::teams_wait(state) {
        return Ok(false);
    }
    // The list of nodes a time is read by, for a Vault in no team too: an
    // invite carries a history that may rest on one.
    Box::pin(crate::node_time::refresh(state)).await;
    let _ = crate::node_time::holders(&state.data_dir);
    let founded = founded(state, &me).await?;
    let mut all: Vec<Held> = held_all(state).await?.into_iter().map(|(held, _)| held).collect();
    let mut changed = false;
    // A founded team with no home yet: whoever made the agreement makes it.
    for (kept, team) in &founded {
        let made_by_me = kept.document.get("made_by").and_then(Value::as_str) == Some(me.as_str());
        if made_by_me && !all.iter().any(|held| held.team == team.team) {
            let own = crate::sealed::vault_data_key(state)?;
            let held = Held { team: team.team.clone(), generations: vec![Secrets::derived(&own, &team.team, 1, &team.team)], now: Some(team.team.clone()), made: vec![team.team.clone()], ..Default::default() };
            keep_held(state, &me, &held).await?;
            all.push(held);
            changed = true;
        }
    }
    // Invites by email: answers left, and those still waiting asked after.
    match crate::email_invites::round(state, &me).await {
        Ok(moved) => changed |= moved,
        Err(why) => log::info!("[email invites] not this round: {}", why),
    }
    // An invite this identity accepted: its answer reaches the team.
    let mut accepted: Vec<Invite> = invites_all(state).await?.into_iter().map(|(invite, _)| invite).filter(|invite| invite.answer.is_some() && !invite.used).collect();
    for invite in &mut accepted {
        match send_answer(state, &me, invite).await {
            Ok(sent) => changed |= sent,
            Err(why) => log::info!("[team home] an answer to an invite waits: {}", why),
        }
    }
    // A key taken in from the mail that is missing from the record again.
    for secrets in crate::team_past::keys_taken(state) {
        // Both were read for one identity: with another open, neither is its.
        if crate::agreements::me(state).as_ref() != Some(&me) {
            return Ok(changed);
        }
        let Some(held) = all.iter_mut().find(|held| held.team == secrets.team) else { continue };
        // A mark that does not read here yet may read on another device,
        // which would take the key out again.
        if held.left.as_ref().is_some_and(|left| !left.reads() && secrets.generation <= left.generation) || !held.take(secrets) {
            continue;
        }
        match keep_held(state, &me, held).await {
            Ok(()) => changed = true,
            Err(why) => log::info!("[team home] a key that came in the mail is not in the record yet: {}", why),
        }
    }
    // "Keep everything", as said last on any of this person's devices.
    for held in &mut all {
        // With another identity open, what is written down here is not this one's.
        if crate::agreements::me(state).as_ref() != Some(&me) {
            return Ok(changed);
        }
        if crate::team_past::settle_keep(state, held) {
            match keep_held(state, &me, held).await {
                Ok(()) => changed = true,
                Err(why) => log::info!("[team home] what was said to keep is not in the record yet: {}", why),
            }
        }
    }
    for held in &mut all {
        match round_one(state, resources, &me, held, &founded, &accepted).await {
            Ok(did) => changed |= did,
            // One team's trouble does not hold the others back.
            Err(why) => log::info!("[team home] {}: {}", held.current().map(Secrets::app_id).unwrap_or_default(), why),
        }
    }
    Ok(changed)
}

/// Installs and joins a generation's home once per process.
async fn running(state: &Arc<AppState>, resources: &std::path::Path, secrets: &Secrets) -> Result<bool, String> {
    let app_id = secrets.app_id();
    if RUNNING.lock().unwrap().contains(&app_id) {
        return Ok(false);
    }
    let installed = ensure(state, resources, secrets).await?;
    RUNNING.lock().unwrap().push(app_id);
    Ok(installed)
}

/// Writes from here on to the home the history says the team is in. True
/// when that is another than before.
async fn stand(state: &Arc<AppState>, me: &str, resources: &std::path::Path, held: &mut Held, current: &mut Secrets, pieces: &Pieces, record: &teams::Record, homes: &[(Option<String>, String)]) -> Result<bool, String> {
    let moved = held.placed(pieces, record, homes);
    if let Some(cause) = &held.now {
        NOW.lock().unwrap().insert(now_key(state, &held.team), cause.clone());
    }
    if !moved {
        return Ok(false);
    }
    keep_held(state, me, held).await?;
    if let Some(stands) = held.current().cloned() {
        if stands.seed != current.seed {
            log::info!("[team home] the team is in {}, not {}", stands.app_id(), current.app_id());
            running(state, resources, &stands).await?;
        }
        *current = stands;
    }
    Ok(true)
}

/// What each team looked like at the last round, as far as a page shows it.
static SHOWN: std::sync::Mutex<BTreeMap<String, Looks>> = std::sync::Mutex::new(BTreeMap::new());

/// Where the history stands, and how much there is beside it: changes and
/// signatures that wait, what people said of them, and the secrets.
#[derive(Clone, PartialEq, Debug)]
struct Looks {
    head: String,
    set_aside: usize,
    proposals: usize,
    signatures: usize,
    signals: usize,
    secrets: [usize; 3],
}

impl Looks {
    fn of(pieces: &Pieces, record: &teams::Record) -> Looks {
        Looks { head: record.state.head.clone(), set_aside: record.set_aside.len(), proposals: pieces.proposals.len(), signatures: pieces.signatures.len(), signals: pieces.signals.len(), secrets: [pieces.secrets.len(), pieces.secrets_shared.len(), pieces.secrets_used.len()] }
    }
}

/// True when a team looks another way than at the last round: someone else
/// changed it, and a page that is open has to be read again. Not the first
/// time: a page opened now reads it as it is.
fn looks_new(seen: &mut BTreeMap<String, Looks>, key: String, looks: Looks) -> bool {
    seen.insert(key, looks.clone()).is_some_and(|before| before != looks)
}

/// How long a complete change waits for its last signer to place it.
const PLACE_BY_ANYONE_AFTER_MS: u64 = 10 * 60 * 1000;

/// A day, for the note a device writes on where the history stands.
const HEAD_EVERY_MS: u64 = 24 * 60 * 60 * 1000;

async fn round_one(state: &Arc<AppState>, resources: &std::path::Path, me: &str, held: &mut Held, founded: &[(crate::agreements::Kept, teams::State)], accepted: &[Invite]) -> Result<bool, String> {
    let records = flowsta_certificates::NoRecords;
    if held.generations.is_empty() && held.left.is_some() {
        return Box::pin(crate::team_left::round(state, me, held, accepted)).await;
    }
    let Some(mut current) = held.current().cloned() else { return Ok(false) };
    let mut changed = running(state, resources, &current).await?;
    let mut pieces = read(state, held).await?;
    // The founding agreement and its signatures, once each, by whichever
    // member's Vault finds them missing.
    if let Some((kept, _)) = founded.iter().find(|(_, team)| team.team == held.team) {
        let mut wrote = false;
        if pieces.founding.is_none() {
            write(state, &current, &Piece::Founding(kept.document.clone())).await?;
            wrote = true;
        }
        for record in kept.signed.iter().filter(|record| !pieces.founding_signed.contains(record)) {
            write(state, &current, &Piece::FoundingSigned(record.clone())).await?;
            wrote = true;
        }
        if wrote {
            pieces = read(state, held).await?;
            changed = true;
        }
    }
    // Until the history reads here there is nothing more to do.
    let Ok((mut record, mut known)) = pieces.read_timed(&held.team, &records) else { return Ok(changed) };
    // A home that did not read says less than there is: not a change.
    if !pieces.missed {
        changed |= looks_new(&mut SHOWN.lock().unwrap(), now_key(state, &held.team), Looks::of(&pieces, &record));
    }
    // Before anything is written: in which home the team is.
    changed |= stand(state, me, resources, held, &mut current, &pieces, &record, &pieces.homes(&record, &known, &records)).await?;
    // An invite that brought this person in has done its work, whether or not they are still in.
    for invite in accepted.iter().filter(|invite| invite.used_in(&record)) {
        keep_invite(state, &Invite { used: true, ..invite.clone() }).await?;
        changed = true;
    }
    // In the team again after they went: "keep everything" is over.
    if crate::agreements::me(state).as_deref() == Some(me) && crate::team_past::keep_ends(held, &record, me) && crate::team_past::settle_keep_now(state, held) {
        keep_held(state, me, held).await?;
        changed = true;
    }
    // No longer in it, or it ended: what the agreement says then waits
    // until that is settled.
    Box::pin(crate::team_past::follow(state, me, held, &pieces, &record, &known, accepted)).await;
    // Settled: the Vault's own part, after which nothing more is written there.
    if Box::pin(crate::team_left::let_go(state, me, held, &pieces)).await? {
        return Ok(true);
    }
    if record.state.person(me).is_none() {
        // Someone who came in through the team's link places one thing: their own leaving.
        if sits_out(&record.state, me) && place_ready(state, me, &current, &pieces, &record, &known).await? {
            changed = true;
        }
        return Ok(changed);
    }
    note_stages(&record, me);
    // A device of theirs the team does not count signs nothing here: what
    // is theirs to say, hand over or write down is left to one that does.
    let counted = crate::phrase_keys::counts_in(state, &record.state, me);
    // A change that has every signature it needs goes into the history.
    if place_ready(state, me, &current, &pieces, &record, &known).await? {
        pieces = read(state, held).await?;
        (record, known) = pieces.read_timed(&held.team, &records)?;
        changed = true;
        if record.state.person(me).is_none() {
            return Ok(changed);
        }
    }
    // A change of this identity's own that the agreement says is shown to
    // the team first, and is not shown yet.
    let shows = if counted { to_show(&pieces, &record, &held.cleared, me, crate::agreements::now_ms()) } else { Vec::new() };
    for proposal in shows {
        log::info!("[team home] showing a change of this identity's own to the team");
        match say_at_once(state, &held.team, json!({ "act": "open", "shows": proposal.to_value() })).await {
            Ok(()) => {
                log::info!("[team home] shown");
                pieces = read(state, held).await?;
                (record, known) = pieces.read_timed(&held.team, &records)?;
                changed = true;
            }
            Err(why) => log::info!("[team home] a change was not shown to the team this round: {}", why),
        }
    }
    // This owner said they can act and another change went first: said
    // again, while the wait still stands.
    if let Some(start) = cancel_again(&pieces, &record, me).filter(|_| counted) {
        match propose(state, &held.team, json!({ "act": "replace_cancel", "start": start }), None).await {
            Ok(_) => {
                pieces = read(state, held).await?;
                (record, known) = pieces.read_timed(&held.team, &records)?;
                changed = true;
            }
            Err(why) => log::info!("[team home] a cancel that was set aside was not made again this round: {}", why),
        }
    }
    // A date the agreement sets, once this device's clock is past it.
    if let Some(event) = date_to_say(&pieces, &record, &known, me, crate::agreements::now_ms()).filter(|_| counted) {
        match propose(state, &held.team, json!({ "act": "happened", "event": event, "agreement": record.state.rules.hash }), None).await {
            Ok(_) => {
                pieces = read(state, held).await?;
                (record, known) = pieces.read_timed(&held.team, &records)?;
                changed = true;
            }
            Err(why) => log::info!("[team home] a date that has come was not said this round: {}", why),
        }
    }
    // The day a rule holds until, the same way.
    if let Some(rule) = end_to_say(&pieces, &record, &known, me, crate::agreements::now_ms()).filter(|_| counted) {
        match propose(state, &held.team, json!({ "act": "ended", "rule": rule }), None).await {
            Ok(_) => {
                pieces = read(state, held).await?;
                (record, known) = pieces.read_timed(&held.team, &records)?;
                changed = true;
            }
            Err(why) => log::info!("[team home] a rule's day that has come was not said this round: {}", why),
        }
    }
    // The team's own last day, or too few people for long enough, the same way.
    if let Some(rule) = team_end_to_say(&pieces, &record, &known, me, crate::agreements::now_ms()).filter(|_| counted) {
        match propose(state, &held.team, json!({ "act": "ended", "rule": rule }), None).await {
            Ok(_) => {
                pieces = read(state, held).await?;
                (record, known) = pieces.read_timed(&held.team, &records)?;
                changed = true;
            }
            Err(why) => log::info!("[team home] the team's end was not said this round: {}", why),
        }
    }
    // The day a person is in the team until, the same way.
    if let Some(member) = member_to_end(&pieces, &record, &known, me, crate::agreements::now_ms()).filter(|_| counted) {
        match propose(state, &held.team, json!({ "act": "end_member", "member": member }), None).await {
            Ok(_) => {
                pieces = read(state, held).await?;
                (record, known) = pieces.read_timed(&held.team, &records)?;
                changed = true;
            }
            Err(why) => log::info!("[team home] the day someone was in the team until was not said this round: {}", why),
        }
    }
    // A secret this identity holds goes on to whoever may use it now.
    match hand_secrets_on(state, me, &current, &pieces, &record.state).await {
        Ok(wrote) => changed |= wrote,
        Err(why) => log::info!("[team home] a secret was not handed on this round: {}", why),
    }
    // A change a wait or a date rests on gets its time from the nodes.
    Box::pin(crate::node_time::refresh(state)).await;
    match time_round(state, me, &current, &pieces, &record, &known).await {
        Ok(true) => {
            pieces = read(state, held).await?;
            (record, known) = pieces.read_timed(&held.team, &records)?;
            changed = true;
            note_stages(&record, me);
            if record.state.person(me).is_none() {
                return Ok(changed);
            }
        }
        Ok(false) => {}
        Err(why) => log::info!("[team home] times were not looked for this round: {}", why),
    }
    // Someone is no longer in the team: the home moves, made by one person.
    let makers = pieces.homes(&record, &known, &records);
    changed |= stand(state, me, resources, held, &mut current, &pieces, &record, &makers).await?;
    let want = makers.len() as u32;
    if let Some((Some(maker), cause)) = makers.last() {
        if *cause != current.cause && maker == me {
            let next = Secrets::derived(&crate::sealed::vault_data_key(state)?, &held.team, want, cause);
            let app_id = next.app_id();
            if held.take(next) {
                held.made.push(cause.clone());
                keep_held(state, me, held).await?;
                log::info!("[team home] {} moves to {}", current.app_id(), app_id);
                stand(state, me, resources, held, &mut current, &pieces, &record, &makers).await?;
                changed = true;
            }
        }
    }
    // A home this identity made for a change that lost its place: whoever
    // was not given it cannot read what was proposed there meanwhile. Only
    // once the team's home is the last the history names: into an older
    // one it would go to somebody who is out of the team.
    let lost = pieces.lost(&record, held.generations.iter().filter(|home| held.made_here(home)).map(|home| home.cause.as_str()));
    let left = !lost.is_empty() && makers.last().is_some_and(|(_, cause)| *cause == current.cause);
    if (held.made_here(&current) && current.generation > 1) || left {
        // The home this identity made holds the whole history, so someone
        // given only its key reads the team from its start.
        let here = Pieces::gather(read_one(state, &current, std::slice::from_ref(&current)).await?);
        let mut missing: Vec<Piece> = Vec::new();
        if here.founding.is_none() {
            missing.extend(pieces.founding.clone().map(Piece::Founding));
        }
        missing.extend(pieces.founding_signed.iter().filter(|record| !here.founding_signed.contains(record)).cloned().map(Piece::FoundingSigned));
        missing.extend(record.applied.iter().filter(|applied| !here.entries.contains(&applied.entry)).map(|applied| Piece::Entry(applied.entry.clone())));
        // With the times the history rests on, and the notes some of them
        // are about.
        if let Some(carried) = History::of(&pieces, &record) {
            missing.extend(carried.heads.iter().filter_map(head_of).filter(|head| !here.heads.contains(head)).map(Piece::Head));
            missing.extend(carried.timed.into_iter().filter(|timed| !here.timed.contains(timed)).map(Piece::Timed));
        }
        // What lost its place goes along, beside the history: something a
        // person made in an app may name it.
        missing.extend(pieces.beside(&record, &known, &here.aside, &records).into_iter().map(Piece::Aside));
        for (proposal, signatures) in pieces.waiting(&record) {
            let hash = proposal.hash();
            if !here.proposals.contains(&proposal) {
                missing.push(Piece::Proposal(proposal));
            }
            missing.extend(signatures.into_iter().filter(|signature| !here.signatures.iter().any(|(of, have)| *of == hash && have == signature)).map(|signature| Piece::Signature { proposal: hash.clone(), signature }));
        }
        // The secrets as they stand, with what was handed on: whoever
        // left keeps what they were given, and each secret then says so.
        let standing = crate::team_secrets::read(&record.state, &pieces.secrets, &pieces.secrets_shared, crate::agreements::now_ms(), &records);
        let carried = |piece: &Value| standing.iter().any(|secret| piece.get("name").and_then(Value::as_str) == Some(secret.name.as_str()) && piece.get("version").and_then(Value::as_u64) == Some(secret.version));
        missing.extend(pieces.secrets.iter().filter(|piece| carried(piece) && !here.secrets.contains(piece)).cloned().map(Piece::Secret));
        missing.extend(pieces.secrets_shared.iter().filter(|piece| carried(piece) && !here.secrets_shared.contains(piece)).cloned().map(Piece::SecretShared));
        for piece in &missing {
            write(state, &current, piece).await?;
        }
        changed |= !missing.is_empty();
        // And the home before it keeps one pointer, sealed with the new key.
        if held.made_here(&current) && current.generation > 1 && !pieces.moved.iter().any(|moved| moved.cause == current.cause) {
            if let Some(before) = makers.iter().rev().skip(1).find_map(|(_, cause)| held.generations.iter().find(|home| home.cause == *cause)) {
                write_in(state, before, &current, &Piece::Moved(current.clone())).await?;
                changed = true;
            }
        }
    }
    // Where the history stands, once a day, by this identity.
    let now = crate::agreements::now_ms();
    let noted = pieces.heads.iter().any(|head| head.signed.signer == me && head.head == record.state.head && head.signed.at.saturating_add(HEAD_EVERY_MS) > now && record.state.counts(&head.signed, &head.text(), &records).is_ok());
    if counted && record.state.number > 0 && !noted {
        let signed = sign_in(state, &record.state, me, &teams::head_text(&held.team, record.state.number, &record.state.head, me, now), now)?;
        write(state, &current, &Piece::Head(teams::Head { team: held.team.clone(), number: record.state.number, head: record.state.head.clone(), signed })).await?;
        changed = true;
    }
    // A person this identity invited gets the invite, with the history
    // they need to read the team before they answer.
    let mut invited = false;
    for (proposal, signatures) in pieces.waiting(&record) {
        let hash = proposal.hash();
        let teams::Act::Add { member, kind: teams::Kind::Person, .. } = &proposal.act else { continue };
        if proposal.by != me || record.state.member(member).is_some() || held.invited.contains(&hash) || signed_by_its_maker(&record.state, &proposal, &signatures, &records).is_err() {
            continue;
        }
        let Some(history) = History::of(&pieces, &record) else { continue };
        let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": INVITE_KIND, "team": held.team, "proposal": proposal.to_value(), "signatures": signatures.iter().filter(|signature| signature.holds_on(&proposal, &records).is_ok()).map(teams::Signature::to_value).collect::<Vec<_>>(), "history": history });
        match crate::delivery::leave(member, mail.to_string().as_bytes()).await {
            Ok(_) => {
                held.invited.push(hash);
                invited = true;
            }
            Err(why) => log::info!("[team home] an invite was not left in the mailbox (tried again next round): {}", why),
        }
    }
    // One it took back is sent once more, with the history that says so:
    // the invite then closes in the Vault of the person invited.
    for hash in held.invited.clone() {
        if held.closed.contains(&hash) || !was_taken_back(&record, &hash, me) {
            continue;
        }
        let Some(proposal) = pieces.proposals.iter().find(|proposal| proposal.by == me && proposal.hash() == hash) else { continue };
        let (teams::Act::Add { member, kind: teams::Kind::Person, .. }, Some(history)) = (&proposal.act, History::of(&pieces, &record)) else { continue };
        let signatures: Vec<Value> = pieces.signatures.iter().filter(|(of, signature)| *of == hash && signature.signer == me).map(|(_, signature)| signature.to_value()).collect();
        let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": INVITE_KIND, "team": held.team, "proposal": proposal.to_value(), "signatures": signatures, "history": history });
        match crate::delivery::leave(member, mail.to_string().as_bytes()).await {
            Ok(_) => {
                held.closed.push(hash);
                invited = true;
            }
            Err(why) => log::info!("[team home] an invite taken back was not left in the mailbox (tried again next round): {}", why),
        }
    }
    if invited {
        keep_held(state, me, held).await?;
        changed = true;
    }
    // What this identity made goes to every other person in the team, once
    // it is the home the history read here names last.
    let named = held.to_hand_over(&makers).is_some_and(|home| home.cause == current.cause);
    if counted && named && held.made_here(&current) {
        let history = History::of(&pieces, &record);
        let before = held.handed.len();
        for member in record.state.members.iter().filter(|member| matches!(member.kind, teams::Kind::Person | teams::Kind::ByLink) && member.did != me) {
            if held.handed_to(&current, &member.did) {
                continue;
            }
            let at = crate::agreements::now_ms();
            let signed = sign_hand_over(state, me, &current, at)?;
            match crate::delivery::leave(&member.did, &key_mail(crate::delivery::MAIL_FORMAT, &current, &signed, history.as_ref())).await {
                Ok(receipt) => held.handed.push(Handed { to: member.did.clone(), generation: current.generation, cause: current.cause.clone(), receipt, at }),
                Err(why) => log::info!("[team home] a key was not left in the mailbox (tried again next round): {}", why),
            }
        }
        if held.handed.len() != before {
            keep_held(state, me, held).await?;
            changed = true;
        }
    }
    // A computer that keeps copies gets the home's seed, and nothing else, from whoever added it.
    if counted && named && crate::team_keeper::hand_over(state, me, held, &current, &record).await? {
        keep_held(state, me, held).await?;
        changed = true;
    }
    Ok(changed)
}

/// Every placed change in a home by its hash: the point before it and its number.
type Chain = BTreeMap<String, (String, u64)>;

/// A Vault says a date has come, or looks for the time of a change that
/// rests on one, only once the date or the wait is over by this much on
/// its own clock: the nodes' clocks decide, and theirs may run behind.
const PLACE_TIMED_AFTER_MS: u64 = 15 * 60 * 1000;

/// How many days a wait to replace someone runs, as the library counts
/// it: where someone takes over their roles and the agreement says a
/// change that hands out trust is shown to the team first, never fewer
/// than those days.
fn replace_days(state: &teams::State, wait: &teams::Replacing) -> u32 {
    let notice = match state.rules.objection {
        teams::Objection::Holds { notice_days, .. } | teams::Objection::Stops { notice_days } if wait.takes.is_some() => notice_days,
        _ => 0,
    };
    wait.days.max(notice)
}

/// True for a change that needs a time from the nodes and whose date or
/// wait is over by this device's clock: its time is worth looking for.
fn due(state: &teams::State, known: &BTreeMap<String, u64>, proposal: &teams::Proposal, agreed: &[String], now: u64) -> bool {
    match &proposal.act {
        teams::Act::Happened { event, agreement } => *agreement == state.rules.hash && state.to_come().first().is_some_and(|stage| stage.id == *event && matches!(stage.when, teams::When::From(moment) if moment <= now) && state.due.is_none() && state.waits_for(stage).is_empty()),
        teams::Act::ReplaceFinish { start } => state.replacing.iter().find(|wait| wait.start == *start).and_then(|wait| known.get(&wait.entry).map(|began| began.saturating_add(u64::from(replace_days(state, wait)) * DAY_MS) <= now)).unwrap_or(false),
        teams::Act::EndTerm { .. } => false,
        // A leaving on notice: once the notice has stood for its days, while it can still be used.
        teams::Act::Leave => notice_due(state, known, &proposal.by, now),
        // Giving up a role that carries notice, the same.
        teams::Act::TakeRole { member, role } if gives_up_on_notice(state, proposal, member, role, agreed) => notice_due(state, known, &proposal.by, now),
        // The day a person is in the team until.
        teams::Act::EndMember { member, agreement } => *agreement == state.rules.hash && state.person(member).and_then(|person| person.until).is_some_and(|until| until < now),
        // A joining through a link is due at once, while the link is open in the history.
        teams::Act::Join { key, agreement, .. } => *agreement == state.rules.hash && state.links.iter().any(|link| link.key == *key && now <= link.until) && state.member(&proposal.by).is_none(),
        // The team's own last day, or too few people for the agreement's days.
        teams::Act::Ended { rule, agreement } if rule == teams::TEAM_ENDS_ON || rule == teams::TEAM_ENDS_BELOW => *agreement == state.rules.hash && team_end(state, known).is_some_and(|(of, at)| of == rule && at <= now),
        // The day a rule holds until.
        teams::Act::Ended { rule, agreement } => *agreement == state.rules.hash && state.rules.life_of(rule).and_then(|life| life.ends).is_some_and(|end| end.at <= now),
        // Shown to the team for its days.
        _ => shown_from(state, known, proposal, agreed).is_some_and(|ready| ready <= now),
    }
}

/// The changes that need a time, are due, and have every signature they
/// need: each is placed once its proposal's time is in the home. A change
/// that held, lost its place to another at the same moment and is in the
/// history nowhere is among them again: it is placed again with the
/// signatures it had, and nobody has to notice.
/// `margin` is how far past its date or wait a change must be to count.
pub(crate) fn timed_waiting(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, now: u64, margin: u64) -> Vec<(teams::Proposal, Vec<teams::Signature>)> {
    let state = &record.state;
    let lost = record.set_aside.iter().filter(|aside| aside.went_first.is_some()).filter(|aside| !record.applied.iter().any(|applied| applied.entry.proposal == aside.entry.proposal)).map(|aside| (aside.entry.proposal.clone(), aside.entry.signatures.clone()));
    let mut waiting: Vec<(teams::Proposal, Vec<teams::Signature>)> = Vec::new();
    for (proposal, signatures) in pieces.waiting(record).into_iter().chain(lost) {
        if proposal.team != state.team || proposal.open_until.is_some_and(|until| now > until) || waiting.iter().any(|(have, _)| *have == proposal) {
            continue;
        }
        let signatures = signatures_to_place(state, &proposal, signatures, now);
        let agreed: Vec<String> = signatures.iter().map(|signature| signature.signer.clone()).collect();
        if !needs_time(state, &proposal, &agreed) || !due(state, known, &proposal, &agreed, now.saturating_sub(margin)) {
            continue;
        }
        // What the history asks of whoever proposes it, so one that could
        // never stand is not waited for: a person in the team (for the end
        // of a wait, whoever began it or another owner), who has not taken
        // it back.
        let (hash, by) = (proposal.hash(), proposal.by.as_str());
        let may = match &proposal.act {
            // The history counts who signed the end of a wait; whoever proposes
            // it is a person in the team, or the person named who began it.
            teams::Act::ReplaceFinish { start } => state.replacing.iter().any(|wait| wait.start == *start && (wait.by == by || state.person(by).is_some())),
            // Whoever joins through a link proposes their own joining, from outside the team.
            teams::Act::Join { .. } => state.member(by).is_none(),
            _ => state.person(by).is_some(),
        };
        let made = record.applied.iter().any(|applied| applied.entry.proposal.hash() == hash);
        let taken_back = was_taken_back(record, &hash, by);
        if !may || made || taken_back {
            continue;
        }
        // Its proposer's own signature is among them: a proposal anyone
        // could have written in another's name is not on its way.
        if agreed.contains(&proposal.by) && has_its_number(state, &proposal, &agreed) {
            waiting.push((proposal, signatures));
        }
    }
    waiting
}

/// Places in the history each waiting change that has every signature it
/// needs, when this identity signed it last: one person places it, so two
/// Vaults do not place the same change twice. A change that was placed and
/// set aside is not placed again here; that is the person's to ask for.
///
/// A change that needs a time from the nodes (the end of a wait, a date
/// that has come) is placed when it would stand by this device's clock,
/// and is the last placed in its round: it stands for every reader once
/// the nodes have held it ([`time_round`]).
async fn place_ready(state: &Arc<AppState>, me: &str, current: &Secrets, pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>) -> Result<bool, String> {
    let records = flowsta_certificates::NoRecords;
    // Not by a device the team does not count: another of theirs places it.
    if !crate::phrase_keys::counts_in(state, &record.state, me) {
        return Ok(false);
    }
    let mut at_state = record.state.clone();
    let mut placed = false;
    // A change that rests on a time is placed once its proposal's time is
    // in the home, and so is one of those that lost its place.
    let again = timed_waiting(pieces, record, known, crate::agreements::now_ms(), 0).into_iter().filter(|(proposal, _)| pieces.entries.iter().any(|entry| entry.proposal == *proposal));
    for (proposal, signatures) in pieces.waiting(record).into_iter().chain(again) {
        let time = known.get(&proposal_about(&proposal.hash())).copied();
        let signatures = signatures_to_place(&at_state, &proposal, signatures, crate::agreements::now_ms());
        let agreed: Vec<String> = signatures.iter().map(|signature| signature.signer.clone()).collect();
        if needs_time(&at_state, &proposal, &agreed) && time.is_none() {
            continue;
        }
        // Not shown to the team yet, or held by an objection: not its turn.
        if matches!(at_state.showing(&proposal.act, &proposal.hash(), &agreed), teams::Showing::NotShown | teams::Showing::Stopped { .. }) {
            continue;
        }
        // Among the people in the team who signed (someone joining signs
        // too, and cannot reach the home): the last one places it. When
        // that has not happened ten minutes on, anyone in the team does;
        // the same change placed twice at one point is one change.
        let now = crate::agreements::now_ms();
        let last = signatures.iter().filter(|signature| at_state.person(&signature.signer).is_some()).max_by_key(|signature| (signature.at, signature.signer.clone()));
        let newest = signatures.iter().map(|signature| signature.at).max().unwrap_or(now);
        // A joining through a link is signed by nobody in the team: one
        // person's Vault places it, anyone's a little later. Someone who
        // came in through a link places their own leaving and nothing else.
        let own_leaving = proposal.by == me && matches!(proposal.act, teams::Act::Leave);
        // A person's leaving, and their word that they will leave, are placed by themselves.
        if proposal.by != me && (matches!(proposal.act, teams::Act::Leave | teams::Act::Notice { .. } | teams::Act::NoticeBack { .. }) || matches!(&proposal.act, teams::Act::TakeRole { member, .. } if *member == proposal.by)) {
            continue;
        }
        if sits_out(&at_state, me) && !own_leaving {
            continue;
        }
        let mine_to_place = last.is_some_and(|signature| signature.signer == me) || newest.saturating_add(PLACE_BY_ANYONE_AFTER_MS) < now || own_leaving || (matches!(proposal.act, teams::Act::Join { .. }) && joining_is_mine(&at_state, &proposal, me, now));
        if !mine_to_place || !has_its_number(&at_state, &proposal, &agreed) {
            continue;
        }
        let (hash, number) = (proposal.hash(), at_state.number + 1);
        let signed = sign_in(state, &at_state, me, &teams::place_text(&at_state.team, &teams::placed_as(&hash, &signatures), &at_state.head, number, me, now), now)?;
        let entry = teams::Entry { proposal, signatures, previous: at_state.head.clone(), number, placed: signed };
        let placed_as = entry.hash();
        // Only what the team's own rules take goes in.
        match teams::apply(&at_state, &entry, &records, &|about| if about == placed_as { time } else { known.get(about).copied() }) {
            Ok(next) => {
                write(state, current, &Piece::Entry(entry)).await?;
                // With this person's word for it at once: a change nobody
                // has vouched for yet loses to one placed beside it by
                // someone it takes out, who vouches for their own.
                if next.person(me).is_some() {
                    let signed = sign_as(state, me, &teams::head_text(&next.team, number, &placed_as, me, now), now)?;
                    write(state, current, &Piece::Head(teams::Head { team: next.team.clone(), number, head: placed_as, signed })).await?;
                }
                at_state = next;
                placed = true;
            }
            Err(why) => log::info!("[team home] a signed change does not apply yet: {}", why),
        }
    }
    Ok(placed)
}

/// The changes this identity proposed and signed that the team's
/// agreement says are shown to the team first, and that are not shown
/// now: its Vault shows each by itself, so proposing is one step for a
/// person. One shown before the agreement changed is among them again.
///
/// Not one already on its way to being shown, nor more than a person may
/// have shown at once.
pub(crate) fn to_show(pieces: &Pieces, record: &teams::Record, cleared: &[String], me: &str, now: u64) -> Vec<teams::Proposal> {
    let state = &record.state;
    // Nothing is shown first where the agreement states no objection rule, no notice of a removal and nobody to settle a tie.
    if state.ended || state.person(me).is_none() || (state.rules.objection == teams::Objection::Said && state.rules.removal_notice.is_none() && state.rules.tie_breaker.is_none()) {
        return Vec::new();
    }
    let waiting = pieces.waiting(record);
    // Only one this identity signed itself, dated no later than now: a
    // piece anyone wrote in its name holds nothing back.
    let on_its_way: Vec<String> = waiting.iter().filter(|(proposal, _)| proposal.by == me && proposal.at <= now && proposal.open_until.is_none_or(|until| now <= until)).filter_map(|(proposal, signatures)| match &proposal.act {
        teams::Act::Open { shows } if signatures_to_place(state, proposal, signatures.clone(), now).iter().any(|signature| signature.signer == me) => Some(shows.hash()),
        _ => None,
    }).collect();
    let room = teams::MAX_SHOWN_EACH.saturating_sub(state.shown.iter().filter(|shown| shown.by == me).count());
    let mut show = Vec::new();
    for (proposal, signatures) in waiting {
        let hash = proposal.hash();
        // One that keeps its place from before (an objection stands to it) takes no new room.
        let has_place = state.shown.iter().any(|shown| shown.proposal == hash);
        if (show.len() >= room && !has_place) || proposal.by != me || proposal.team != state.team || proposal.open_until.is_some_and(|until| now > until) || made_under_another(&proposal.act, state) || cleared.contains(&hash) || on_its_way.contains(&hash) {
            continue;
        }
        let taken_back = was_taken_back(record, &hash, me);
        let agreed: Vec<String> = signatures_to_place(state, &proposal, signatures, now).into_iter().map(|signature| signature.signer).collect();
        // One that stands at a tie is shown too: the days after which the tie can be settled count from its showing.
        let tied = state.at_a_tie(&proposal.act, &agreed) && !state.shown.iter().any(|shown| shown.proposal == hash && !shown.entry.is_empty());
        if !taken_back && agreed.iter().any(|signer| signer == me) && (state.showing(&proposal.act, &hash, &agreed) == teams::Showing::NotShown || tied) {
            show.push(proposal);
        }
    }
    show
}

/// Says what this identity thinks of a change that waits: support, a
/// concern or an objection, with words of their own or none. It is kept
/// beside the change and counts toward nothing; said again, the later
/// one stands.
pub(crate) async fn say_signal(state: &Arc<AppState>, team: &str, proposal: &str, says: &str, words: Option<String>) -> Result<(), String> {
    let (me, _, current, pieces, record) = open_team(state, team).await?;
    let says = teams::Says::parse(says).ok_or("Say support, concern or objection.")?;
    if sits_out(&record.state, &me) {
        return Err(sits_out_why(&record.state, &me).into());
    }
    if !pieces.waiting(&record).iter().any(|(waiting, _)| waiting.hash() == proposal) {
        return Err("That change is not waiting in this team: it was made already, or has not arrived here yet.".into());
    }
    let words = words.map(|words| words.trim().to_string()).filter(|words| !words.is_empty());
    let now = crate::agreements::now_ms();
    let signed = sign_in(state, &record.state, &me, &teams::signal_text(team, proposal, says, words.as_deref(), &me, now), now)?;
    // Read back as the library reads it, so words it would refuse are refused here.
    let signal = teams::Signal::from_value(&teams::Signal { team: team.to_string(), proposal: proposal.to_string(), says, words, signed }.to_value())?;
    write(state, &current, &Piece::Signal(signal)).await
}

/// What a person said they think of a waiting change, for a page.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct SignalOut {
    pub by: String,
    /// `support`, `concern` or `objection`.
    pub says: &'static str,
    pub words: Option<String>,
    pub at: u64,
}

/// The signals that stand on one waiting change, oldest first.
pub(crate) fn signals_out(pieces: &Pieces, state: &teams::State, proposal: &str, now: u64) -> Vec<SignalOut> {
    // Only the pieces about this change are checked: what is said of
    // changes long made costs nothing here.
    let about: Vec<teams::Signal> = pieces.signals.iter().filter(|signal| signal.proposal == proposal).cloned().collect();
    let mut out: Vec<SignalOut> = teams::signals(state, &about, now, &flowsta_certificates::NoRecords).into_iter().filter(|signal| signal.proposal == proposal).map(|signal| SignalOut { by: signal.signed.signer.clone(), says: signal.says.as_str(), words: signal.words.clone(), at: signal.signed.at }).collect();
    out.sort_by(|a, b| (a.at, &a.by).cmp(&(b.at, &b.by)));
    out
}

/// How long one person's own word about a shown change (showing it,
/// objecting, withdrawing) can still be placed. It goes into the history
/// at once or it is refused: nothing is left to be placed days later,
/// when it may no longer be what the person means.
const WORD_OPEN_MS: u64 = 5 * 60 * 1000;

/// Places one person's own word about a shown change in the team's
/// history now, as this identity. An error when it did not go in.
pub(crate) async fn say_at_once(state: &Arc<AppState>, team: &str, change: Value) -> Result<(), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let now = crate::agreements::now_ms();
    let value = json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": change, "by": me, "at": now, "open_until": now + WORD_OPEN_MS });
    // Nothing is written unless the history takes it as it stands now: a
    // word that was refused is never left in the home for later.
    {
        let (_, _, _, _, record) = open_team(state, team).await?;
        let proposal = teams::Proposal::from_value(&value)?;
        let hash = proposal.hash();
        let (at_state, number) = (&record.state, record.state.number + 1);
        let entry = teams::Entry { signatures: vec![sign_in(state, at_state, &me, &teams::sign_text(team, &hash, &me, now), now)?], previous: at_state.head.clone(), number, placed: sign_in(state, at_state, &me, &teams::place_text(team, &hash, &at_state.head, number, &me, now), now)?, proposal };
        teams::apply(at_state, &entry, &flowsta_certificates::NoRecords, &|_| None)?;
    }
    match Box::pin(propose_as_written(state, team, &value)).await? {
        (_, true) => Ok(()),
        (_, false) => Err("That did not go through just now. Try again in a moment.".into()),
    }
}

/// A date the team's agreement sets has come by this device's clock, and
/// nobody has said so yet: the stage to say it of. People do not have to
/// watch for the day; a Vault of someone in the team says it, and the
/// nodes' clocks then decide whether it has come.
///
/// Each Vault waits a time of its own past the date (up to half an hour,
/// from its identity and the stage), so the Vaults of a team do not all
/// say it at once. Not said again within a day of a change that said it.
pub(crate) fn date_to_say(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, now: u64) -> Option<String> {
    let state = &record.state;
    if state.ended || state.person(me).is_none() || pieces.holders.is_none() {
        return None;
    }
    // Stages come in the agreement's order: the next one to come is the
    // only one a date can bring now.
    let stage = state.to_come().into_iter().next()?;
    let teams::When::From(moment) = stage.when else { return None };
    // The history takes it only once nothing is waited for, and once.
    if state.due.is_some() || !state.waits_for(stage).is_empty() {
        return None;
    }
    let says_it = |act: &teams::Act| matches!(act, teams::Act::Happened { event, agreement } if *event == stage.id && *agreement == state.rules.hash);
    worth_saying(pieces, record, known, me, now, moment, &stage.id, &says_it).then(|| stage.id.clone())
}

/// The rule whose day has come and that this Vault should say so of
/// now: the earliest the agreement gives a day that has passed by this
/// device's clock, as [`date_to_say`] does for a stage.
pub(crate) fn end_to_say(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, now: u64) -> Option<String> {
    let state = &record.state;
    if state.ended || state.person(me).is_none() || pieces.holders.is_none() {
        return None;
    }
    let (rule, at) = state.rules.life.iter().filter_map(|(rule, life)| life.ends.map(|end| (rule, end.at))).min_by_key(|(_, at)| *at)?;
    let says_it = |act: &teams::Act| matches!(act, teams::Act::Ended { rule: of, agreement } if of == rule && *agreement == state.rules.hash);
    worth_saying(pieces, record, known, me, now, at, &format!("ends:{rule}"), &says_it).then(|| rule.clone())
}

/// When the team ends by itself as things stand, and by which rule: its
/// last day, or the day it will have had too few people for long enough
/// (known once the network's time for the change that left it so is),
/// whichever comes first.
pub(crate) fn team_end(state: &teams::State, known: &BTreeMap<String, u64>) -> Option<(&'static str, u64)> {
    let on = state.rules.team_ends.on.map(|on| (teams::TEAM_ENDS_ON, on));
    let below = state.rules.team_ends.below.and_then(|(_, days)| Some((teams::TEAM_ENDS_BELOW, known.get(&teams::since_key(state.below_since.as_ref()?))?.saturating_add(u64::from(days) * DAY_MS))));
    [on, below].into_iter().flatten().min_by_key(|(_, at)| *at)
}

/// The way the team has ended by itself that this Vault should say so of
/// now, as [`end_to_say`] does for a rule.
pub(crate) fn team_end_to_say(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, now: u64) -> Option<&'static str> {
    let state = &record.state;
    if state.ended || state.person(me).is_none() || sits_out(state, me) || pieces.holders.is_none() {
        return None;
    }
    let (rule, at) = team_end(state, known)?;
    let says_it = |act: &teams::Act| matches!(act, teams::Act::Ended { rule: of, agreement } if of == rule && *agreement == state.rules.hash);
    worth_saying(pieces, record, known, me, now, at, &format!("ends:{rule}"), &says_it).then_some(rule)
}

/// The person whose day in the team has come and that this Vault should
/// say so of now: the earliest such day that has passed by this device's
/// clock, as [`end_to_say`] does for a rule. Nobody the team could not go
/// on without: the history keeps them, and the page says what to do.
pub(crate) fn member_to_end(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, now: u64) -> Option<String> {
    let state = &record.state;
    if state.ended || state.person(me).is_none() || sits_out(state, me) || pieces.holders.is_none() {
        return None;
    }
    let (member, until) = state.members.iter().filter(|member| member.kind == teams::Kind::Person && state.goes_on_without(&member.did)).filter_map(|member| member.until.map(|until| (&member.did, until))).min_by_key(|(_, until)| *until)?;
    let says_it = |act: &teams::Act| matches!(act, teams::Act::EndMember { member: of, agreement } if of == member && *agreement == state.rules.hash);
    worth_saying(pieces, record, known, me, now, until, &format!("member:{member}"), &says_it).then(|| member.clone())
}

/// Whether this Vault says now that a moment the agreement sets has
/// come: well past it by this device's clock, at a time of its own so
/// that not every Vault speaks at once, and not said already.
#[allow(clippy::too_many_arguments)]
fn worth_saying(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, now: u64, moment: u64, key: &str, says_it: &dyn Fn(&teams::Act) -> bool) -> bool {
    use sha2::{Digest, Sha256};
    let state = &record.state;
    let own = Sha256::digest(format!("{me}:{key}").as_bytes());
    let later = u64::from(u16::from_be_bytes([own[0], own[1]])) % (30 * 60) * 1000;
    if now < moment.saturating_add(PLACE_TIMED_AFTER_MS).saturating_add(later) {
        return false;
    }
    // Said already and on its way: by someone in the team within the
    // hour, signed and waiting for its time (every Vault looks for that
    // time and places the change). Or said by this identity itself under
    // a day ago, whatever became of it: so each Vault says a date once a
    // day at most, and nothing another member writes makes it say it
    // more often, or never.
    let recent = |at: u64, within: u64| at <= now.saturating_add(PLACE_BY_ANYONE_AFTER_MS) && at.saturating_add(within) > now;
    let on_its_way = timed_waiting(pieces, record, known, now, 0).iter().any(|(proposal, _)| says_it(&proposal.act) && state.person(&proposal.by).is_some() && recent(proposal.at, 60 * 60 * 1000));
    let signed_by_me = |proposal: &teams::Proposal| {
        let hash = proposal.hash();
        let loose = pieces.signatures.iter().filter(|(of, _)| *of == hash).map(|(_, signature)| signature);
        let placed = pieces.entries.iter().filter(|entry| entry.proposal == *proposal).flat_map(|entry| entry.signatures.iter());
        loose.chain(placed).any(|signature| signature.signer == me && state.would_take(proposal, signature).is_ok())
    };
    let mine = pieces.proposals.iter().chain(pieces.entries.iter().map(|entry| &entry.proposal)).any(|proposal| proposal.by == me && says_it(&proposal.act) && proposal.team == state.team && recent(proposal.at, DAY_MS) && signed_by_me(proposal));
    !(on_its_way || mine)
}

/// The nodes are asked, and their words looked for, this often for one
/// thing: often while it is new and someone may be waiting for it, and
/// less often once the nodes have not answered for a while.
const TIME_SOUGHT_FIRST: std::time::Duration = std::time::Duration::from_secs(45);
const TIME_SOUGHT_LATER: std::time::Duration = std::time::Duration::from_secs(120);
const TIME_IS_NEW: std::time::Duration = std::time::Duration::from_secs(20 * 60);

/// One thing a time is looked for: when it was first, and when last.
struct Sought {
    about: String,
    first: std::time::Instant,
    last: std::time::Instant,
}

static TIME_SOUGHT: std::sync::Mutex<Vec<Sought>> = std::sync::Mutex::new(Vec::new());

/// Whether one thing is looked for now; if so, that it was is noted.
/// Something nobody looked for in an hour is forgotten, and starts anew.
fn seek_now(sought: &mut Vec<Sought>, about: &str, now: std::time::Instant) -> bool {
    sought.retain(|one| now.duration_since(one.last) < std::time::Duration::from_secs(60 * 60));
    let Some(one) = sought.iter_mut().find(|one| one.about == about) else {
        sought.push(Sought { about: about.to_string(), first: now, last: now });
        return true;
    };
    let every = if now.duration_since(one.first) < TIME_IS_NEW { TIME_SOUGHT_FIRST } else { TIME_SOUGHT_LATER };
    let look = now.duration_since(one.last) >= every;
    if look {
        one.last = now;
    }
    look
}

/// The most things one round gets a time for.
const TIMES_A_ROUND: usize = 4;

/// What this identity's Vault gets a time for in a team: the changes a
/// wait or a date rests on, by whoever placed them, or by anyone ten
/// minutes on; and its own first note that follows the start of a wait it
/// is no party to, which shows that someone else had seen the wait begin.
///
/// A change is one of these when it is in the history and has no time (the
/// start of a wait), or sits at the next point and would stand if the
/// nodes held it now (the end of a wait, a date said to have come). One
/// that was held too early is asked for again: a node's later word counts.
/// A change's "placed at" is its writer's word; one dated ahead of this
/// device's clock is anyone's to time.
pub(crate) fn times_wanted(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, now: u64) -> Vec<String> {
    let times = pieces.times();
    let chain = pieces.chain();
    let state = &record.state;
    let mut wanted: Vec<String> = Vec::new();
    // The start of a wait that is running and has no time yet.
    for entry in &pieces.entries {
        let hash = entry.hash();
        let here = record.applied.iter().any(|applied| applied.hash == hash) && (state.replacing.iter().any(|wait| wait.entry == hash) || state.shown.iter().any(|shown| shown.entry == hash) || state.notices.iter().any(|(_, since)| *since == hash) || state.below_since.as_deref() == Some(hash.as_str())) && !times.contains_key(&hash);
        let mine = entry.placed.signer == me || entry.placed.at.saturating_add(PLACE_BY_ANYONE_AFTER_MS) < now || entry.placed.at > now.saturating_add(PLACE_BY_ANYONE_AFTER_MS);
        if here && mine {
            wanted.push(hash);
        }
    }
    // A change that waits for its time, until it is in the history: its
    // proposer's Vault looks for it, anyone's after ten minutes.
    // Not once the time it has is enough: it is then placed, or never is.
    let mut first: Vec<String> = Vec::new();
    for (proposal, signatures) in timed_waiting(pieces, record, known, now, PLACE_TIMED_AFTER_MS) {
        let about = proposal_about(&proposal.hash());
        let agreed: Vec<String> = signatures.iter().map(|signature| signature.signer.clone()).collect();
        if known.get(&about).is_some_and(|time| due(state, known, &proposal, &agreed, *time)) {
            continue;
        }
        if proposal.by == me {
            first.push(about);
        } else if matches!(proposal.act, teams::Act::Join { .. }) {
            // Its proposer is outside the team and cannot look for it:
            // one person's Vault does, anyone's a little later.
            if joining_is_mine(state, &proposal, me, now) {
                wanted.push(about);
            }
        } else if proposal.at.saturating_add(PLACE_BY_ANYONE_AFTER_MS) < now || proposal.at > now.saturating_add(PLACE_BY_ANYONE_AFTER_MS) {
            wanted.push(about);
        }
    }
    // The owner it is about too: where nobody else was in the team when
    // it began, theirs is the note the wait counts from.
    // A change someone else showed to the team, too, until one person's
    // note has given its showing a start: one is enough.
    let waits = state.replacing.iter().filter(|wait| wait.by != me).map(|wait| &wait.entry);
    let shows = state.shown.iter().filter(|shown| shown.by != me && !known.contains_key(&shown.entry)).map(|shown| &shown.entry);
    // And a count of days that starts at a change: someone's notice
    // before leaving, or the team falling below its number of people.
    let notices = state.notices.iter().map(|(_, since)| since).filter(|since| !known.contains_key(since.as_str()));
    let too_few = state.below_since.iter().filter(|since| !known.contains_key(&teams::since_key(since)));
    for began in waits.chain(shows).chain(notices).chain(too_few) {
        let Some(start) = pieces.entries.iter().find(|entry| entry.hash() == *began) else { continue };
        // For these two every person's note counts, their own included;
        // nobody else's does.
        if !matches!(start.proposal.act, teams::Act::ReplaceStart { .. } | teams::Act::Open { .. }) && state.person(me).is_none() {
            continue;
        }
        let mine: Vec<&teams::Head> = pieces.heads.iter().filter(|head| head.signed.signer == me && head.team == state.team && pieces.follows(&chain, head, began, start.number)).filter(|head| state.counts(&head.signed, &head.text(), &flowsta_certificates::NoRecords).is_ok()).collect();
        if mine.iter().any(|head| times.contains_key(&head_about(head))) {
            continue;
        }
        if let Some(first) = mine.into_iter().min_by_key(|head| head.signed.at) {
            wanted.push(head_about(first));
        }
    }
    // This identity's own changes first: nothing others write crowds them out.
    first.sort();
    wanted.sort();
    first.extend(wanted);
    first.dedup();
    first.truncate(TIMES_A_ROUND);
    first
}

/// Gets a time from the nodes for what this Vault should ([`times_wanted`]),
/// and leaves each proof in the team's home. True when one was left.
async fn time_round(state: &Arc<AppState>, me: &str, current: &Secrets, pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>) -> Result<bool, String> {
    let Some(holders) = pieces.holders.clone() else { return Ok(false) };
    let mut left = false;
    let have = pieces.words(&holders);
    for about in times_wanted(pieces, record, known, me, crate::agreements::now_ms()) {
        if !seek_now(&mut TIME_SOUGHT.lock().unwrap(), &about, std::time::Instant::now()) {
            continue;
        }
        match time_one(state, current, &holders, &about, have.get(&about).map(Vec::as_slice).unwrap_or_default()).await {
            Ok(found) => left |= found,
            Err(why) => log::info!("[team home] a time was not found this round: {}", why),
        }
    }
    Ok(left)
}

/// One thing's time: sealed at once, the nodes asked to hold the seal's
/// record, and, once as many as must agree have, the whole proof left in
/// the home.
///
/// `have` are the words the home already holds for it. A proof is left
/// only when it changes the time read (the first, or a node's later
/// word); otherwise the nodes are asked again, and hold it again in time.
async fn time_one(state: &Arc<AppState>, current: &Secrets, holders: &crate::node_time::Holders, about: &str, have: &[([u8; 32], u64)]) -> Result<bool, String> {
    use holochain_types_07::prelude::ActionHash;
    let Some(thing) = crate::seals::seal_at_once(state, "team-time", about, &crate::node_time::sealed_for(about)).await? else { return Ok(false) };
    let record = hex::decode(&thing.record).ok().and_then(|bytes| ActionHash::try_from_raw_39(bytes).ok()).ok_or("a seal's record does not read")?;
    let root: [u8; 32] = hex::decode(&thing.root).ok().and_then(|bytes| bytes.try_into().ok()).ok_or("a seal's root does not read")?;
    let Some(seal) = crate::node_time::seal_view(state, &record, &root).await? else { return Ok(false) };
    let written_at = crate::node_time::checked(&seal, crate::node_time::SEAL_ENTRY)?.written_at;
    let words = crate::node_time::words(state, holders, &record, written_at).await?;
    let timed = crate::node_time::Timed { about: about.to_string(), proof: thing.proof.clone(), seal: crate::node_time::Shown::of(&seal).ok_or("a seal came without its entry")?, held: words.iter().filter_map(crate::node_time::Shown::of).collect() };
    let with: Vec<([u8; 32], u64)> = have.iter().copied().chain(timed.words(holders)).collect();
    let (before, after) = (crate::node_time::agreed(have, holders), crate::node_time::agreed(&with, holders));
    if after.is_none() || after == before {
        crate::node_time::ask(state, holders, &[record]).await?;
        return Ok(false);
    }
    write(state, current, &Piece::Timed(timed)).await?;
    Ok(true)
}

/// This identity and a team's name, when it is in the team.
pub(crate) async fn title_for(state: &Arc<AppState>, team: &str) -> Result<(String, String), String> {
    let (me, _, _, _, record) = open_team(state, team).await?;
    Ok((me, record.state.rules.title.clone()))
}

/// The team as held here, for a change this identity is about to make.
pub(crate) async fn open_team(state: &Arc<AppState>, team: &str) -> Result<(String, Held, Secrets, Pieces, teams::Record), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let held = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team).ok_or(NOT_HELD)?;
    let pieces = read(state, &held).await?;
    let record = pieces.read(team, &flowsta_certificates::NoRecords)?;
    // Someone who came in through the team's link is in it too: they read it, and may leave.
    if !record.state.member(&me).is_some_and(|mine| matches!(mine.kind, teams::Kind::Person | teams::Kind::ByLink)) {
        return Err(NOT_IN_IT.into());
    }
    let current = held.current_by(&pieces, &record).ok_or(if record.state.ended { HAS_ENDED } else { "This team has no home here yet." })?;
    Ok((me, held, current, pieces, record))
}

const NOT_HELD: &str = "This Vault holds no team by that id.";
const NOT_IN_IT: &str = "You are not in this team.";
const HAS_ENDED: &str = "This team has ended.";

/// True where [`open_team`] says that this person takes no part in the team,
/// and not that it can't be read just now.
pub(crate) fn not_in_it(why: &str) -> bool {
    [NOT_HELD, NOT_IN_IT, HAS_ENDED].contains(&why)
}

const BY_LINK_WAITS: &str = "You joined with the team's link, so you take no part in its changes until the team gives you a role.";

const SUSPENDED_WAITS: &str = "The team suspended you, so you take no part in it until the team lifts that. You can still leave.";

/// Someone who takes no part in the team's changes: they came in through
/// its link and hold no role the team gave, or the team suspended them.
fn sits_out(state: &teams::State, me: &str) -> bool {
    by_link(state, me) || state.is_suspended(me)
}

fn sits_out_why(state: &teams::State, me: &str) -> &'static str {
    if state.is_suspended(me) { SUSPENDED_WAITS } else { BY_LINK_WAITS }
}

/// Someone who came in through the team's link and has been given no role since.
fn by_link(state: &teams::State, me: &str) -> bool {
    state.member(me).is_some_and(|mine| mine.kind == teams::Kind::ByLink)
}

/// How long a joining through a link waits for the one person whose Vault sees to it.
const JOIN_BY_ANYONE_AFTER_MS: u64 = 2 * 60 * 1000;

/// Whether this person's Vault sees to a joining through a link now
/// (gets its time, places it): one person's, the same for every reader,
/// so a stranger's joining does not set every Vault in the team to work
/// at once; anyone's two minutes on, should that person be away.
pub(crate) fn joining_is_mine(state: &teams::State, proposal: &teams::Proposal, me: &str, now: u64) -> bool {
    use sha2::{Digest, Sha256};
    let hash = proposal.hash();
    let order = |did: &str| Sha256::digest(format!("{did}:{hash}").as_bytes()).to_vec();
    let first = state.members.iter().filter(|member| member.kind == teams::Kind::Person && member.away.is_none()).map(|member| member.did.as_str()).min_by_key(|did| order(did));
    first == Some(me) || proposal.at.saturating_add(JOIN_BY_ANYONE_AFTER_MS) < now || proposal.at > now.saturating_add(PLACE_BY_ANYONE_AFTER_MS)
}

/// Proposes a change to a team as this identity, signs it, and places it
/// at once when it needs nobody else. `change` is the change as the team
/// library writes it (`{"act": "remove", "member": ...}`). Gives the
/// proposal's hash and whether it is in the history.
pub(crate) async fn propose(state: &Arc<AppState>, team: &str, change: Value, note: Option<String>) -> Result<(String, bool), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let mut change = change;
    // Someone added, a role given and an AI's renewal name the version of
    // the agreement they are made under; a resume names where the team
    // stood when it was written, so it lifts the pause its signer saw.
    if let Some((field, _)) = names(&change) {
        let (_, _, _, _, record) = open_team(state, team).await?;
        change[field] = json!(if field == "since" { &record.state.asks_from } else { &record.state.rules.hash });
    }
    // Someone outside the team whom a new version names to act for it is
    // named with the key from their recovery phrase.
    if change["act"] == "change_agreement" {
        let (_, _, _, _, record) = open_team(state, team).await?;
        change["document"] = crate::phrase_keys::with_those_named(state, change["document"].take(), &|did| record.state.keys_of(did).is_some()).await?;
    }
    let mut value = json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": change, "by": me, "at": crate::agreements::now_ms() });
    if let Some(note) = note.filter(|note| !note.trim().is_empty()) {
        value["note"] = json!(note);
    }
    // Leave, pressed on this device: written down before it is placed, so
    // that this device knows it as its own even if it stops here.
    if value["change"]["act"] == "leave" {
        if let Ok(proposal) = teams::Proposal::from_value(&value) {
            crate::team_past::pressed(state, &proposal.hash());
        }
    }
    propose_as_written(state, team, &value).await
}

fn holds_role(state: &teams::State, member: &str, role: &str) -> bool {
    state.member(member).is_some_and(|one| one.roles.iter().any(|have| have == role))
}

/// The field a change still has to name before it is signed, and for
/// what: `agreement`, the version it is made under, or `since`, where
/// the team stood when a resume was written.
fn names(change: &Value) -> Option<(&'static str, &'static str)> {
    let (field, act) = match change["act"].as_str()? {
        "add" => ("agreement", "add"),
        "give_role" => ("agreement", "give_role"),
        "renew_ai" => ("agreement", "renew_ai"),
        "replace_start" => ("agreement", "replace_start"),
        "open_link" => ("agreement", "open_link"),
        "ended" => ("agreement", "ended"),
        "renew_member" => ("agreement", "renew_member"),
        "suspend" => ("agreement", "suspend"),
        "notice" => ("agreement", "notice"),
        "notice_back" => ("agreement", "notice_back"),
        "unsuspend" => ("agreement", "unsuspend"),
        "end_member" => ("agreement", "end_member"),
        "ask_again" => ("agreement", "ask_again"),
        "looked" => ("agreement", "looked"),
        "resume_ai" => ("since", "resume_ai"),
        "resume_tool" => ("since", "resume_tool"),
        _ => return None,
    };
    change.get(field).is_none().then_some((field, act))
}

/// The version of its agreement a team is under now, as its hash.
pub(crate) async fn agreement_of(state: &Arc<AppState>, team: &str) -> Result<String, String> {
    let (_, _, _, _, record) = open_team(state, team).await?;
    Ok(record.state.rules.hash.clone())
}

/// Proposes a change written earlier, word for word, so it has the hash
/// it had then: an invite by email fixes its change when it is sent.
pub(crate) async fn propose_as_written(state: &Arc<AppState>, team: &str, value: &Value) -> Result<(String, bool), String> {
    let (me, held, current, pieces, record) = open_team(state, team).await?;
    let proposal = teams::Proposal::from_value(value)?;
    if proposal.by != me || proposal.team != team {
        return Err("That change was written by someone else, or for another team.".into());
    }
    if record.state.ended {
        return Err("The team has ended.".into());
    }
    // The history takes one change from them: their own leaving.
    if sits_out(&record.state, &me) && !matches!(proposal.act, teams::Act::Leave) {
        return Err(sits_out_why(&record.state, &me).into());
    }
    // The history refuses it however many sign, so it would wait for good.
    if matches!(&proposal.act, teams::Act::GiveRole { member, role, .. } if holds_role(&record.state, member, role)) {
        return Err("They already hold that role.".into());
    }
    // A leaving that waits on notice never given would wait for good.
    let gives_up = matches!(&proposal.act, teams::Act::TakeRole { member, role } if gives_up_on_notice(&record.state, &proposal, member, role, std::slice::from_ref(&me)));
    if gives_up && record.state.notice_of(&me).is_none() {
        let days = record.state.owes_notice(&me).unwrap_or(0);
        return Err(format!("This team's agreement asks for {days} days of notice before you give up this role. Say you will leave first; you can then give it up after {days} days, or sooner if the people who could remove you agree."));
    }
    // Nor is a role given up on notice that the team's rules would keep with them anyway.
    if let (true, teams::Act::TakeRole { role, .. }, Some(holder)) = (gives_up, &proposal.act, record.state.member(&me)) {
        if holder.roles.len() == 1 {
            return Err("That is the only role you hold. Take another role first, or leave the team.".into());
        }
        if holder.roles.iter().filter(|have| *have != role).all(|left| record.state.rules.term(left).is_some_and(|term| term.lapses)) {
            return Err("Every role you would have left ends by itself when its time is up, and an only role is never taken that way. Keep another role, or leave the team.".into());
        }
    }
    if matches!(proposal.act, teams::Act::Leave) && leaves_on_notice(&record.state, &proposal, std::slice::from_ref(&me)) && record.state.notice_of(&me).is_none() {
        let days = record.state.owes_notice(&me).unwrap_or(0);
        return Err(format!("This team's agreement asks for {days} days of notice before you leave. Say you will leave first; you can then leave after {days} days, or sooner if the people who could remove you agree."));
    }
    // A pause by someone who may not make it would wait for good.
    if crate::pause_asks::not_theirs_to_pause(&record.state, &proposal.act, &me) {
        return Err("You cannot pause this. Ask someone who can.".into());
    }
    // The end of a wait is not written before the wait is over: once
    // written it is placed by itself when its time is found.
    if matches!(proposal.act, teams::Act::ReplaceFinish { .. }) {
        let (timed, known) = pieces.read_timed(team, &flowsta_certificates::NoRecords)?;
        if !due(&timed.state, &known, &proposal, &[], crate::agreements::now_ms()) {
            return Err("The wait is not over yet.".into());
        }
    }
    // A new version nobody's Vault would show is not put before the team.
    if let teams::Act::ChangeAgreement { document, .. } = &proposal.act {
        if current_agreement(&pieces, &record).is_none_or(|stands| shown_change(&stands, Some(&record.state), document).unreadable) {
            return Err("This new version of the team's agreement was written another way, so Flowsta Vault cannot show what it changes and does not sign it.".into());
        }
    }
    let hash = proposal.hash();
    // A change this one signature is enough for, and that the team's
    // rules refuse all the same, would wait for good: say why now,
    // before anything is written.
    let alone = [me.clone()];
    if !needs_time(&record.state, &proposal, &alone) && record.state.showing(&proposal.act, &hash, &alone) == teams::Showing::Free && has_its_number(&record.state, &proposal, &alone) {
        let now = crate::agreements::now_ms().max(proposal.at);
        let signature = sign_in(state, &record.state, &me, &teams::sign_text(team, &hash, &me, now), now)?;
        let number = record.state.number + 1;
        let placed = sign_in(state, &record.state, &me, &teams::place_text(team, &hash, &record.state.head, number, &me, now), now)?;
        let entry = teams::Entry { proposal: proposal.clone(), signatures: vec![signature], previous: record.state.head.clone(), number, placed };
        if let Err(why) = teams::apply(&record.state, &entry, &flowsta_certificates::NoRecords, &|_| None) {
            return Err(why);
        }
    }
    if pieces.proposals.iter().any(|have| have.hash() == hash) {
        let placed = sign_change(state, team, &hash).await?;
        return Ok((hash, placed));
    }
    // Signed before either is written, and both written one after the other:
    // where this device can't sign, no change is left without its signature.
    let signature = signed_now(state, &me, &pieces, &record, &proposal)?;
    write(state, &current, &Piece::Proposal(proposal)).await.map_err(not_written)?;
    let placed = write_and_place(state, &me, &held, &current, &hash, signature).await?;
    Ok((hash, placed))
}

/// What an error begins with when a change or its signature could not be
/// written just now. Nothing about the change is wrong.
const NOT_WRITTEN: &str = "That could not be written just now. Try again in a moment.";

fn not_written(why: String) -> String {
    log::warn!("[team home] a change was not written: {}", why);
    NOT_WRITTEN.to_string()
}

/// True for a reason a change was not made that passes by itself. Where a part
/// of it may be written already, only the very same change is made again
/// (`same`): another one each time would leave one more behind.
pub(crate) fn passes(why: &str, same: bool) -> bool {
    [LOCKED, NOT_REGISTERED].contains(&why) || (same && why == NOT_WRITTEN)
}

/// This identity's signature on a change that waits, where it may sign it.
fn signed_now(state: &Arc<AppState>, me: &str, pieces: &Pieces, record: &teams::Record, found: &teams::Proposal) -> Result<teams::Signature, String> {
    if sits_out(&record.state, me) && !(found.by == me && matches!(found.act, teams::Act::Leave)) {
        return Err(sits_out_why(&record.state, me).into());
    }
    if made_under_another(&found.act, &record.state) {
        return Err("The team's agreement changed since this was proposed. It has to be proposed again.".into());
    }
    // A new version of the agreement is signed only when what it changes can be shown.
    if let teams::Act::ChangeAgreement { document, .. } = &found.act {
        if current_agreement(pieces, record).is_none_or(|stands| shown_change(&stands, Some(&record.state), document).unreadable) {
            return Err("This new version of the team's agreement was written another way, so Flowsta Vault cannot show what it changes and does not sign it.".into());
        }
    }
    let now = crate::agreements::now_ms().max(found.at);
    if found.open_until.is_some_and(|until| now > until) {
        return Err("This change is no longer open.".into());
    }
    sign_in(state, &record.state, me, &teams::sign_text(&found.team, &found.hash(), me, now), now)
}

/// Writes this identity's signature beside a change, and places the change
/// when that completed it.
async fn write_and_place(state: &Arc<AppState>, me: &str, held: &Held, current: &Secrets, proposal: &str, signature: teams::Signature) -> Result<bool, String> {
    write(state, current, &Piece::Signature { proposal: proposal.to_string(), signature }).await.map_err(not_written)?;
    let pieces = read(state, held).await?;
    let (record, known) = pieces.read_timed(&held.team, &flowsta_certificates::NoRecords)?;
    place_ready(state, me, current, &pieces, &record, &known).await
}

/// Takes a change of this identity's own off its list, once the team's
/// agreement changed and it can no longer be made. Nothing in the team
/// changes: nobody else was shown it.
pub(crate) async fn clear_change(state: &Arc<AppState>, team: &str, proposal: &str) -> Result<(), String> {
    let (me, mut held, _, pieces, record) = open_team(state, team).await?;
    let waiting = pieces.waiting(&record);
    let (found, _) = waiting.iter().find(|(waiting, _)| waiting.hash() == proposal).ok_or("That change is not waiting in this team.")?;
    if !may_clear(found, &record.state, &me) {
        return Err("Only a change of your own that can no longer be made is taken off the list.".into());
    }
    if !held.cleared.iter().any(|hash| hash == proposal) {
        held.cleared.push(proposal.to_string());
        keep_held(state, &me, &held).await?;
    }
    Ok(())
}

/// Notes that this person has looked at who can be a member. Theirs alone:
/// nothing in the team changes, and each person who removes people has
/// their own reminder.
pub(crate) async fn members_looked(state: &Arc<AppState>, team: &str) -> Result<(), String> {
    let (me, mut held, _, _, _) = open_team(state, team).await?;
    held.looked_at = Some(crate::agreements::now_ms());
    keep_held(state, &me, &held).await
}

/// A month, near enough for a reminder.
const MONTH_MS: u64 = 365 * DAY_MS / 12;

/// Whether the months the agreement says have gone by since it came to
/// say who can be a member, or since this person last looked.
fn time_to_look(pieces: &Pieces, record: &teams::Record, looked: Option<u64>, now: u64) -> bool {
    let Some(months) = record.state.rules.who_can_be.as_ref().and_then(|who| who.again_every_months) else { return false };
    let says = |document: &Value| teams::rules(document).ok().and_then(|(rules, _)| rules.who_can_be);
    let (mut stands, mut since) = pieces.founding.as_ref().map(|founding| (says(founding), founding["made_at"].as_str().and_then(crate::team_rules::day_start).unwrap_or(now))).unwrap_or((None, now));
    for applied in &record.applied {
        if let teams::Act::ChangeAgreement { document, .. } = &applied.entry.proposal.act {
            let then = says(document);
            if then != stands {
                (stands, since) = (then, applied.entry.proposal.at);
            }
        }
    }
    now >= looked.unwrap_or(0).max(since).saturating_add(u64::from(months) * MONTH_MS)
}

/// True for a change `me` proposed that the agreement has moved on from.
fn may_clear(proposal: &teams::Proposal, state: &teams::State, me: &str) -> bool {
    proposal.by == me && made_under_another(&proposal.act, state)
}

/// The team's history as mail carries it, as this Vault reads it now.
pub(crate) async fn history_for(state: &Arc<AppState>, team: &str) -> Option<History> {
    let (_, _, _, pieces, record) = open_team(state, team).await.ok()?;
    History::of(&pieces, &record)
}

/// Signs a proposed change as this identity. True when that completed it
/// and it went into the history.
pub(crate) async fn sign_change(state: &Arc<AppState>, team: &str, proposal: &str) -> Result<bool, String> {
    let (me, held, current, pieces, record) = open_team(state, team).await?;
    let (found, _) = pieces.waiting(&record).into_iter().find(|(waiting, _)| waiting.hash() == proposal).ok_or("That change is not waiting in this team: it was made already, or has not arrived here yet.")?;
    if has_signed(&record.state, &found, &me, &pieces.signatures) {
        return Err(SIGNED_ALREADY.into());
    }
    let signature = signed_now(state, &me, &pieces, &record, &found)?;
    write_and_place(state, &me, &held, &current, proposal, signature).await
}

pub(crate) const SIGNED_ALREADY: &str = "You signed this change already.";

/// One team as this Vault holds it, for a page or a test: read from the
/// home, with the founding agreement this identity holds as a fallback
/// while the home is still empty here.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct TeamOut {
    /// The identity reading it.
    pub me: String,
    /// Invites this person emailed that nobody has opened yet.
    pub emailed: Vec<crate::email_invites::EmailedOut>,
    pub team: String,
    pub title: String,
    pub generation: u32,
    pub app_id: String,
    /// The home answers on this device.
    pub home: bool,
    /// The home holds the founding agreement.
    pub founding_in_home: bool,
    pub founding_signatures_in_home: usize,
    pub members: Vec<String>,
    pub handed_to: Vec<String>,
    /// Why the history does not read yet, when it does not.
    pub waiting: Option<String>,
    /// This identity is in the team, by the history held here.
    pub in_team: bool,
    pub ended: bool,
    /// How many changes the history holds.
    pub number: u64,
    /// The generations of the home this identity made.
    pub made: Vec<u32>,
    /// How many notes on where the history stands are read here.
    pub heads: usize,
    /// The changes proposed and not in the history.
    pub changes: Vec<ChangeOut>,
    /// How the team works with tools and AIs, once its history reads.
    pub works: Option<WorksOut>,
    /// Each member with the roles they hold.
    pub people: Vec<MemberOut>,
    /// What this identity may do in the team, as the library names it (`add_member`, `remove_member`, ...).
    pub i_may: Vec<&'static str>,
    /// The roles this identity may invite someone to: none above its own.
    pub can_invite_as: Vec<String>,
    /// What the agreement says about leaving, being removed and the team ending.
    pub keeping: Option<KeepingOut>,
    /// Every role the agreement names.
    pub roles: Vec<String>,
    /// The roles the agreement says are held until a date, each with
    /// that moment in milliseconds since 1970.
    pub held_until: Vec<HeldUntilOut>,
    /// How many days one renewal keeps an AI in the team.
    pub ai_days: u32,
    /// How many days before a rule's or a role's day those who can change the agreement are reminded.
    pub remind_days: u32,
    /// The days a removal of a person is shown to the team first, where the agreement says so.
    pub removal_notice_days: Option<u32>,
    /// Who can be a member, in the team's own words, where the agreement says.
    pub who_can_be: Option<String>,
    /// It is time for this person, who can remove people, to look again at who meets that.
    pub look_at_members: bool,
    /// The secrets this person can set whose value nobody changed for a year.
    pub old_secrets: Vec<OldSecret>,
    /// Who settles a tie, where the agreement names someone, and after how many days shown.
    pub tie_breaker: Option<TieOut>,
    /// When the team ends by itself, where the agreement says it does.
    pub team_ends: Option<TeamEndsOut>,
    /// The days of notice the agreement asks of this identity before leaving, if any.
    pub i_owe_notice: Option<u32>,
    /// Who said they will leave, and from when they can (once the network's time for it is known).
    pub notices: Vec<NoticeOut>,
    /// The rules the agreement gives a day they hold until, soonest first.
    pub ends: Vec<EndOut>,
    /// Asking for the agreement to be looked at again, where it takes asks.
    pub look: Option<LookOut>,
    /// What the team calls itself, in its own word, when its agreement says.
    pub is_a: Option<String>,
    /// The roles this identity may give or take away: none above its own.
    pub can_give: Vec<String>,
    /// The changes in the team's history, newest first.
    pub history: Vec<HistoryOut>,
    /// What the agreement says changes later, in its order.
    pub later: Vec<LaterOut>,
    /// The asks to pause something that wait for this identity.
    pub pause_asks: Vec<crate::pause_asks::PauseAskOut>,
    /// The changes placed that wait for their time from the network's nodes.
    pub timing: Vec<TimingOut>,
    /// The waits to replace an owner who cannot act that have begun.
    pub replacing: Vec<ReplacingOut>,
    /// The owners this identity may begin to replace, should they be
    /// unable to act, and after how many days someone takes over.
    pub can_replace: Vec<String>,
    pub replace_after_days: Option<u32>,
    /// Of those, the people for whom the rest of the team decide, nobody
    /// else who runs it being left: they name who takes over, after
    /// this many days.
    pub replace_names: Vec<String>,
    pub replace_names_after_days: Option<u32>,
    /// Who the agreement names to take over, where it names someone.
    pub replace_takes: Option<String>,
    /// The roles with fewer holders than the agreement says the team
    /// needs, each with how many more.
    pub short: Vec<ShortOut>,
    /// Where this person is no longer in it, or it ended: what stays, what
    /// comes off this device, and when.
    pub left: Option<crate::team_left::LeftOut>,
    /// Another of this person's devices let go of it, and what it kept of
    /// the history does not read here: nothing is known of when or why.
    pub left_unread: bool,
    /// For each app the team has that is connected here: whether it can
    /// take the team's data off a device.
    pub apps_remove: BTreeMap<String, bool>,
}

/// A role the team needs more people in.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ShortOut {
    pub role: String,
    pub more: u32,
}

/// A change that is placed and does nothing yet: the network's nodes have
/// not given it a time.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct TimingOut {
    /// The change's name in the library: `replace_finish` or `happened`.
    pub act: &'static str,
    pub by: String,
    pub placed_at: u64,
    /// The stage a `happened` names.
    pub event: Option<String>,
    /// The wait a `replace_finish` ends, by the change that began it.
    pub start: Option<String>,
}

/// A wait to replace an owner who cannot act.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ReplacingOut {
    /// The change that began it, which the change that ends it names.
    pub start: String,
    pub owner: String,
    pub takes: Option<String>,
    pub by: String,
    pub days: u32,
    /// When the wait began, once that is known: the nodes held the start,
    /// and someone other than the two concerned has seen it.
    pub began: Option<u64>,
    /// When it is over, counted from there.
    pub over_at: Option<u64>,
    /// This identity may end it once it is over, or, being the owner in
    /// question, cancel it by acting.
    pub i_may_finish: bool,
    pub i_may_cancel: bool,
    /// Who runs the team changed since it began: it is not finished any
    /// more, only begun again.
    pub stale: bool,
}

/// The placed changes that wait for their time, as a page shows them.
pub(crate) fn timing_out(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, now: u64) -> Vec<TimingOut> {
    timed_waiting(pieces, record, known, now, 0)
        .into_iter()
        .map(|(proposal, _)| TimingOut {
            act: proposal.act.name(),
            by: proposal.by.clone(),
            placed_at: proposal.at,
            event: match &proposal.act {
                teams::Act::Happened { event, .. } => Some(event.clone()),
                _ => None,
            },
            start: match &proposal.act {
                teams::Act::ReplaceFinish { start } => Some(start.clone()),
                _ => None,
            },
        })
        .collect()
}

/// The owners `me` may begin the wait to replace, by the agreement: the
/// other owners where the owners replace one another, every owner where
/// the agreement names `me` to take over. None whose wait has begun, unless
/// that wait can no longer be finished: the others began it and nobody of
/// them is left, or the rest did and there is someone again.
pub(crate) fn can_replace(state: &teams::State, me: &str) -> (Vec<String>, Option<u32>) {
    if state.ended {
        return (Vec::new(), None);
    }
    // Anyone taking part can be marked away where the others decide; a
    // person named takes over only from someone who may change the agreement.
    let named = matches!(state.rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::Named { .. });
    let owners = state.members.iter().filter(|member| member.kind == teams::Kind::Person && member.away.is_none() && member.did != me && (!named || state.may_change(&member.did)) && !state.replacing.iter().any(|wait| wait.who == member.did && wait.rest == state.rest_decides(&member.did))).map(|member| member.did.clone());
    match &state.rules.if_someone_cannot_act {
        // Counted as removing them is: `me` may begin it for the people
        // whose removal their signature would count toward.
        teams::IfSomeoneCannotAct::TheOthers { days } => (owners.filter(|who| state.progress(&teams::Act::ReplaceStart { who: who.clone(), takes: None, agreement: state.rules.hash.clone() }, &[]).could_sign.iter().any(|did| did == me)).collect(), Some(*days)),
        teams::IfSomeoneCannotAct::Named { who, days, .. } => (if who == me { owners.collect() } else { Vec::new() }, Some(*days)),
        teams::IfSomeoneCannotAct::NobodyYet => (Vec::new(), None),
    }
}

/// The signatures on a waiting change that go into the history with it:
/// each signer's first that holds and is not dated ahead of this device's
/// clock. Anyone in the team can write a signature piece, so one that
/// does not hold, or is dated so that the history would refuse the change,
/// must not keep the change from being placed by the others.
pub(crate) fn signatures_to_place(team: &teams::State, proposal: &teams::Proposal, signatures: Vec<teams::Signature>, now: u64) -> Vec<teams::Signature> {
    let mut kept: Vec<teams::Signature> = Vec::new();
    for signature in signatures {
        // Each reason the history would refuse the whole change for one
        // signature: made with an invite's key, dated before the proposal
        // or after it stopped being open, by someone who is no person in the
        // team, or not with a device that counts there.
        let dated = signature.at <= now.saturating_add(PLACE_BY_ANYONE_AFTER_MS) && signature.at.saturating_add(flowsta_certificates::CLOCK_ALLOWANCE_MS) >= proposal.at && !proposal.open_until.is_some_and(|until| signature.at > until);
        let holds = dated && team.would_take(proposal, &signature).is_ok();
        if holds && !kept.iter().any(|have| have.signer == signature.signer) {
            kept.push(signature);
        }
    }
    kept
}

/// The wait `me`, the owner it is about, cancelled, when that cancel was
/// set aside for another change and the wait still stands: the cancel is
/// to be made again, without the person having to notice.
///
/// Only a cancel that held and lost its place counts (`went_first`): one
/// set aside because it does not hold was checked by nobody, and anyone
/// in the team could have written it in the owner's name. Not while a
/// cancel of this owner's still waits to be placed.
pub(crate) fn cancel_again(pieces: &Pieces, record: &teams::Record, me: &str) -> Option<String> {
    let waiting = pieces.waiting(record);
    record.set_aside.iter().find_map(|aside| match &aside.entry.proposal.act {
        teams::Act::ReplaceCancel { start }
            if aside.went_first.is_some()
                && aside.entry.proposal.by == me
                && record.state.replacing.iter().any(|wait| wait.start == *start && wait.who == me)
                && !waiting.iter().any(|(proposal, _)| proposal.by == me && matches!(&proposal.act, teams::Act::ReplaceCancel { start: of } if of == start)) =>
        {
            Some(start.clone())
        }
        _ => None,
    })
}

/// The change that begins, cancels or ends a wait to replace an owner.
pub(crate) fn replace_change(what: &str, owner: Option<&str>, start: Option<&str>) -> Option<Value> {
    match (what, owner, start) {
        ("start", Some(owner), None) => Some(json!({ "act": "replace_start", "who": owner })),
        ("cancel", None, Some(start)) => Some(json!({ "act": "replace_cancel", "start": start })),
        ("finish", None, Some(start)) => Some(json!({ "act": "replace_finish", "start": start })),
        // Someone the team marked away says they are back.
        ("back", None, None) => Some(json!({ "act": "back" })),
        _ => None,
    }
}

/// Begins the wait to replace an owner who cannot act, cancels one (the
/// owner in question, by acting), or ends one that is over. True when the
/// change went into the team's home; the end of a wait then stands once
/// the network's nodes have given it its time.
#[tauri::command]
pub(crate) async fn team_replace(team: String, what: String, owner: Option<String>, start: Option<String>, takes: Option<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    let mut change = replace_change(&what, owner.as_deref(), start.as_deref()).ok_or("That is not something to do about someone who can no longer take part.")?;
    // Who takes over, where the rest of the team name someone.
    if let (Some(takes), "start") = (takes, what.as_str()) {
        change["takes"] = json!(takes);
    }
    propose(state.inner(), &team, change, None).await.map(|(_, placed)| placed)
}

/// The waits that have begun, as a page shows them.
pub(crate) fn replacing_out(state: &teams::State, known: &BTreeMap<String, u64>, me: &str) -> Vec<ReplacingOut> {
    state
        .replacing
        .iter()
        .map(|wait| {
            let began = known.get(&wait.entry).copied();
            // The library refuses the end of a wait begun while someone else ran the team.
            let stale = wait.rest != state.rest_decides(&wait.who);
            ReplacingOut {
                stale,
                start: wait.start.clone(),
                owner: wait.who.clone(),
                takes: wait.takes.clone(),
                by: wait.by.clone(),
                days: replace_days(state, wait),
                began,
                over_at: began.map(|began| began.saturating_add(u64::from(replace_days(state, wait)) * DAY_MS)),
                i_may_finish: !stale && match &state.rules.if_someone_cannot_act {
                    teams::IfSomeoneCannotAct::Named { who, .. } => who == me && wait.by == me,
                    teams::IfSomeoneCannotAct::TheOthers { .. } => state.progress(&teams::Act::ReplaceFinish { start: wait.start.clone() }, &[]).could_sign.iter().any(|did| did == me),
                    teams::IfSomeoneCannotAct::NobodyYet => false,
                },
                i_may_cancel: wait.who == me,
            }
        })
        .collect()
}

/// One later stage of a team's agreement: what it says, what brings it
/// into force, and where it stands.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct LaterOut {
    pub id: String,
    /// What happens and what then holds, in the agreement's own words.
    pub says: String,
    /// "date", "people" or "confirmed".
    pub when: &'static str,
    /// With "date": the moment, Unix milliseconds.
    pub from: Option<u64>,
    /// With "people": how many people the team has by then.
    pub people: Option<u32>,
    /// With "confirmed": who confirms it, as written.
    pub by: Option<WhoOut>,
    /// With "confirmed": how many of them. None: all of them, or the
    /// share below.
    pub needed: Option<u32>,
    /// With "confirmed": a share of them, in place of a number.
    pub share: Option<&'static str>,
    /// "to_come"; "in_force" for the one whose rules hold now; "came"
    /// for one that came before it; "passed_over" for one that never
    /// came before a later one did, and now never does.
    pub state: &'static str,
    /// The people in the team who can confirm it now.
    pub can_confirm: Vec<String>,
    pub i_can_confirm: bool,
    /// True for one whose event is there and that waits for the answer of
    /// those who change the agreement.
    pub due: bool,
    /// What it waits for beside its own event, in sentences.
    pub waits: Vec<String>,
    /// Those who change the agreement are asked, and it does not come by itself.
    pub asks: bool,
    /// The agreement this is read from ([`version_of`]): whoever says that
    /// it happened says it of this one.
    pub version: String,
}

/// What keeps a step from coming as the team is now, as a sentence.
fn wait_says(wait: &teams::Wait) -> String {
    let role = |role: &String| crate::team_rules::role_says(role);
    match wait {
        teams::Wait::Nobody(may) => format!(
            "Nobody in the team could {} then.",
            match may {
                teams::May::AddMember => "let someone in",
                teams::May::RemoveMember => "remove someone",
                teams::May::GiveRole => "say who holds a role",
                _ => "change this agreement",
            }
        ),
        teams::Wait::RoleHeld(held) => format!("Someone holds the role {}, which is not in the agreement then.", role(held)),
        teams::Wait::TakesOverFromThemselves(_) => "The person named to take over could change this agreement themselves then.".into(),
        teams::Wait::NobodyTakesOver => "More than one person could change this agreement then, and it does not say who takes over from someone who can't act.".into(),
        teams::Wait::TooFewHold { role: held, more: 1 } => format!("One more person has to hold the role {} first.", role(held)),
        teams::Wait::TooFewHold { role: held, more } => format!("{more} more people have to hold the role {} first.", role(held)),
    }
}

/// The step in force in a team, which a new version of its agreement
/// names: one written under another is refused.
fn stage_now(state: &teams::State) -> Option<String> {
    state.happened.last().map(|(id, _)| id.clone())
}

/// What a change to a team's agreement is written from: the version, and
/// the step of it that is in force.
fn version_of(state: &teams::State) -> String {
    stage_now(state).map_or_else(|| state.rules.hash.clone(), |stage| format!("{}+{stage}", state.rules.hash))
}

/// The change that puts this version in place of the one `state` stands under.
fn new_version(document: Value, stage: Option<&str>) -> Value {
    let mut act = json!({ "act": "change_agreement", "document": document });
    if let Some(stage) = stage {
        act["stage"] = json!(stage);
    }
    act
}

/// A count as a page reads it: a number, a share in the agreement's own
/// word, or neither for "all".
fn needed_out(needed: flowsta_agreements::Needed) -> (Option<u32>, Option<&'static str>) {
    match needed {
        flowsta_agreements::Needed::Count(count) => (Some(count), None),
        flowsta_agreements::Needed::Share(share) => (None, Some(share.as_str())),
        flowsta_agreements::Needed::All => (None, None),
    }
}

/// The stages an agreement lists, as written: all still to come.
pub(crate) fn later_written(rules: &teams::Rules) -> Vec<LaterOut> {
    rules
        .later
        .iter()
        .map(|stage| {
            let (when, from, people, by, (needed, share)) = match &stage.when {
                teams::When::From(moment) => ("date", Some(*moment), None, None, (None, None)),
                teams::When::People(count) => ("people", None, Some(*count), None, (None, None)),
                teams::When::Confirmed { by, needed } => ("confirmed", None, None, Some(who_out(by)), needed_out(*needed)),
            };
            LaterOut { id: stage.id.clone(), says: stage.says.clone(), when, from, people, by, needed, share, state: "to_come", can_confirm: Vec::new(), i_can_confirm: false, due: false, waits: Vec::new(), asks: stage.asks, version: String::new() }
        })
        .collect()
}

/// The stages of a team's agreement as they stand in its history.
pub(crate) fn later_out(state: &teams::State, me: &str) -> Vec<LaterOut> {
    let to_come: Vec<&str> = state.to_come().into_iter().map(|stage| stage.id.as_str()).collect();
    let in_force = state.rules.later.iter().rev().find(|stage| state.happened.iter().any(|(id, _)| *id == stage.id)).map(|stage| stage.id.clone());
    later_written(&state.rules)
        .into_iter()
        .zip(&state.rules.later)
        .map(|(mut out, stage)| {
            out.version = version_of(state);
            out.state = if to_come.contains(&out.id.as_str()) {
                "to_come"
            } else if in_force.as_deref() == Some(out.id.as_str()) {
                "in_force"
            } else if state.happened.iter().any(|(id, _)| *id == out.id) {
                "came"
            } else {
                "passed_over"
            };
            if out.state == "to_come" && !state.ended {
                out.due = state.due.as_ref().is_some_and(|(id, _)| *id == out.id);
                let next = to_come.first() == Some(&out.id.as_str());
                if !next {
                    out.waits.push("The change before it comes first.".into());
                } else if !out.due {
                    out.waits = state.waits_for(stage).iter().map(wait_says).collect();
                }
                // Nobody says that it happened while the team would refuse it.
                if next && !out.due && out.waits.is_empty() {
                    out.can_confirm = state.may_confirm(stage).into_iter().map(|member| member.did.clone()).collect();
                    out.i_can_confirm = out.can_confirm.iter().any(|did| did == me);
                }
            }
            out
        })
        .collect()
}

/// One change in a team's history, for the record of changes.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct HistoryOut {
    pub number: u64,
    pub act: &'static str,
    pub by: String,
    /// The proposer's own time.
    pub at: u64,
    /// The member or AI it is about, when it is about one.
    pub about: Option<String>,
    pub roles: Vec<String>,
    pub tool: Option<String>,
    pub signed_by: Vec<String>,
    pub note: Option<String>,
    /// What a later stage of the agreement says, when it came into force
    /// with this change.
    pub brought: Option<String>,
    /// For a new version of the agreement: what it says that the one
    /// before did not, and what it no longer says.
    pub changed: Option<ChangedOut>,
}

pub(crate) fn history_out(record: &teams::Record, founding: Option<&Value>) -> Vec<HistoryOut> {
    let state = &record.state;
    // The agreement as it stood before each change, in the order they came.
    let mut stood: Option<Value> = founding.cloned();
    let brought = |entry: &teams::Entry| {
        let hash = entry.hash();
        state.happened.iter().rev().find(|(_, at)| *at == hash).and_then(|(id, _)| state.rules.later.iter().find(|stage| stage.id == *id)).map(|stage| stage.says.clone())
    };
    let mut out: Vec<HistoryOut> = record
        .applied
        .iter()
        .map(|applied| {
            let proposal = &applied.entry.proposal;
            let (about, roles, tool) = match &proposal.act {
                teams::Act::Add { member, roles, .. } => (Some(member.clone()), roles.clone(), None),
                teams::Act::Remove { member } | teams::Act::RenewMember { member, .. } | teams::Act::EndMember { member, .. } | teams::Act::Suspend { member, .. } | teams::Act::Unsuspend { member, .. } => (Some(member.clone()), Vec::new(), None),
                teams::Act::GiveRole { member, role, .. } | teams::Act::TakeRole { member, role } | teams::Act::RenewRole { member, role, .. } | teams::Act::EndTerm { member, role, .. } => (Some(member.clone()), vec![role.clone()], None),
                teams::Act::PauseAi { ai } | teams::Act::ResumeAi { ai, .. } | teams::Act::RenewAi { ai, .. } => (Some(ai.clone()), Vec::new(), None),
                teams::Act::PauseTool { tool } | teams::Act::ResumeTool { tool, .. } => (None, Vec::new(), Some(tool.clone())),
                teams::Act::StandingYes { member, power, .. } | teams::Act::EndStandingYes { member, power } => (Some(member.clone()), Vec::new(), Some(power.clone())),
                _ => (None, Vec::new(), None),
            };
            let changed = match &proposal.act {
                teams::Act::ChangeAgreement { document, stage } => {
                    // It names the step that was in force when it was written.
                    let changed = stood.as_ref().map(|before| {
                        let stands = teams::rules(before).ok().and_then(|(rules, _)| crate::team_words::Stands::at(&rules, stage.as_deref()?));
                        shown_beside(before, None, stands.as_ref(), document)
                    });
                    stood = Some(document.clone());
                    changed
                }
                _ => None,
            };
            HistoryOut { number: applied.entry.number, act: proposal.act.name(), by: proposal.by.clone(), at: proposal.at, about, roles, tool, signed_by: applied.entry.signatures.iter().map(|signature| signature.signer.clone()).collect(), note: proposal.note.clone(), brought: brought(&applied.entry), changed }
        })
        .collect();
    out.sort_by(|a, b| b.number.cmp(&a.number));
    out
}

/// The agreement's lines on who keeps what, as the library names each answer.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct KeepingOut {
    /// What a person added, when they go: `team_keeps_and_copy` or `team_keeps`.
    pub added: &'static str,
    /// What they had received from others: `keep` or `no_rights`.
    pub received: &'static str,
    /// The same two for someone who is removed.
    pub removed: (&'static str, &'static str),
    /// What everyone holds when the team ends: `keep` or `no_rights`.
    pub when_ended: &'static str,
    /// How long the team's data is kept. None: no limit.
    pub keep_days: Option<u32>,
}

/// The roles `me` may give to a member or take from one.
pub(crate) fn can_give(state: &teams::State, me: &str, now: u64) -> Vec<String> {
    match state.membership(me, now).filter(|mine| state.person(me).is_some() && mine.may.contains(&teams::May::GiveRole)) {
        Some(mine) => state.rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| state.rules.covered(&[role.as_str()], &mine.roles)).collect(),
        None => Vec::new(),
    }
}

pub(crate) fn keeping(rules: &teams::Rules) -> KeepingOut {
    KeepingOut { added: rules.added.as_str(), received: rules.received.as_str(), removed: { let (added, received) = rules.on_removal(); (added.as_str(), received.as_str()) }, when_ended: rules.when_ended.as_str(), keep_days: rules.keep_days }
}

/// A role held until a date.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct HeldUntilOut {
    pub role: String,
    pub until: u64,
}

/// A rule that holds until a day.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct EndOut {
    /// The rule's name: its sentence's id.
    pub rule: String,
    /// The moment it holds until, in milliseconds since 1970.
    pub at: u64,
    /// The sentence that says so.
    pub says: String,
}

/// The rules these rules give a day they hold until, soonest first.
pub(crate) fn ends_out(rules: &teams::Rules) -> Vec<EndOut> {
    let said = crate::team_rules::shown(rules);
    // Only the ends the page can change: those are the ones it can keep.
    let kept = crate::team_rules::answers(rules);
    let mut all: Vec<EndOut> = rules
        .life
        .iter()
        .filter(|(rule, _)| kept.contains_key(&format!("ends.{rule}")))
        .filter_map(|(rule, life)| life.ends.map(|end| EndOut { rule: rule.clone(), at: end.at, says: said.iter().find(|sentence| sentence.id == format!("ends.{rule}")).map(|sentence| sentence.says.clone()).unwrap_or_default() }))
        .collect();
    all.sort_by_key(|end| end.at);
    all
}

/// Where asking for another look stands in a team.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct LookOut {
    /// The people who ask now, in the order they asked.
    pub asked: Vec<String>,
    /// How many asking it takes, and of how many who may ask.
    pub needed: usize,
    pub of: usize,
    /// Enough have asked, and it is not answered yet.
    pub marked: bool,
    /// This identity may ask, and has not.
    pub i_may_ask: bool,
    /// This identity is among those who answer: it may change the agreement.
    pub i_may_answer: bool,
}

pub(crate) fn look_out(state: &teams::State, me: &str) -> Option<LookOut> {
    state.rules.another_look()?;
    let may = state.may_ask_again();
    let (asked, needed) = state.asking_again(teams::WHOLE);
    Some(LookOut {
        i_may_ask: !state.ended && may.iter().any(|member| member.did == me) && !asked.contains(&me),
        asked: asked.iter().map(|did| did.to_string()).collect(),
        needed,
        of: may.len(),
        marked: state.to_look.iter().any(|(about, _)| about == teams::WHOLE),
        i_may_answer: !state.ended && state.may_change(me),
    })
}

/// The roles these rules say are held until a date.
pub(crate) fn held_until(rules: &teams::Rules) -> Vec<HeldUntilOut> {
    rules.terms.iter().filter_map(|(role, term)| match term.length {
        teams::TermLength::Until(until) => Some(HeldUntilOut { role: role.clone(), until }),
        teams::TermLength::Days(_) => None,
    }).collect()
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct MemberOut {
    pub did: String,
    pub ai: bool,
    /// A computer that keeps copies for the team and reads none of it.
    pub keeper: bool,
    /// For such a computer: who added it, and so hands it each home.
    pub added_by: Option<String>,
    pub roles: Vec<String>,
    /// A person the team marked away: not counted until they say they are back.
    pub away: bool,
    /// A person who came in by themselves through the team's link, and
    /// whom the team has given no role since: counted in nothing.
    pub by_link: bool,
    /// A person who is in the team until a day: that moment.
    pub until: Option<u64>,
    /// Their day has come and the team could not go on without them, so
    /// they stay until someone else holds their role or they are kept longer.
    pub kept: bool,
    /// A person the team suspended: in the team, taking no part until the team lifts it.
    pub suspended: bool,
}

/// The members, what `me` may do, and the roles `me` may invite to.
pub(crate) fn standing_in(state: &teams::State, me: &str, now: u64) -> (Vec<MemberOut>, Vec<&'static str>, Vec<String>) {
    let people = state.members.iter().map(|member| MemberOut { did: member.did.clone(), ai: member.kind == teams::Kind::Ai, keeper: member.kind == teams::Kind::Keeper, added_by: None, roles: member.roles.clone(), away: member.away.is_some(), by_link: member.kind == teams::Kind::ByLink, until: member.until.filter(|_| member.kind == teams::Kind::Person), kept: member.kind == teams::Kind::Person && member.until.is_some_and(|until| until < now) && !state.goes_on_without(&member.did), suspended: state.is_suspended(&member.did) }).collect();
    let Some(mine) = state.membership(me, now).filter(|_| state.person(me).is_some()) else { return (people, Vec::new(), Vec::new()) };
    let i_may: Vec<&'static str> = mine.may.iter().map(|may| may.as_str()).collect();
    let can_invite_as = if mine.may.contains(&teams::May::AddMember) { state.rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| state.rules.covered(&[role.as_str()], &mine.roles)).collect() } else { Vec::new() };
    (people, i_may, can_invite_as)
}

/// A proposed change as it stands.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct ChangeOut {
    pub proposal: String,
    pub act: &'static str,
    pub by: String,
    pub signed_by: Vec<String>,
    pub have: usize,
    pub needed: usize,
    pub could_sign: Vec<String>,
    pub must_sign: Vec<String>,
    /// For a change the agreement counts by steps: how each step stands.
    /// Empty for one counted by one number.
    pub steps: Vec<CountStepOut>,
    /// For "happened": what the stage it confirms says.
    pub stage: Option<String>,
    /// For a new version of the agreement: what it would say that the
    /// agreement does not say now, and what it would no longer say.
    pub changed: Option<ChangedOut>,
    /// It was made under an earlier version of the agreement and can no
    /// longer be made: it is made again, or left.
    pub stale: bool,
    /// Where the agreement says a change like this is shown to the team
    /// before it is made, and not everyone has signed it: how that stands.
    pub shown: Option<ShownOut>,
    /// Who it is about, when it adds or removes someone or changes their roles.
    pub about: Option<String>,
    /// The role it gives or takes, or the roles someone joins with.
    pub role: Option<String>,
    /// What people in the team said they think of it. In nobody's count.
    pub signals: Vec<SignalOut>,
    /// What its proposer wrote with it: the reason, for a removal shown to the team.
    pub note: Option<String>,
    /// Where it stands at exactly half and the agreement names someone to settle that.
    pub tie: Option<TieOut>,
}

/// One step of a change counted by steps, as it stands.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct CountStepOut {
    /// The roles whose holders the step counts.
    pub roles: Vec<String>,
    /// How many people the agreement names in the step, beside the roles.
    pub named: usize,
    /// What they confirm, for a step of people who confirm.
    pub confirms: Option<String>,
    pub have: usize,
    pub needed: usize,
    /// Its only person is the one the change is about: it is not counted.
    pub passed_over: bool,
}

pub(crate) fn steps_out(steps: Vec<teams::StepProgress>) -> Vec<CountStepOut> {
    steps
        .into_iter()
        .map(|step| {
            let (roles, named) = match step.of {
                teams::StepOf::Role(role) => (vec![role], 0),
                teams::StepOf::Confirmed(teams::WhoMayPause::Named { roles, people }) => (roles, people.len()),
                teams::StepOf::Confirmed(teams::WhoMayPause::EveryPerson) => (Vec::new(), 0),
            };
            CountStepOut { roles, named, confirms: step.says, have: step.have.min(step.needed), needed: step.needed, passed_over: step.passed_over }
        })
        .collect()
}

/// Someone who said they will leave.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct NoticeOut {
    pub who: String,
    /// The days of notice asked of them now; none if no longer asked.
    pub days: Option<u32>,
    /// From when they can leave, and until when that notice can be used.
    pub from: Option<u64>,
    pub until: Option<u64>,
}

/// When a team ends by itself, as its agreement says and as it stands.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct TeamEndsOut {
    /// The moment it ends at: the end of its last day.
    pub on: Option<u64>,
    /// It ends once it has had fewer people than this for `after_days`.
    pub below: Option<u32>,
    pub after_days: Option<u32>,
    /// The people counted now.
    pub people: usize,
    /// It has fewer than `below` now.
    pub too_few: bool,
    /// When it then ends, once the network's time for the change that left it so is known.
    pub too_few_until: Option<u64>,
}

/// A tie: who settles it, after how many days shown, and for a change
/// that stands at one, from when (once its showing's time is known).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct TieOut {
    pub who: String,
    pub days: u32,
    pub from: Option<u64>,
}

/// For a change that stands at a tie the agreement's tie-breaker can settle.
fn tie_out(state: &teams::State, known: &BTreeMap<String, u64>, proposal: &teams::Proposal, agreed: &[String]) -> Option<TieOut> {
    let tie = state.rules.tie_breaker.as_ref()?;
    if !state.at_a_tie(&proposal.act, agreed) {
        return None;
    }
    let hash = proposal.hash();
    let from = state.shown.iter().find(|shown| shown.proposal == hash && !shown.entry.is_empty()).and_then(|shown| known.get(&shown.entry)).map(|began| began.saturating_add(u64::from(tie.after_days) * DAY_MS));
    Some(TieOut { who: tie.who.clone(), days: tie.after_days, from })
}

/// How a change stands that is shown to the team before it is made.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ShownOut {
    /// `not_shown` (its proposer's Vault shows it when next open),
    /// `shown`, or `stopped` (an objection stands and the agreement says
    /// it is not made meanwhile).
    pub state: &'static str,
    /// How many days it is shown for, as things stand.
    pub days: Option<u32>,
    /// When it can be made, once enough have signed: known when another
    /// person's Vault has seen it and the network's nodes have its time.
    pub from: Option<u64>,
    /// Who objects.
    pub objections: Vec<String>,
}

/// How the showing of a waiting change stands, for a page.
pub(crate) fn shown_out(state: &teams::State, known: &BTreeMap<String, u64>, proposal: &teams::Proposal, agreed: &[String]) -> Option<ShownOut> {
    let hash = proposal.hash();
    let objections: Vec<String> = state.objections.iter().filter(|(to, by)| *to == hash && state.person(by).is_some()).map(|(_, by)| by.clone()).collect();
    match state.showing(&proposal.act, &hash, agreed) {
        teams::Showing::Free => None,
        teams::Showing::NotShown => Some(ShownOut { state: "not_shown", days: None, from: None, objections }),
        teams::Showing::Stopped { .. } => Some(ShownOut { state: "stopped", days: None, from: None, objections }),
        teams::Showing::Wait { days, .. } => Some(ShownOut { state: "shown", days: Some(days), from: shown_from(state, known, proposal, agreed), objections }),
    }
}

/// True for a change that names another version of the agreement than
/// the team is under.
pub(crate) fn made_under_another(act: &teams::Act, state: &teams::State) -> bool {
    match act {
        teams::Act::Add { agreement, .. } | teams::Act::GiveRole { agreement, .. } | teams::Act::Happened { agreement, .. } | teams::Act::RenewAi { agreement, .. } | teams::Act::ReplaceStart { agreement, .. } | teams::Act::RenewRole { agreement, .. } | teams::Act::EndTerm { agreement, .. } | teams::Act::RenewMember { agreement, .. } | teams::Act::EndMember { agreement, .. } | teams::Act::Suspend { agreement, .. } | teams::Act::Unsuspend { agreement, .. } => *agreement != state.rules.hash,
        // So is a new version written before a step came: it was shown beside other rules.
        teams::Act::ChangeAgreement { stage, .. } => *stage != stage_now(state),
        // A resume written before something later in the team: it lifts nothing now.
        teams::Act::ResumeAi { since, .. } | teams::Act::ResumeTool { since, .. } => *since != state.asks_from,
        _ => false,
    }
}

/// How a team works with tools and AIs, as its agreement states it and
/// as it stands now: what a page shows under "How this team works".
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct WorksOut {
    /// Each tool some role may use, in the order of its name.
    pub tools: Vec<ToolOut>,
    pub ais: Vec<AiOut>,
    /// Who may pause an AI, as the agreement states it.
    pub pause_ais: WhoOut,
}

/// A tool an app runs for the team (`app:<app>:<tool>`), or a single
/// power of an app's own (`app:<app>:<word>`).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ToolOut {
    pub tool: String,
    pub app: String,
    /// Who paused it, when it is paused: the tool itself or everything its app does.
    pub paused_by: Option<String>,
    /// Who may pause it, as the agreement states it.
    pub pause: Option<WhoOut>,
    /// The people who can pause it now, by identity.
    pub can_pause: Vec<String>,
    pub i_can_pause: bool,
    pub parts: Vec<PartOut>,
}

/// One thing a tool does, in the words the agreement was signed with.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct PartOut {
    pub power: String,
    pub says: String,
    /// Each role that holds it, and how.
    pub held: Vec<HeldOut>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct HeldOut {
    pub role: String,
    /// An AI can be given this role.
    pub open_to_ais: bool,
    /// The members who hold the role now, people and AIs.
    pub holders: Vec<String>,
    /// `do`: whoever holds it acts. `ask`: each use takes a yes.
    pub how: &'static str,
    pub ask: Option<AskOut>,
    /// The app's own limits, as signed. The app checks them; the Vault shows them.
    pub limits: Option<Value>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AskOut {
    /// True when a person holding it asks too; false when only an AI asks.
    pub everyone: bool,
    pub yes_from: Vec<String>,
    /// How many must say yes. None: every one of them, or the share below.
    pub needed: Option<u32>,
    /// A share of those who can say yes, in place of a number.
    pub share: Option<&'static str>,
    /// Whether the people who answer for an AI can say yes to its ask: `may`, `at_most_one`, `may_not`.
    pub those_who_answer: &'static str,
    pub waits_hours: u32,
    pub standing_yes_hours: Option<u32>,
    pub emergency: bool,
}

/// Who may pause, as written: every person, or these roles and people.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct WhoOut {
    pub every_person: bool,
    pub roles: Vec<String>,
    pub people: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AiOut {
    pub did: String,
    pub roles: Vec<String>,
    pub answers_to: Option<String>,
    pub answers_to_role: Option<String>,
    pub until: Option<u64>,
    pub paused_by: Option<String>,
    pub can_pause: Vec<String>,
    pub i_can_pause: bool,
    /// True for a person who answers for it, or an owner: they may keep it in the team for longer.
    pub i_can_renew: bool,
}

fn who_out(who: &teams::WhoMayPause) -> WhoOut {
    match who {
        teams::WhoMayPause::EveryPerson => WhoOut { every_person: true, roles: Vec::new(), people: Vec::new() },
        teams::WhoMayPause::Named { roles, people } => WhoOut { every_person: false, roles: roles.clone(), people: people.clone() },
    }
}

/// The view of a team for "How this team works", read for `me`.
/// Each tool the agreement names, its parts in the agreement's words and
/// how each role holds them. `holders` says who holds a role; `live` says
/// who paused a tool and who can pause it now.
fn tools_out(rules: &teams::Rules, me: &str, holders: &dyn Fn(&String) -> Vec<String>, live: &dyn Fn(&str, &String) -> (Option<String>, Vec<String>)) -> Vec<ToolOut> {
    let mut powers: Vec<&String> = rules.app_powers.iter().flat_map(|(_, held)| held.iter()).collect();
    powers.sort();
    powers.dedup();
    let mut tools: Vec<ToolOut> = Vec::new();
    for power in powers {
        let tool = teams::tool_of(power);
        let part = PartOut {
            power: power.clone(),
            says: rules.says(power).unwrap_or_default().to_string(),
            held: rules
                .app_powers
                .iter()
                .filter(|(_, held)| held.contains(power))
                .map(|(role, _)| {
                    let (how, ask) = match rules.how(role, power) {
                        teams::How::Do => ("do", None),
                        teams::How::Ask(ask) => (
                            "ask",
                            Some(AskOut {
                                everyone: ask.everyone,
                                yes_from: ask.yes_from.clone(),
                                needed: needed_out(ask.needed).0,
                                share: needed_out(ask.needed).1,
                                those_who_answer: match ask.those_who_answer {
                                    teams::ThoseWhoAnswer::May => "may",
                                    teams::ThoseWhoAnswer::AtMostOne => "at_most_one",
                                    teams::ThoseWhoAnswer::MayNot => "may_not",
                                },
                                waits_hours: ask.waits_hours,
                                standing_yes_hours: ask.standing_yes_hours,
                                emergency: ask.emergency,
                            }),
                        ),
                    };
                    HeldOut {
                        role: role.clone(),
                        open_to_ais: rules.open_to_an_ai(role),
                        holders: holders(role),
                        how,
                        ask,
                        limits: rules.limits(role, power).and_then(|text| serde_json::from_str(text).ok()),
                    }
                })
                .collect(),
        };
        match tools.iter_mut().find(|out| out.tool == tool) {
            Some(out) => out.parts.push(part),
            None => {
                let (paused_by, can_pause) = live(tool, power);
                tools.push(ToolOut {
                    tool: tool.to_string(),
                    app: tool.split(':').nth(1).unwrap_or_default().to_string(),
                    paused_by,
                    pause: rules.pause.for_tool(tool).map(who_out),
                    i_can_pause: can_pause.iter().any(|did| did == me),
                    can_pause,
                    parts: vec![part],
                });
            }
        }
    }
    tools
}

/// A team's agreement as it is written, before or apart from any history:
/// for the page a person reads it on before they sign.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct WrittenOut {
    pub tools: Vec<ToolOut>,
    pub keeping: KeepingOut,
    /// Who the agreement itself names as able to pause an AI.
    pub pause_ais: WhoOut,
    /// What the agreement says changes later, in its order.
    pub later: Vec<LaterOut>,
    /// What each role is there for, in the team's own words.
    pub about: Vec<crate::team_words::AboutOut>,
    /// Why it is not signed here: it holds something no page shows.
    pub not_signed: Option<String>,
    /// Who it names, where a sentence says only "the person it names".
    pub named: Vec<crate::team_words::NamedOut>,
}

pub(crate) fn written(document: &Value) -> Option<WrittenOut> {
    let (rules, founders) = teams::rules(document).ok()?;
    let holders = |role: &String| founders.iter().filter(|(_, roles)| roles.contains(role)).map(|(did, _)| did.clone()).collect();
    Some(WrittenOut { tools: tools_out(&rules, "", &holders, &|_, _| (None, Vec::new())), keeping: keeping(&rules), pause_ais: who_out(&rules.pause.ais), later: later_written(&rules), about: crate::team_words::about_of(&rules), not_signed: crate::team_words::not_signed(document), named: crate::team_words::named_in(&rules) })
}

pub(crate) fn works(state: &teams::State, me: &str) -> WorksOut {
    let rules = &state.rules;
    let people = |members: Vec<&teams::Member>| -> Vec<String> { members.into_iter().filter(|member| member.kind == teams::Kind::Person).map(|member| member.did.clone()).collect() };
    let tools = tools_out(rules, me, &|role| state.members.iter().filter(|member| member.roles.contains(role)).map(|member| member.did.clone()).collect(), &|tool, power| (state.tool_paused(power).map(|paused| paused.by.clone()), people(state.may_pause_tool(tool))));
    let ais = state
        .members
        .iter()
        .filter(|member| member.kind == teams::Kind::Ai)
        .map(|ai| {
            let can_pause = people(state.may_pause_ai(ai));
            AiOut {
                did: ai.did.clone(),
                roles: ai.roles.clone(),
                answers_to: ai.answers_to.clone(),
                answers_to_role: ai.answers_to_role.clone(),
                until: ai.until,
                paused_by: ai.paused.as_ref().map(|paused| paused.by.clone()),
                i_can_renew: state.person(me).is_some() && (state.may_change(me) || state.answerers(ai).iter().any(|answerer| answerer.did == me)),
                i_can_pause: can_pause.iter().any(|did| did == me),
                can_pause,
            }
        })
        .collect();
    WorksOut { tools, ais, pause_ais: who_out(&rules.pause.ais) }
}

pub(crate) async fn teams_out(state: &Arc<AppState>) -> Result<Vec<TeamOut>, String> {
    let mut out = Vec::new();
    let me = crate::agreements::me(state).unwrap_or_default();
    // A read a page waits on: one that took long says which step did.
    let slow = |step: &str, since: std::time::Instant| {
        if since.elapsed() > std::time::Duration::from_secs(10) {
            log::warn!("[team home] the list of teams waited {} s at \"{}\"", since.elapsed().as_secs(), step);
        }
    };
    let began = std::time::Instant::now();
    let asks = crate::pause_asks::asks_all(state).await.unwrap_or_default();
    slow("the asks kept", began);
    let began = std::time::Instant::now();
    let all = held_all(state).await?;
    slow("the teams held", began);
    let emailed = if all.is_empty() { Vec::new() } else { crate::email_invites::emailed_to_teams(state).await };
    for (held, _) in all {
        // One that was let go of has its history and no home.
        let (generation, app_id, cause) = match (held.current(), &held.left) {
            (Some(current), _) => (current.generation, current.app_id(), current.cause.clone()),
            (None, Some(left)) => (left.generation, String::new(), String::new()),
            (None, None) => continue,
        };
        let began = std::time::Instant::now();
        let pieces = read(state, &held).await;
        slow("the team's home", began);
        let (record, known) = match pieces.as_ref().map_err(Clone::clone).and_then(|pieces| pieces.read_timed(&held.team, &flowsta_certificates::NoRecords)) {
            Ok((record, known)) => (Ok(record), known),
            Err(why) => (Err(why), BTreeMap::new()),
        };
        let (mut people, i_may, can_invite_as) = record.as_ref().map(|record| standing_in(&record.state, &me, crate::agreements::now_ms())).unwrap_or_default();
        if let Ok(record) = record.as_ref() {
            for keeper in people.iter_mut().filter(|member| member.keeper) {
                keeper.added_by = crate::team_keeper::added_by(record, &keeper.did);
            }
        }
        out.push(TeamOut {
            left: crate::team_left::out(state, &me, &held),
            left_unread: held.generations.is_empty() && held.left.as_ref().is_some_and(|left| !left.reads()),
            apps_remove: apps_remove(state),
            is_a: record.as_ref().ok().and_then(|record| record.state.rules.is_a.clone()),
            roles: record.as_ref().map(|record| record.state.rules.roles.iter().map(|(role, _)| role.clone()).collect()).unwrap_or_default(),
            held_until: record.as_ref().map(|record| held_until(&record.state.rules)).unwrap_or_default(),
            ai_days: record.as_ref().map(|record| record.state.rules.lengths).unwrap_or_default().ai_days(),
            remind_days: record.as_ref().map(|record| record.state.rules.lengths).unwrap_or_default().remind_days(),
            removal_notice_days: record.as_ref().ok().and_then(|record| record.state.rules.removal_notice),
            who_can_be: record.as_ref().ok().and_then(|record| record.state.rules.who_can_be.as_ref()).map(|who| who.says.clone()),
            look_at_members: match (&pieces, &record) {
                (Ok(pieces), Ok(record)) => i_may.contains(&"remove_member") && record.state.people() > 1 && time_to_look(pieces, record, held.looked_at, crate::agreements::now_ms()),
                _ => false,
            },
            old_secrets: match (&pieces, &record) {
                (Ok(pieces), Ok(record)) => old_secrets(&me, &record.state, pieces, crate::agreements::now_ms()),
                _ => Vec::new(),
            },
            i_owe_notice: record.as_ref().ok().and_then(|record| record.state.owes_notice(&me).filter(|_| record.state.people() > 1)),
            notices: record.as_ref().map(|record| record.state.notices.iter().map(|(who, since)| {
                let days = record.state.owes_notice(who);
                let from = days.and_then(|days| Some(known.get(since)?.saturating_add(u64::from(days) * DAY_MS)));
                NoticeOut { who: who.clone(), days, from, until: from.map(|from| from.saturating_add(teams::NOTICE_KEEPS_DAYS * DAY_MS)) }
            }).collect()).unwrap_or_default(),
            team_ends: record.as_ref().ok().filter(|record| !record.state.ended && record.state.rules.team_ends != teams::TeamEnds::default()).map(|record| {
                let ends = &record.state.rules.team_ends;
                TeamEndsOut {
                    on: ends.on,
                    below: ends.below.map(|(people, _)| people),
                    after_days: ends.below.map(|(_, days)| days),
                    people: record.state.people(),
                    too_few: record.state.below_since.is_some(),
                    too_few_until: ends.below.and_then(|(_, days)| Some(known.get(&teams::since_key(record.state.below_since.as_ref()?))?.saturating_add(u64::from(days) * DAY_MS))),
                }
            }),
            tie_breaker: record.as_ref().ok().and_then(|record| record.state.rules.tie_breaker.as_ref().map(|tie| TieOut { who: tie.who.clone(), days: tie.after_days, from: None })),
            ends: record.as_ref().map(|record| ends_out(&record.state.rules)).unwrap_or_default(),
            look: record.as_ref().ok().and_then(|record| look_out(&record.state, &me)),
            can_give: record.as_ref().map(|record| can_give(&record.state, &me, crate::agreements::now_ms())).unwrap_or_default(),
            history: record.as_ref().map(|record| history_out(record, pieces.as_ref().ok().and_then(|pieces| pieces.founding.as_ref()))).unwrap_or_default(),
            later: record.as_ref().map(|record| later_out(&record.state, &me)).unwrap_or_default(),
            pause_asks: record.as_ref().map(|record| crate::pause_asks::asks_out(&asks, &record.state, &me, crate::agreements::now_ms())).unwrap_or_default(),
            timing: match (&pieces, &record) {
                (Ok(pieces), Ok(record)) => timing_out(pieces, record, &known, crate::agreements::now_ms()),
                _ => Vec::new(),
            },
            replacing: record.as_ref().map(|record| replacing_out(&record.state, &known, &me)).unwrap_or_default(),
            can_replace: record.as_ref().map(|record| can_replace(&record.state, &me).0).unwrap_or_default(),
            replace_after_days: record.as_ref().ok().and_then(|record| can_replace(&record.state, &me).1),
            replace_names: record.as_ref().map(|record| can_replace(&record.state, &me).0.into_iter().filter(|who| record.state.rest_decides(who)).collect()).unwrap_or_default(),
            replace_names_after_days: record.as_ref().ok().and_then(|record| record.state.rules.rest_takes_over.map(|(_, days)| days)),
            replace_takes: record.as_ref().ok().and_then(|record| match &record.state.rules.if_someone_cannot_act {
                teams::IfSomeoneCannotAct::Named { who, .. } => Some(who.clone()),
                teams::IfSomeoneCannotAct::TheOthers { .. } | teams::IfSomeoneCannotAct::NobodyYet => None,
            }),
            short: record.as_ref().map(|record| if record.state.ended { Vec::new() } else { record.state.short_roles().into_iter().map(|(role, more)| ShortOut { role, more }).collect() }).unwrap_or_default(),
            keeping: record.as_ref().ok().map(|record| keeping(&record.state.rules)),
            people,
            i_may,
            can_invite_as,
            me: me.clone(),
            emailed: emailed.iter().filter(|(team, _)| *team == held.team).map(|(_, one)| one.clone()).collect(),
            team: held.team.clone(),
            title: record.as_ref().map(|record| record.state.rules.title.clone()).unwrap_or_default(),
            generation,
            app_id,
            home: pieces.is_ok(),
            founding_in_home: pieces.as_ref().is_ok_and(|pieces| pieces.founding.is_some()),
            founding_signatures_in_home: pieces.as_ref().map(|pieces| pieces.founding_signed.len()).unwrap_or(0),
            members: record.as_ref().map(|record| record.state.members.iter().map(|member| member.did.clone()).collect()).unwrap_or_default(),
            handed_to: held.handed.iter().filter(|handed| handed.generation == generation && handed.cause == cause).map(|handed| handed.to.clone()).collect(),
            // Someone who came in through the team's link is in it too.
            in_team: record.as_ref().is_ok_and(|record| record.state.member(&me).is_some_and(|mine| matches!(mine.kind, teams::Kind::Person | teams::Kind::ByLink))),
            ended: record.as_ref().is_ok_and(|record| record.state.ended),
            number: record.as_ref().map(|record| record.state.number).unwrap_or(0),
            made: held.generations.iter().filter(|home| held.made_here(home) || held.mine.contains(&home.generation)).map(|home| home.generation).collect(),
            heads: pieces.as_ref().map(|pieces| pieces.heads.len()).unwrap_or(0),
            changes: match (&pieces, &record) {
                (Ok(pieces), Ok(record)) => pieces
                    .waiting(record)
                    .into_iter()
                    // One made under an earlier version of the agreement can no longer be made: whoever proposed it is told, nobody else is asked.
                    .filter(|(proposal, _)| proposal.by == me || !made_under_another(&proposal.act, &record.state))
                    .filter(|(proposal, _)| !held.cleared.contains(&proposal.hash()))
                    // Showing a change, objecting and withdrawing are one person's word, placed at once: never a change that waits for others.
                    .filter(|(proposal, _)| !matches!(proposal.act, teams::Act::Open { .. } | teams::Act::Object { .. } | teams::Act::Withdraw { .. }))
                    .map(|(proposal, signatures)| {
                        // Those that hold: one that does not would keep the person it names from being asked.
                        let signed_by: Vec<String> = signatures_to_place(&record.state, &proposal, signatures, crate::agreements::now_ms()).into_iter().map(|signature| signature.signer).collect();
                        let progress = record.state.progress(&proposal.act, &signed_by);
                        let tie = tie_out(&record.state, &known, &proposal, &signed_by);
                        // At a tie, the person who settles it is one more who could sign.
                        let mut progress = progress;
                        // A role that brings notice before leaving waits for whoever gets it.
                        if let teams::Act::GiveRole { member, role, .. } = &proposal.act {
                            if brings_notice(&record.state, member, role) && !signed_by.contains(member) && !progress.must_sign.contains(member) {
                                progress.must_sign.push(member.clone());
                            }
                        }
                        if let Some(tie) = tie.as_ref().filter(|tie| !signed_by.contains(&tie.who) && !progress.could_sign.contains(&tie.who)) {
                            progress.could_sign.push(tie.who.clone());
                        }
                        let shown = shown_out(&record.state, &known, &proposal, &signed_by);
                        ChangeOut { tie, note: proposal.note.clone(), proposal: proposal.hash(), act: proposal.act.name(), by: proposal.by.clone(), signed_by, have: progress.have, needed: progress.needed, could_sign: progress.could_sign, must_sign: progress.must_sign, steps: steps_out(progress.steps), stage: match &proposal.act {
                            teams::Act::Happened { event, .. } => record.state.rules.later.iter().find(|stage| stage.id == *event).map(|stage| stage.says.clone()),
                            _ => None,
                        }, changed: match &proposal.act {
                            teams::Act::ChangeAgreement { document, .. } => current_agreement(pieces, record).map(|current| shown_change(&current, Some(&record.state), document)),
                            _ => None,
                        }, stale: made_under_another(&proposal.act, &record.state), shown, about: match &proposal.act {
                            teams::Act::Add { member, .. } | teams::Act::Remove { member } | teams::Act::GiveRole { member, .. } | teams::Act::TakeRole { member, .. } | teams::Act::RenewRole { member, .. } | teams::Act::EndTerm { member, .. } | teams::Act::RenewMember { member, .. } | teams::Act::EndMember { member, .. } | teams::Act::Suspend { member, .. } | teams::Act::Unsuspend { member, .. } => Some(member.clone()),
                            _ => None,
                        }, role: match &proposal.act {
                            teams::Act::Add { roles, .. } => Some(roles.join(", ")).filter(|roles| !roles.is_empty()),
                            teams::Act::GiveRole { role, .. } | teams::Act::TakeRole { role, .. } | teams::Act::RenewRole { role, .. } | teams::Act::EndTerm { role, .. } => Some(role.clone()),
                            _ => None,
                        }, signals: signals_out(pieces, &record.state, &proposal.hash(), crate::agreements::now_ms()) }
                    })
                    .collect(),
                _ => Vec::new(),
            },
            works: record.as_ref().ok().map(|record| works(&record.state, &me)),
            waiting: record.err(),
        });
    }
    Ok(out)
}

/// The most people a team is started with from the page. More join by invite.
pub(crate) const MAX_STARTING: usize = 20;

/// The founding agreement of a new team, as a draft: this identity and
/// the people named, everyone a member, as the library's group agreement
/// states it. Who made it and when are filled in when it is sent.
/// The answers a person gives on "How this team works" when they start a
/// team. Each is filled in on the page and changeable there.
#[derive(serde::Deserialize, Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Setup {
    /// "owner": the starter owns the team and the others are members.
    /// "owners": the starter and the people in `owners` own it and decide
    /// together; the rest are members.
    /// "equals": one role held by everyone, with no setup.
    pub kind: String,
    /// What the team calls itself, in its own word ("a cooperative"). It
    /// changes no rule.
    #[serde(default)]
    pub is_a: Option<String>,
    /// With "owners": who owns the team beside the starter.
    #[serde(default)]
    pub owners: Vec<String>,
    /// What the two roles are called, when not "owner" and "member".
    #[serde(default)]
    pub owner_name: Option<String>,
    #[serde(default)]
    pub member_name: Option<String>,
    /// Who removes a member: "any_owner" or "every_owner".
    pub remove: String,
    /// What becomes of what a leaver added, in the library's words.
    pub added: String,
    /// With one owner: who takes over when they cannot act, one of the
    /// people named. The first of them when not said.
    pub successor: Option<String>,
    /// The wait before an owner who cannot act is replaced: 7, 30 or 90 days.
    pub after_days: u32,
    /// Who may pause an AI: "every_person" or "owners".
    pub pause: String,
    /// What changing the agreement or ending the team takes of the
    /// owners: "all", or a share of them. Absent: "all".
    #[serde(default)]
    pub decide: Option<String>,
    /// A new version of the agreement also needs the signature of every
    /// person in the team.
    #[serde(default)]
    pub everyone_signs: bool,
    /// What changes later, in the order it comes: each step says what
    /// brings it and what holds from then on.
    #[serde(default, deserialize_with = "one_or_many")]
    pub later: Vec<LaterSetup>,
    /// The apps the team uses, and who may do what in each.
    #[serde(default)]
    pub apps: Vec<AppSetup>,
}

/// One app in a team: each thing the app lets someone do there, in the
/// app's own words, and who may do it.
#[derive(serde::Deserialize, Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppSetup {
    /// The app's id.
    pub app: String,
    pub powers: Vec<AppPowerSetup>,
}

#[derive(serde::Deserialize, Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppPowerSetup {
    /// `app:<the app's id>:<word>` or `app:<the app's id>:<tool>:<part>`.
    pub power: String,
    /// What it lets someone do, in one line: the words people sign.
    pub says: String,
    /// "run": those who run the team. "everyone": everyone in it.
    pub who: String,
}

/// An app's power as the agreement writer takes it: checked, and in a fixed order.
#[derive(Clone, Debug, PartialEq)]
struct AppPower {
    power: String,
    says: String,
    everyone: bool,
}

/// The powers of apps' own a team's answers name, checked and sorted, so
/// the same answers always write the same agreement.
fn app_powers(apps: &[AppSetup]) -> Result<Vec<AppPower>, String> {
    let mut all: Vec<AppPower> = Vec::new();
    for app in apps {
        if app.app.is_empty() || app.app.contains(':') {
            return Err("An app is named by its id.".into());
        }
        if app.powers.is_empty() {
            return Err("An app in a team has at least one thing it lets someone do.".into());
        }
        for one in &app.powers {
            let fits = app_of(&one.power) == app.app && teams::is_app_power(&one.power);
            if !fits {
                return Err(format!("\"{}\" is not something the app {} can name: its own start with app:{}:", one.power, app.app, app.app));
            }
            let says = one.says.trim();
            if says.is_empty() || says.chars().count() > teams::MAX_SAYS || !plain_line(says) {
                return Err(format!("What \"{}\" lets someone do is said in one line of {} characters at most, made of letters, numbers, spaces and , ' - / & + ( ) % # only, with no full stop at the end and no quote marks.", one.power, teams::MAX_SAYS));
            }
            // Two things an app does are never said in the same words: each line a person reads is one power.
            if all.iter().any(|have| app_of(&have.power) == app.app && have.says.eq_ignore_ascii_case(says)) {
                return Err(format!("Two things the app {} does are said in the same words: \"{says}\".", app.app));
            }
            let everyone = match one.who.as_str() {
                "run" => false,
                "everyone" => true,
                _ => return Err("Say who may do each thing: those who run the team, or everyone.".into()),
            };
            if all.iter().any(|have| have.power == one.power) {
                return Err(format!("\"{}\" is listed twice.", one.power));
            }
            all.push(AppPower { power: one.power.clone(), says: says.to_string(), everyone });
        }
    }
    if all.len() > MAX_APP_POWERS {
        return Err(format!("A team's agreement holds {MAX_APP_POWERS} things apps let people do at most."));
    }
    if all.iter().map(|one| one.says.len() + one.power.len()).sum::<usize>() > MAX_APP_WORDS {
        return Err("What these apps let people do is too long, taken together, for one agreement.".into());
    }
    all.sort_by(|a, b| a.power.cmp(&b.power));
    Ok(all)
}

/// A team's agreement names at most this many powers of apps' own.
pub(crate) const MAX_APP_POWERS: usize = 64;
/// And this many bytes of their words and names together, so the section that states them stays well inside what one section holds.
pub(crate) const MAX_APP_WORDS: usize = 6000;

/// True for a line that can stand inside quote marks in an agreement's
/// sentence and be nothing else. It is made of letters and numbers of any
/// language, the plain space and `, ' - / & + ( ) % #`, with a full stop
/// only inside a word or number ("v1.2"): so nothing in it closes a
/// quote, ends a sentence or names a power. Refused too: characters that
/// take no room or stand in for a blank, and small raised marks that
/// read as quote marks, though Unicode counts some of them as letters;
/// two apostrophes or two spaces together; a space at either end.
pub(crate) fn plain_line(text: &str) -> bool {
    let unseen = |c: char| {
        matches!(c,
            '\u{02B0}'..='\u{02FF}' | '\u{A700}'..='\u{A71F}' | '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
            | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFF8}' | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
    };
    let word = |c: char| (c.is_alphabetic() || c.is_numeric()) && !unseen(c);
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || chars[0] == ' ' || chars[chars.len() - 1] == ' ' {
        return false;
    }
    if text.contains("''") || text.contains("  ") {
        return false;
    }
    chars.iter().enumerate().all(|(at, &c)| match c {
        ' ' | ',' | '\'' | '-' | '/' | '&' | '+' | '(' | ')' | '%' | '#' => true,
        '.' => at > 0 && word(chars[at - 1]) && chars.get(at + 1).is_some_and(|&next| word(next)),
        other => word(other),
    })
}

/// The sentence that states one power of an app's own: who holds it,
/// what it lets them do, and the power's own name, so no two read alike.
fn app_sentence(one: &AppPower, everyone: bool) -> String {
    let who = if everyone { "everyone in the team" } else { "those who run the team" };
    format!("In the app {}, {who} can do this: \"{}\" ({}).", app_of(&one.power), one.says, one.power)
}

/// The app a power is of.
pub(crate) fn app_of(power: &str) -> &str {
    power.split(':').nth(1).unwrap_or_default()
}

/// One step a team's agreement says comes later: what brings it, and
/// what holds from then on. What a step does not say stays as it was
/// before it.
#[derive(serde::Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct LaterSetup {
    /// "people": once the team has `people` people. "confirmed": once
    /// every owner confirms that `what` has happened. "date": from the
    /// day `date` (the start of that day, UTC, Unix milliseconds).
    pub when: String,
    #[serde(default)]
    pub date: Option<u64>,
    #[serde(default)]
    pub people: Option<u32>,
    #[serde(default)]
    pub what: Option<String>,
    /// What changing the agreement or ending the team takes from then
    /// on: "all", or a share of the team ("more_than_half", "two_thirds",
    /// "three_quarters"). Absent: "all".
    #[serde(default)]
    pub decide: Option<String>,
    /// Who runs the team from then on: "everyone" (both roles alike) or
    /// "owners" (as before the step). Absent: "everyone".
    #[serde(default)]
    pub run: Option<String>,
    /// Who removes a member from then on: "any_owner" or "every_owner".
    /// Absent: as before the step.
    #[serde(default)]
    pub remove: Option<String>,
    /// With "owners": a new version of the agreement also needs every
    /// person's signature from then on. Absent: as before the step.
    #[serde(default)]
    pub everyone_signs: Option<bool>,
}

/// What holds at one point of a team's agreement: at its start, or from
/// a later step on.
#[derive(Clone, Debug, PartialEq)]
struct Holds {
    /// Both roles run the team, not the owners alone.
    everyone: bool,
    /// "any_owner" or "every_owner".
    remove: String,
    /// "all" or a share, of those who run the team.
    decide: String,
    /// A new version also needs every person's signature.
    everyone_signs: bool,
}

/// What stays the same through every step of an agreement the setup
/// writes: the roles' names, what a leaver keeps, who pauses an AI, and
/// who takes over from an owner who cannot act.
struct Shared<'a> {
    owner: &'a str,
    member: &'a str,
    added: &'a str,
    added_says: &'a str,
    pause: &'a Value,
    pause_says: &'a str,
    after_days: u32,
    /// While the owners run the team: what the agreement states and says.
    cannot_act: &'a (Value, String),
    /// What apps let people do in the team.
    apps: &'a [AppPower],
}

const RUN: [&str; 7] = ["add_member", "remove_member", "give_role", "change_agreement", "end_team", "read", "contribute"];

/// A count of those who decide, as the agreement's sentence says it.
fn decide_words(decide: &str, everyone: bool, owner: &str) -> Result<(String, String), String> {
    let owner_says = role_says(owner);
    match (decide, flowsta_agreements::Share::parse(decide)) {
        ("all", _) => Ok(("all".into(), if everyone { "everyone".into() } else { format!("every holder of the role {owner_says}") })),
        (_, Some(share)) => Ok((share.as_str().into(), if everyone { format!("{} of the people in the team, counted as they are that day", share_words(share)) } else { format!("{} of those who hold the role {owner_says}, counted as they are that day", share_words(share)) })),
        _ => Err("Say what changing the agreement takes: all of those who decide, or a share of them.".into()),
    }
}

/// The three blocks that state a team's rules at one point, each sentence
/// beside the rule it states.
fn rule_blocks(shared: &Shared<'_>, holds: &Holds, is_a: Option<&str>, tail: &str) -> Result<Vec<Value>, String> {
    if is_a.is_some_and(|word| !crate::team_rules::plain_title(word)) {
        return Err(crate::team_rules::IS_SHAPE.into());
    }
    let (owner, member) = (shared.owner, shared.member);
    let (owner_says, member_says) = (role_says(owner), role_says(member));
    let (remove, remove_says) = match (holds.remove.as_str(), holds.everyone) {
        ("any_owner", _) => (json!(1), "Any one of them can remove a member."),
        ("every_owner", _) => (json!("all"), "Removing a member takes all of them."),
        _ => return Err("Say who can remove a member: any owner, or every owner together.".into()),
    };
    let (decide, takes) = decide_words(&holds.decide, holds.everyone, owner)?;
    let keeping = json!({ "block": "keeping", "text": format!("{} They keep whatever they had already received. If the team ends, everyone keeps what they have. Nothing is deleted after a set time.", shared.added_says),
        "custom": { "added": shared.added, "received": "keep", "when_ended": "keep", "keep_days": "no_limit" } });
    let needed = json!({ "add_member": 1, "remove_member": remove, "give_role": 1, "change_agreement": decide, "end_team": decide, "tighten": decide });
    let mut roles_custom = if holds.everyone { json!({ "roles": { owner: RUN, member: RUN } }) } else { json!({ "roles": { owner: RUN, member: ["read", "contribute"] } }) };
    if let Some(word) = is_a {
        roles_custom["is"] = json!(word);
    }
    // What apps let people do: each in the app's words, held by those
    // who run the team or by everyone, and paused by those who run it.
    let (mut apps_say, mut pause, mut tools_say) = (String::new(), shared.pause.clone(), String::new());
    if !shared.apps.is_empty() {
        let mut says = serde_json::Map::new();
        for one in shared.apps {
            let both = one.everyone || holds.everyone;
            for role in [Some(owner), both.then_some(member)].into_iter().flatten() {
                if let Some(list) = roles_custom["roles"][role].as_array_mut() {
                    list.push(json!(one.power));
                }
            }
            says.insert(one.power.clone(), json!(one.says));
            // Said by who holds it in words that are true at every step: a
            // step that has everyone run the team widens "those who run it".
            apps_say.push(' ');
            apps_say.push_str(&app_sentence(one, one.everyone));
        }
        roles_custom["says"] = Value::Object(says);
        pause["tools"] = if holds.everyone { json!("every_person") } else { json!({ "roles": [owner] }) };
        tools_say = " Those who run the team can pause what an app does in it.".into();
    }
    if holds.everyone {
        return Ok(vec![
            json!({ "block": "roles", "text": format!("Everyone in the team runs it: those who hold the role {owner_says} and those who hold the role {member_says} alike invite and remove people, give roles, and can change this agreement or end the team.{apps_say}"), "custom": roles_custom }),
            json!({ "block": "who_may", "text": format!("Any one person in the team can invite someone or give a role. {remove_says} Changing this agreement in any way, or ending the team, takes {takes}. If one of them cannot act, the others can replace them after {} days. {}{tools_say}{tail}", shared.after_days, shared.pause_says),
                "custom": { "needed": needed, "if_someone_cannot_act": { "the_others": "remove_count", "after_days": shared.after_days }, "pause": pause } }),
            keeping,
        ]);
    }
    let mut who_may = json!({ "needed": needed, "if_someone_cannot_act": shared.cannot_act.0, "pause": pause });
    let signs = if holds.everyone_signs {
        who_may["a_new_agreement_needs"] = json!("every_person");
        " A new version of this agreement also needs the signature of every person in the team."
    } else {
        ""
    };
    Ok(vec![
        json!({ "block": "roles", "text": format!("Those who hold the role {owner_says} run the team: they invite and remove people, give roles, and can change this agreement or end the team. Those who hold the role {member_says} read and add to what the team shares.{apps_say}"), "custom": roles_custom }),
        json!({ "block": "who_may", "text": format!("Any one holder of the role {owner_says} can invite someone or give a role. {remove_says} Changing this agreement in any way, or ending the team, takes {takes}.{signs} {} {}{tools_say}{tail}", shared.cannot_act.1, shared.pause_says), "custom": who_may }),
        keeping,
    ])
}

/// What a step changes, in the words its one sentence ends with.
fn step_says(before: &Holds, then: &Holds, owner: &str) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    if then.everyone && !before.everyone {
        parts.push("everyone in the team runs it together".into());
    }
    if then.remove != before.remove {
        parts.push(if then.remove == "any_owner" { "any one of those who run it can remove a member".into() } else { "removing a member takes all of those who run it".into() });
    }
    if then.decide != before.decide || (then.everyone && !before.everyone && then.decide != "all") {
        parts.push(format!("changing this agreement or ending the team takes {}", decide_words(&then.decide, then.everyone, owner)?.1));
    }
    if then.everyone_signs != before.everyone_signs && !then.everyone {
        parts.push(if then.everyone_signs { "a new version of this agreement also needs the signature of every person in the team".into() } else { "a new version of this agreement no longer needs every person's signature".into() });
    }
    match parts.len() {
        0 => Err("Say what changes with each step: as written, one of them changes nothing.".into()),
        1 => Ok(parts.remove(0)),
        _ => {
            let last = parts.pop().unwrap_or_default();
            Ok(format!("{}, and {last}", parts.join(", ")))
        }
    }
}

/// A step as the agreement's writer takes it: what brings it, checked
/// already, and what it changes. A step kept from the agreement as it
/// stands carries its `id`; a new one is given one.
#[derive(Clone, Debug, PartialEq)]
struct StepIn {
    when: Value,
    /// How its sentence opens: "Once the team has 5 people".
    opens: String,
    id: Option<String>,
    /// From then on everyone runs the team.
    everyone: bool,
    remove: Option<String>,
    decide: Option<String>,
    everyone_signs: Option<bool>,
}

/// Whether this can stand as what a step's people confirm: one line with
/// no sentence inside it and nothing that reads as the end of one.
fn happens(what: &str) -> bool {
    !what.is_empty() && what.trim() == what && what.chars().count() <= MAX_WHAT && !crate::team_words::two_sentences(what) && crate::team_rules::plain_title(what)
}

fn confirms(owner_says: &str) -> String {
    format!("Once every holder of the role {owner_says} confirms that ")
}

/// How a step's sentence opens, where what brings it says it all: the
/// team's size, or a day. `None` for anything else.
fn step_opens(when: &Value) -> Option<String> {
    let only = |key: &str| when.as_object().filter(|map| map.len() == 1)?.get(key)?.as_u64();
    match (only("people"), only("from")) {
        (Some(count), _) => Some(format!("Once the team has {count} people")),
        (_, Some(moment)) if moment > 0 && moment % DAY_MS == 0 => Some(format!("From {} (the start of that day, UTC)", day_words(moment))),
        _ => None,
    }
}

/// Whether a step's sentence opens with what brings it, and nothing else.
fn opens_as_it_comes(when: &Value, opens: &str, owner: &str) -> bool {
    let owner_says = role_says(owner);
    if *when == json!({ "confirmed_by": { "roles": [owner] }, "needed": "all" }) {
        return opens.strip_prefix(&confirms(&owner_says)).is_some_and(happens);
    }
    step_opens(when).is_some_and(|says| says == opens)
}

/// A step of the setup's answers, checked. `people` is how many the team
/// has now.
fn step_in(owner: &str, step: &LaterSetup, people: usize) -> Result<StepIn, String> {
    let owner_says = role_says(owner);
    let (when, opens) = match step.when.as_str() {
        "people" => {
            let count = step.people.filter(|count| *count as usize > people && *count as usize <= teams::MAX_MEMBERS).ok_or(format!("Say how many people the team has when that changes: more than it has now, {} at most.", teams::MAX_MEMBERS))?;
            let when = json!({ "people": count });
            let opens = step_opens(&when).ok_or("Say how many people the team has when that changes.")?;
            (when, opens)
        }
        "confirmed" => {
            // One line with no sentence inside it: it is read as part of one sentence of the agreement.
            let what = step
                .what
                .as_deref()
                .map(|what| what.trim().trim_end_matches('.').trim_end())
                .filter(|what| happens(what))
                .ok_or(format!("Say in a few words what happens, {MAX_WHAT} characters at most and not a sentence of its own: \"the cooperative is registered\"."))?;
            (json!({ "confirmed_by": { "roles": [owner] }, "needed": "all" }), format!("{}{what}", confirms(&owner_says)))
        }
        "date" => {
            let moment = step.date.filter(|moment| moment % DAY_MS == 0 && *moment > 0).ok_or("Pick the day the change comes.")?;
            let when = json!({ "from": moment });
            let opens = step_opens(&when).ok_or("Pick the day the change comes.")?;
            (when, opens)
        }
        _ => return Err("Say what brings the change: a date, the team reaching a size, or its owners confirming something.".into()),
    };
    let everyone = match step.run.as_deref().unwrap_or("everyone") {
        "everyone" => true,
        "owners" => false,
        _ => return Err("Say who runs the team from then on: its owners, or everyone.".into()),
    };
    Ok(StepIn { when, opens, id: None, everyone, remove: step.remove.clone(), decide: step.decide.clone(), everyone_signs: step.everyone_signs })
}

/// The steps as the agreement lists them, in order: each with its one
/// sentence and the whole of what holds from then on, written from what
/// the step before it leaves. A kept step is written again the same way,
/// so what it brings follows the answers the agreement has now.
fn steps(shared: &Shared<'_>, start: &Holds, later: &[StepIn]) -> Result<Vec<Value>, String> {
    if later.len() > teams::MAX_LATER {
        return Err(format!("A team's agreement lists {} steps at most.", teams::MAX_LATER));
    }
    let mut before = start.clone();
    let mut out: Vec<Value> = Vec::new();
    let mut ids: Vec<String> = later.iter().filter_map(|step| step.id.clone()).collect();
    for step in later {
        let everyone = match (step.everyone, before.everyone, &step.id) {
            (true, _, _) => true,
            (false, false, _) => false,
            // A kept step follows whoever runs the team by then.
            (false, true, Some(_)) => true,
            (false, true, None) => return Err("Once everyone runs the team, a later step cannot hand it back to its owners. A new agreement can.".into()),
        };
        let then = Holds {
            everyone,
            remove: step.remove.clone().unwrap_or_else(|| before.remove.clone()),
            decide: step.decide.clone().unwrap_or_else(|| if everyone && !before.everyone { "all".into() } else { before.decide.clone() }),
            everyone_signs: !everyone && step.everyone_signs.unwrap_or(before.everyone_signs),
        };
        if everyone && flowsta_agreements::Share::parse(&then.decide).is_none() && then.decide != "all" {
            return Err("Say what changing the agreement takes from then on: everyone, or a share of the team.".into());
        }
        let changes = step_says(&before, &then, shared.owner).map_err(|why| if step.id.is_some() { format!("With these answers a step still to come would change nothing. Take it out: \"{}\".", step.opens) } else { why })?;
        let id = match &step.id {
            Some(id) => id.clone(),
            None => {
                let id = if then.everyone && !before.everyone && !ids.iter().any(|id| id == "everyone_runs_it") { "everyone_runs_it".to_string() } else { (1..).map(|n| format!("step_{n}")).find(|id| !ids.contains(id)).unwrap_or_default() };
                ids.push(id.clone());
                id
            }
        };
        out.push(json!({ "id": id, "when": step.when, "says": format!("{}, {changes}.", step.opens), "blocks": rule_blocks(shared, &then, None, "")? }));
        before = then;
    }
    Ok(out)
}

/// What the agreement's own sentence says of the steps it lists.
fn steps_tail(says: &[String]) -> String {
    match says.len() {
        0 => String::new(),
        1 => format!(" {} What holds from then on is written out in this agreement, and nobody signs again for it.", says[0]),
        _ => format!(" {} What holds from each of those on is written out in this agreement, and nobody signs again for it.", says.join(" ")),
    }
}

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// A day as an agreement writes it: "January 5, 2028".
pub(crate) fn day_words(moment: u64) -> String {
    // Days since 1970 to a calendar date (the proleptic Gregorian calendar).
    let z = (moment / DAY_MS) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{} {day}, {year}", MONTHS[(month - 1) as usize])
}

/// The most characters of the thing owners confirm, so the sentence it
/// is written into fits the agreement's line.
pub(crate) const MAX_WHAT: usize = 80;

/// The steps as a list, as one step by itself, or as nothing.
fn one_or_many<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<LaterSetup>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Steps {
        Many(Vec<LaterSetup>),
        One(LaterSetup),
        None(()),
    }
    Ok(match serde::Deserialize::deserialize(from)? {
        Steps::Many(steps) => steps,
        Steps::One(step) => vec![step],
        Steps::None(()) => Vec::new(),
    })
}

impl Setup {
    /// A group with no setup: what a team started without answers is.
    pub(crate) fn equals() -> Setup {
        Setup { kind: "equals".into(), is_a: None, owners: Vec::new(), owner_name: None, member_name: None, remove: "any_owner".into(), added: "team_keeps_and_copy".into(), successor: None, after_days: 30, pause: "every_person".into(), decide: None, everyone_signs: false, later: Vec::new(), apps: Vec::new() }
    }
}

/// A role's name as a person typed it: lower case, words joined by "_".
fn role_name(typed: Option<&str>, filled: &str) -> Result<String, String> {
    let name = typed.map(str::trim).filter(|name| !name.is_empty()).unwrap_or(filled).to_lowercase().split_whitespace().collect::<Vec<_>>().join("_");
    if name.chars().count() > 32 || !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err("A role's name is letters and numbers, 32 at most.".into());
    }
    if let Some(why) = crate::team_rules::name_refused(&name) {
        return Err(why.into());
    }
    Ok(name)
}

/// The agreement of a team with one owner or several, written from the
/// setup's answers: every sentence a person signs says what the rule
/// beside it does.
/// A share in words, to stand before "of ...".
fn share_words(share: flowsta_agreements::Share) -> &'static str {
    match share {
        flowsta_agreements::Share::MoreThanHalf => "more than half",
        flowsta_agreements::Share::TwoThirds => "two thirds",
        flowsta_agreements::Share::ThreeQuarters => "three quarters",
    }
}

fn owner_agreement(title: &str, me: &str, people: &[String], setup: &Setup) -> Result<Value, String> {
    let (owner, member) = (role_name(setup.owner_name.as_deref(), "owner")?, role_name(setup.member_name.as_deref(), "member")?);
    if owner == member {
        return Err("The two roles need different names.".into());
    }
    // Started alone, nobody can be named to take over yet: it is written
    // as a team whose owners replace one another, with one owner. The
    // owner names who takes over once someone else is in the team.
    let alone = people.is_empty();
    let several = setup.kind == "owners" || alone;
    let also: Vec<String> = if several { people.iter().filter(|who| setup.owners.contains(who)).cloned().collect() } else { Vec::new() };
    if several && !alone && also.is_empty() {
        return Err("Say who owns the team with you. With nobody else it has one owner.".into());
    }
    if several && setup.owners.iter().any(|who| !people.contains(who)) {
        return Err("An owner is one of the people in the team.".into());
    }
    let members: Vec<&String> = people.iter().filter(|who| !also.contains(who)).collect();
    let (added, pause, cannot_act) = shared_answers(setup, &owner, several, people)?;
    let apps = app_powers(&setup.apps)?;
    let shared = Shared { owner: &owner, member: &member, added: &setup.added, added_says: added, pause: &pause.0, pause_says: &pause.1, after_days: setup.after_days, cannot_act: &cannot_act, apps: &apps };
    let start = Holds { everyone: false, remove: setup.remove.clone(), decide: setup.decide.clone().unwrap_or_else(|| "all".into()), everyone_signs: setup.everyone_signs };
    let mut owners = vec![me.to_string()];
    owners.extend(also);
    let mut parties = json!({ &owner: owners });
    // A role nobody holds yet is still written: people are invited into it.
    if !members.is_empty() {
        parties[&member] = json!(members);
    }
    let later = steps(&shared, &start, &setup.later.iter().map(|step| step_in(&owner, step, people.len() + 1)).collect::<Result<Vec<_>, _>>()?)?;
    let says: Vec<String> = later.iter().filter_map(|stage| stage["says"].as_str().map(String::from)).collect();
    let mut blocks = rule_blocks(&shared, &start, setup.is_a.as_deref().map(str::trim).filter(|word| !word.is_empty()), &steps_tail(&says))?;
    if !later.is_empty() {
        blocks[1]["custom"]["later"] = json!(later);
    }
    blocks.insert(0, json!({ "block": "parties", "roles": parties }));
    Ok(json!({ "format": "flowsta.agreement.v1", "title": title, "blocks": blocks }))
}

/// The answers that hold through every step: what a leaver keeps (the
/// sentence), who pauses an AI, and who takes over from an owner who
/// cannot act while the owners run the team.
#[allow(clippy::type_complexity)]
fn shared_answers(setup: &Setup, owner: &str, several: bool, people: &[String]) -> Result<(&'static str, (Value, String), (Value, String)), String> {
    let owner_says = role_says(owner);
    let added = match setup.added.as_str() {
        "team_keeps_and_copy" => "What someone added stays with the team when they leave or are removed, and they may keep and use a copy of it.",
        "team_keeps" => "What someone added stays with the team when they leave or are removed, and they have no rights to it any more.",
        _ => return Err("Say what becomes of what someone added when they leave or are removed.".into()),
    };
    if ![7, 30, 90].contains(&setup.after_days) {
        return Err("The wait before an owner who cannot act is replaced is 7, 30 or 90 days.".into());
    }
    let cannot_act = if several {
        (json!({ "the_others": "remove_count", "after_days": setup.after_days }), format!("If one of them cannot act, the others can replace them after {} days.", setup.after_days))
    } else {
        let successor = setup.successor.clone().or_else(|| people.first().cloned()).filter(|who| people.contains(who)).ok_or("The person who takes over when you cannot act is one of the people in the team.")?;
        (json!({ "named": successor, "after_days": setup.after_days }), format!("If they cannot act, the person this agreement names for it takes over after {} days.", setup.after_days))
    };
    let pause = match setup.pause.as_str() {
        "every_person" => (json!({ "ais": "every_person" }), "Any person in the team can pause an AI that is in it.".to_string()),
        "owners" => (json!({ "ais": { "roles": [owner] } }), format!("Whoever holds the role {owner_says} can pause an AI that is in the team.")),
        _ => return Err("Say who can pause an AI: any person in the team, or its owners.".into()),
    };
    Ok((added, pause, cannot_act))
}

// ── Changing how a team works, once it exists ─────────────────────────────

/// The team's agreement as it stands: the founding one, or the last new
/// version in its history.
pub(crate) fn current_agreement(pieces: &Pieces, record: &teams::Record) -> Option<Value> {
    record
        .applied
        .iter()
        .rev()
        .find_map(|applied| if let teams::Act::ChangeAgreement { document, .. } = &applied.entry.proposal.act { Some(document.clone()) } else { None })
        .or_else(|| pieces.founding.clone())
        .map(|mut document| {
            // The keys of the people who started the team are named once, in
            // its founding agreement, and are no rule of the team.
            teams::without_keys(&mut document);
            document
        })
}

/// A step the agreement lists that has not come: kept, or taken out,
/// when the agreement is changed.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct StepOut {
    pub id: String,
    pub says: String,
    /// Everyone runs the team once it has come.
    pub everyone: bool,
}

/// What the Change screen opens with: the team's answers as they hold
/// now, and the steps still to come.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Answers {
    /// `kind` is "owner", "owners", or "everyone" where both roles run
    /// the team now. `later` is empty: steps to come are in `steps`.
    pub setup: Setup,
    pub steps: Vec<StepOut>,
    /// The people who could be named to take over from a single owner.
    pub successors: Vec<String>,
    /// How many people the team has.
    pub people: usize,
}

fn block_of(blocks: &[Value], name: &str) -> Option<Value> {
    blocks.iter().find(|block| block["block"] == name).cloned()
}

fn runs(powers: &Value) -> bool {
    powers.as_array().is_some_and(|list| list.iter().any(|power| power == "change_agreement"))
}

/// What a set of rule blocks states, when it is one this module writes.
fn holds_of(blocks: &[Value], member: &str) -> Option<Holds> {
    let (roles, who_may) = (block_of(blocks, "roles")?, block_of(blocks, "who_may")?);
    let needed = &who_may["custom"]["needed"];
    let remove = match &needed["remove_member"] {
        one if *one == json!(1) => "any_owner",
        all if *all == json!("all") => "every_owner",
        _ => return None,
    };
    let decide = needed["change_agreement"].as_str().filter(|word| *word == "all" || flowsta_agreements::Share::parse(word).is_some())?;
    Some(Holds { everyone: runs(&roles["custom"]["roles"][member]), remove: remove.into(), decide: decide.into(), everyone_signs: who_may["custom"]["a_new_agreement_needs"] == "every_person" })
}

/// A team's agreement read back into the answers and steps it was
/// written from.
struct Written {
    owner: String,
    member: String,
    /// The answers the agreement opens with. `later` is empty.
    setup: Setup,
    stages: Vec<StepIn>,
    /// What holds after each stage.
    holds: Vec<Holds>,
    /// Each stage's sentence.
    says: Vec<String>,
}

/// The rule blocks of an agreement, from answers and steps.
fn write_rules(setup: &Setup, owner: &str, member: &str, successors: &[String], later: &[StepIn]) -> Result<Vec<Value>, String> {
    let everyone = match setup.kind.as_str() {
        "everyone" => true,
        "owner" | "owners" => false,
        _ => return Err("Say who runs the team: its owners, or everyone.".into()),
    };
    // With several owners, or everyone running it, the others replace
    // one who cannot act; a single owner names who takes over.
    let several = everyone || setup.kind == "owners";
    let (added, pause, cannot_act) = shared_answers(setup, owner, several, successors)?;
    let apps = app_powers(&setup.apps)?;
    let shared = Shared { owner, member, added: &setup.added, added_says: added, pause: &pause.0, pause_says: &pause.1, after_days: setup.after_days, cannot_act: &cannot_act, apps: &apps };
    let start = Holds { everyone, remove: setup.remove.clone(), decide: setup.decide.clone().unwrap_or_else(|| "all".into()), everyone_signs: !everyone && setup.everyone_signs };
    let later = steps(&shared, &start, later)?;
    let says: Vec<String> = later.iter().filter_map(|stage| stage["says"].as_str().map(String::from)).collect();
    let mut blocks = rule_blocks(&shared, &start, setup.is_a.as_deref().map(str::trim).filter(|word| !word.is_empty()), &steps_tail(&says))?;
    if !later.is_empty() {
        blocks[1]["custom"]["later"] = json!(later);
    }
    Ok(blocks)
}

/// Reads an agreement back into what it was written from. `None` unless
/// writing those answers and steps again gives the same agreement, word
/// for word and rule for rule: so every rule in it is one its sentences
/// state, in its steps too, and it holds nothing this module would lose
/// (other sections, a third role, tools).
fn read_document(document: &Value) -> Option<Written> {
    let mut document = document.clone();
    teams::without_keys(&mut document);
    read_words(&document).or_else(|| read_words(&crate::team_rules::roles_said(&document)?))
}

fn read_words(document: &Value) -> Option<Written> {
    let blocks = document.get("blocks")?.as_array()?;
    if blocks.iter().map(|block| block["block"].as_str().unwrap_or_default()).collect::<Vec<_>>() != ["parties", "roles", "who_may", "keeping"] {
        return None;
    }
    let names: Vec<String> = blocks[1]["custom"]["roles"].as_object()?.keys().cloned().collect();
    if names.len() != 2 {
        return None;
    }
    // Which of the two roles is the first is told by which way round the agreement reads back.
    [(0, 1), (1, 0)].into_iter().find_map(|(first, second)| read_as(blocks, &names[first], &names[second]))
}

fn read_as(blocks: &[Value], owner: &str, member: &str) -> Option<Written> {
    let rules = &blocks[1..];
    if !runs(&blocks[1]["custom"]["roles"][owner]) {
        return None;
    }
    let holds = holds_of(rules, member)?;
    let custom = &blocks[2]["custom"];
    let cannot_act = &custom["if_someone_cannot_act"];
    let (successor, after_days, several) = match (cannot_act["named"].as_str(), cannot_act["after_days"].as_u64(), cannot_act["the_others"].as_str()) {
        (Some(who), Some(days), None) => (Some(who.to_string()), days as u32, false),
        (None, Some(days), Some("remove_count")) => (None, days as u32, true),
        _ => return None,
    };
    let pause = match &custom["pause"]["ais"] {
        every if *every == json!("every_person") => "every_person",
        owners if *owners == json!({ "roles": [owner] }) => "owners",
        _ => return None,
    };
    // What apps let people do, by app: held by everyone where the second role holds it too.
    let mut apps: Vec<AppSetup> = Vec::new();
    if let Some(says) = blocks[1]["custom"]["says"].as_object() {
        let theirs = blocks[1]["custom"]["roles"][member].as_array()?;
        for (power, words) in says {
            // Where both roles run the team both hold every power: the sentence says which it was given to.
            let says = words.as_str()?.to_string();
            let both = theirs.iter().any(|have| have == power);
            let given_to_all = blocks[1]["text"].as_str()?.contains(&app_sentence(&AppPower { power: power.clone(), says: says.clone(), everyone: true }, true));
            let one = AppPowerSetup { power: power.clone(), says, who: if both && given_to_all { "everyone" } else { "run" }.into() };
            match apps.iter_mut().find(|app| app.app == app_of(power)) {
                Some(app) => app.powers.push(one),
                None => apps.push(AppSetup { app: app_of(power).to_string(), powers: vec![one] }),
            }
        }
    }
    let setup = Setup {
        kind: if holds.everyone { "everyone" } else if several { "owners" } else { "owner" }.into(),
        is_a: blocks[1]["custom"]["is"].as_str().map(String::from),
        owners: Vec::new(),
        owner_name: Some(owner.to_string()),
        member_name: Some(member.to_string()),
        remove: holds.remove.clone(),
        added: blocks[3]["custom"]["added"].as_str()?.to_string(),
        successor: successor.clone(),
        after_days,
        pause: pause.into(),
        decide: Some(holds.decide.clone()),
        everyone_signs: holds.everyone_signs,
        later: Vec::new(),
        apps,
    };
    // Each stage as the step it was written from: its sentence opens the
    // way it was written and ends with what it changes.
    let listed: Vec<Value> = custom["later"].as_array().cloned().unwrap_or_default();
    let (mut stages, mut after, mut says) = (Vec::new(), Vec::new(), Vec::new());
    let mut before = holds;
    for stage in &listed {
        let then = holds_of(stage["blocks"].as_array()?, member)?;
        let said = stage["says"].as_str()?;
        let opens = said.strip_suffix(&format!(", {}.", step_says(&before, &then, owner).ok()?)).filter(|opens| opens_as_it_comes(&stage["when"], opens, owner))?;
        stages.push(StepIn {
            when: stage["when"].clone(),
            opens: opens.to_string(),
            id: Some(stage["id"].as_str()?.to_string()),
            everyone: then.everyone,
            remove: (then.remove != before.remove).then(|| then.remove.clone()),
            decide: (then.decide != before.decide || (then.everyone && !before.everyone)).then(|| then.decide.clone()),
            everyone_signs: (then.everyone_signs != before.everyone_signs).then_some(then.everyone_signs),
        });
        says.push(said.to_string());
        after.push(then.clone());
        before = then;
    }
    let again = write_rules(&setup, owner, member, &successor.into_iter().collect::<Vec<_>>(), &stages).ok()?;
    (again.as_slice() == rules).then_some(Written { owner: owner.to_string(), member: member.to_string(), setup, stages, holds: after, says })
}

/// Whether the setup screen wrote this agreement, to the letter.
pub(crate) fn said_by_setup(document: &Value) -> bool {
    read_document(document).is_some()
}

/// Whether this is the agreement of a group with no setup
/// ([`teams::group_agreement`]), to the letter: its rule blocks have words
/// of their own.
pub(crate) fn said_by_group(document: &Value) -> bool {
    let mut document = document.clone();
    teams::without_keys(&mut document);
    let read = || -> Option<bool> {
        let blocks = document["blocks"].as_array()?;
        let custom = &blocks.get(1)?["custom"];
        let powers: Vec<(String, String)> = custom["roles"]["member"].as_array()?.iter().filter_map(|power| power.as_str()).filter_map(|power| Some((power.to_string(), custom["says"][power].as_str()?.to_string()))).collect();
        let group = teams::group_agreement("", &[], "", "", &powers);
        let same = blocks.get(1..4)? == group["blocks"].as_array()?.get(1..4)?;
        // Each is said in quote marks.
        Some(same && powers.iter().all(|(_, says)| crate::team_rules::plain_title(says)))
    };
    read().unwrap_or(false)
}

/// The stage in force, as its place among the agreement's stages.
fn in_force(written: &Written, state: &teams::State) -> Option<usize> {
    written.stages.iter().rposition(|stage| state.happened.iter().any(|(id, _)| Some(id) == stage.id.as_ref()))
}

/// The answers as they hold with a stage in force: what the agreement
/// opens with, and what the stage brought.
fn answers_at(written: &Written, at: Option<usize>) -> Setup {
    let mut setup = written.setup.clone();
    if let Some(holds) = at.and_then(|index| written.holds.get(index)) {
        setup.remove = holds.remove.clone();
        setup.decide = Some(holds.decide.clone());
        setup.everyone_signs = holds.everyone_signs;
        if holds.everyone {
            setup.kind = "everyone".into();
            setup.successor = None;
        }
    }
    setup
}

/// Reads a team's answers back out of its agreement, as they hold now.
/// `None` for an agreement that was not written by this setup (one role,
/// a third role, tools, anything the screen has no answer for): such a
/// team is not changed from the screen.
pub(crate) fn read_setup(document: &Value, state: &teams::State) -> Option<Answers> {
    let written = read_document(document)?;
    let at = in_force(&written, state);
    let mut setup = answers_at(&written, at);
    let people: Vec<&teams::Member> = state.members.iter().filter(|person| person.kind == teams::Kind::Person).collect();
    let successors: Vec<String> = people.iter().filter(|person| !person.roles.contains(&written.owner)).map(|person| person.did.clone()).collect();
    // Whoever was named and has since left is nobody named: the owner picks again.
    if setup.successor.as_ref().is_some_and(|who| !successors.contains(who)) {
        setup.successor = None;
    }
    let steps = written
        .stages
        .iter()
        .enumerate()
        .skip(at.map(|index| index + 1).unwrap_or(0))
        .filter(|(_, stage)| !state.happened.iter().any(|(id, _)| Some(id) == stage.id.as_ref()))
        .filter_map(|(index, stage)| Some(StepOut { id: stage.id.clone()?, says: written.says.get(index)?.clone(), everyone: written.holds.get(index)?.everyone }))
        .collect();
    Some(Answers { setup, steps, successors, people: people.len() })
}

/// A new version of a team's agreement from the Change screen's answers.
/// `keep` names the steps still to come that stay. A kept step is written
/// again from the new answers, so what it brings is what its sentence
/// says under them.
pub(crate) fn changed_agreement(current: &Value, state: &teams::State, me: &str, setup: &Setup, keep: &[String], now: u64) -> Result<Value, String> {
    const NOT_HERE: &str = "This team's agreement was not written on this screen, so it is not changed from here.";
    if !state.may_change(me) {
        return Err("Only those who run the team change its agreement.".into());
    }
    let (written, stands) = (read_document(current).ok_or(NOT_HERE)?, read_setup(current, state).ok_or(NOT_HERE)?);
    let (owner, member) = (written.owner.clone(), written.member.clone());
    let owners = state.members.iter().filter(|person| person.kind == teams::Kind::Person && person.roles.contains(&owner)).count();
    if setup.kind == "owner" && owners > 1 {
        return Err("The team has more than one owner now: the others replace one who cannot act.".into());
    }
    if setup.kind == "owners" && owners < 2 {
        return Err("The team has one owner now: say who takes over if they cannot act.".into());
    }
    let mut later: Vec<StepIn> = written.stages.iter().filter(|stage| stage.id.as_ref().is_some_and(|id| stands.steps.iter().any(|step| step.id == *id) && keep.contains(id))).cloned().collect();
    if later.len() != keep.len() {
        return Err("One of the steps to keep is no longer to come. Open the screen again.".into());
    }
    for step in &setup.later {
        later.push(step_in(&owner, step, stands.people)?);
    }
    // Nobody picked to take over: whoever is named now stays.
    let answers = Setup { successor: setup.successor.clone().or_else(|| stands.setup.successor.clone()), ..setup.clone() };
    let mut blocks = write_rules(&answers, &owner, &member, &stands.successors, &later)?;
    blocks.insert(0, current["blocks"][0].clone());
    let mut document = crate::team_words::alone(current);
    document["blocks"] = json!(blocks);
    document["replaces"] = json!(state.rules.hash);
    document["made_by"] = json!(me);
    document["made_at"] = json!(crate::agreements::moment_text(now));
    if let Some(map) = document.as_object_mut() {
        map.remove("open_until");
        map.remove("written_by");
    }
    if let Err(problems) = teams::rules(&document) {
        return Err(problems.iter().map(|problem| problem.to_string()).collect::<Vec<_>>().join(" "));
    }
    let shown = shown_change(current, Some(state), &document);
    if shown.unreadable {
        return Err(NOT_HERE.into());
    }
    let word = |word: &Option<String>| word.as_deref().map(str::trim).filter(|word| !word.is_empty()).map(String::from);
    if shown.now.is_empty() && shown.before.is_empty() && shown.takes_over.is_none() && word(&setup.is_a) == stands.setup.is_a {
        return Err("Nothing is changed yet.".into());
    }
    Ok(document)
}

/// The sentences of rule blocks, one each.
fn sentences_of(blocks: &[Value]) -> Vec<String> {
    blocks.iter().filter_map(|block| block["text"].as_str()).flat_map(|text| text.split_inclusive(". ").map(|sentence| sentence.trim().to_string()).collect::<Vec<_>>()).filter(|sentence| !sentence.is_empty()).collect()
}

/// What a new version says that the agreement does not say now, and what
/// the agreement says now that the new version does not: the agreement's
/// own sentences.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct ChangedOut {
    pub now: Vec<String>,
    pub before: Vec<String>,
    /// Who the new version names to take over from a single owner, when
    /// that is someone else than now: the sentence does not name them.
    pub takes_over: Option<String>,
    /// Who settles a tie under the new version, when that is someone else than before.
    pub settles_ties: Option<String>,
    /// The words its people wrote that are new, changed or taken out.
    pub words: Vec<crate::team_words::WordsChangeOut>,
    /// What a role is there for, where that changes.
    pub about: Vec<crate::team_words::AboutChangeOut>,
    /// Parts that are the same and stand somewhere else.
    pub moved: Vec<crate::team_words::MovedOut>,
    /// The sentences of `now` and `before` again, each at the part of the
    /// page it is in. Empty where the agreement has no such parts.
    pub parts: Vec<crate::team_page::PartChange>,
    /// The apps, as parts of the page, that the version before did not
    /// name, and those only it does.
    pub apps_new: Vec<String>,
    pub apps_gone: Vec<String>,
    /// The version before held something this Vault cannot show, so
    /// everything the new one says is given as new.
    pub held_more: bool,
    /// The new version is not one whose every rule is stated by its
    /// sentences as this Vault writes them: what it changes cannot be
    /// shown, and this Vault does not sign it.
    pub unreadable: bool,
}

/// What the agreement says now, and who it names to take over. With a
/// stage in force (`state` says which) that is what the stage brought,
/// not what the agreement opens with.
fn stands_sentences(current: &Value, state: Option<&teams::State>) -> (Vec<String>, Option<String>) {
    let plain = || sentences_of(current["blocks"].as_array().map(Vec::as_slice).unwrap_or_default());
    // An agreement written another way is not taken at its words: nothing
    // of it stands as said, so every sentence of a new version is shown.
    let Some(written) = read_document(current) else { return (Vec::new(), None) };
    let at = state.and_then(|state| in_force(&written, state));
    let setup = answers_at(&written, at);
    let named = setup.successor.clone();
    let Some(index) = at else { return (plain(), named) };
    let to_come: Vec<StepIn> = written.stages.iter().skip(index + 1).cloned().collect();
    match write_rules(&setup, &written.owner, &written.member, &named.clone().into_iter().collect::<Vec<_>>(), &to_come) {
        Ok(blocks) => (sentences_of(&blocks), named),
        Err(_) => (plain(), named),
    }
}

/// What `proposed`, a new version of the agreement, changes: for whoever
/// is about to sign it, and for the history.
pub(crate) fn shown_change(current: &Value, state: Option<&teams::State>, proposed: &Value) -> ChangedOut {
    shown_beside(current, state, state.map(crate::team_words::Stands::of).as_ref(), proposed)
}

/// The same. `stands`: how the agreement stood when `proposed` was
/// written, where that is not as it opens.
fn shown_beside(current: &Value, state: Option<&teams::State>, stands: Option<&crate::team_words::Stands>, proposed: &Value) -> ChangedOut {
    // However it was written: it holds nothing beside what is shown, and
    // leaves the people it was started by alone.
    if !crate::team_rules::only_known_members(proposed) || !crate::team_rules::keeps_the_people(current, proposed) {
        return ChangedOut { unreadable: true, ..Default::default() };
    }
    let held_more = crate::team_words::said(current, None).is_none();
    let Some(beside) = crate::team_words::beside(current, stands, proposed, held_more) else { return ChangedOut { unreadable: true, ..Default::default() } };
    let Some(next) = read_document(proposed) else {
        // Not written by the setup screen: it is shown when its words
        // are exactly what its rules say, sentence by sentence from the
        // rules themselves. Any other is not shown and not signed.
        let Some(new) = crate::team_rules::says_what_it_states(proposed) else { return ChangedOut { unreadable: true, ..Default::default() } };
        let old = stands.map(|stands| stands.rules.clone()).or_else(|| teams::rules(current).ok().map(|(rules, _)| rules));
        // What a role was called before this version is no part of what changes.
        let Some(old) = old.map(|old| old.for_the_next_version()) else { return ChangedOut { unreadable: true, ..Default::default() } };
        // A new name that could read as more than a name is not shown.
        if new.title != old.title && !crate::team_rules::plain_title(&new.title) {
            return ChangedOut { unreadable: true, ..Default::default() };
        }
        let changed: Vec<crate::team_rules::RuleChange> = if beside.held_more { crate::team_rules::shown(&new).into_iter().map(|sentence| crate::team_rules::RuleChange { comes: new.later.iter().find(|stage| sentence.id == format!("later.{}", stage.id) || sentence.id.starts_with(&format!("later.{}.", stage.id))).map(|stage| stage.says.clone()), id: sentence.id, before: None, now: Some(sentence.says) }).collect() } else { crate::team_rules::changes(&old, &new) };
        let named = |rules: &teams::Rules| match &rules.if_someone_cannot_act {
            teams::IfSomeoneCannotAct::Named { who, .. } => Some(who.clone()),
            _ => None,
        };
        // Where nothing of the version before is taken as shown, they are new too.
        let takes_over = named(&new).filter(|who| held_more || Some(who) != named(&old).as_ref());
        let settles = |rules: &teams::Rules| rules.tie_breaker.as_ref().map(|tie| tie.who.clone());
        let settles_ties = settles(&new).filter(|who| held_more || Some(who) != settles(&old).as_ref());
        // Rules that differ where no sentence does are not shown as no change.
        if changed.is_empty() && takes_over.is_none() && settles_ties.is_none() && beside.nothing() && !crate::team_rules::same_rules(&old, &new) {
            return ChangedOut { unreadable: true, ..Default::default() };
        }
        let (now, before): (Vec<String>, Vec<String>) = (changed.iter().filter_map(|change| change.now.clone()).collect(), changed.iter().filter_map(|change| change.before.clone()).collect());
        let parts = crate::team_page::by_part(&changed, &now, &before);
        let (had, has) = (crate::team_page::apps_of(&old), crate::team_page::apps_of(&new));
        let only = |these: &[String], others: &[String]| these.iter().filter(|app| !others.contains(app)).map(|app| format!("app.{app}")).collect::<Vec<_>>();
        let (apps_new, apps_gone) = (only(&has, &had), only(&had, &has));
        return ChangedOut { now, before, takes_over, settles_ties, words: beside.words, about: beside.about, moved: beside.moved, parts, apps_new, apps_gone, held_more: beside.held_more, unreadable: false };
    };
    // Written by the setup screen, its sentences do not say the team's
    // name: a version that changes it is not shown from them.
    if !crate::team_rules::keeps_the_rest(current, proposed) {
        return ChangedOut { unreadable: true, ..Default::default() };
    }
    let (old, named) = if held_more { (Vec::new(), None) } else { stands_sentences(current, state) };
    let new = sentences_of(proposed["blocks"].as_array().map(Vec::as_slice).unwrap_or_default());
    ChangedOut {
        now: new.iter().filter(|sentence| !old.contains(sentence)).cloned().collect(),
        before: old.iter().filter(|sentence| !new.contains(sentence)).cloned().collect(),
        takes_over: next.setup.successor.filter(|who| Some(who) != named.as_ref()),
        settles_ties: None,
        words: beside.words,
        about: beside.about,
        moved: beside.moved,
        parts: Vec::new(),
        apps_new: Vec::new(),
        apps_gone: Vec::new(),
        held_more: beside.held_more,
        unreadable: false,
    }
}

/// The team's answers with one app put in: added, or in place of what
/// the agreement says of that app now. Every step still to come is kept.
fn with_app(answers: &Answers, app: AppSetup) -> (Setup, Vec<String>) {
    let mut setup = answers.setup.clone();
    setup.apps.retain(|have| have.app != app.app);
    setup.apps.push(app);
    (setup, answers.steps.iter().map(|step| step.id.clone()).collect())
}

const NOT_FROM_HERE: &str = "This team's agreement was written another way, so Flowsta Vault cannot add an app to it.";

/// A team's agreement and where the team stands, for someone who may
/// change it. None for anyone else, and once the team has ended.
async fn open_to_change(state: &Arc<AppState>, team: &str) -> Result<Option<(String, Value, teams::State)>, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if record.state.ended || !record.state.may_change(&me) {
        return Ok(None);
    }
    let current = current_agreement(&pieces, &record).ok_or("The team's agreement is not here yet.")?;
    Ok(Some((me, current, record.state)))
}

/// What the agreement says of the apps a team has now. None where it was
/// written another way, and no app is added to it from here.
fn apps_stand(current: &Value, state: &teams::State) -> Option<Vec<AppSetup>> {
    if let Some(answers) = read_setup(current, state) {
        return Some(answers.setup.apps);
    }
    let rules = crate::team_rules::rules_now(state);
    if !crate::team_page::holds(&rules) || !changed_by_sentence(current) {
        return None;
    }
    let mut apps: Vec<AppSetup> = Vec::new();
    for id in crate::team_page::apps_of(&rules) {
        let powers = rules.says.iter().filter(|(power, _)| app_of(power) == id).map(|(power, says)| {
            let roles: Vec<String> = rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| rules.app_may(role).contains(power)).collect();
            AppPowerSetup { power: power.clone(), says: says.clone(), who: held_by(&rules, &roles).into() }
        });
        apps.push(AppSetup { powers: powers.collect(), app: id });
    }
    Some(apps)
}

/// Who may do a thing in an app, where it is neither everyone nor those
/// who run the team: the roles that may now.
const AS_IT_IS: &str = "as_it_is";

/// The agreement with one app put in: added, or in place of what it says
/// of that app now.
fn app_changed(current: &Value, state: &teams::State, me: &str, app: AppSetup, now: u64) -> Result<Value, String> {
    if let Some(answers) = read_setup(current, state) {
        let (setup, keep) = with_app(&answers, app);
        return changed_agreement(current, state, me, &setup, &keep, now);
    }
    if apps_stand(current, state).is_none() {
        return Err(NOT_FROM_HERE.into());
    }
    let crate::team_words::Stands { rules, came } = &crate::team_words::Stands::of(state);
    let words = [crate::team_words::words_of(current).ok_or(NOT_FROM_HERE)?, came.clone()].concat();
    let mut blocks: Vec<crate::team_page::Block> = crate::team_page::page_of(rules, &words).blocks.into_iter().map(|one| one.block).collect();
    let powers = app.powers.iter().map(|one| {
        let of = match one.who.as_str() {
            "everyone" => rules.roles.iter().map(|(role, _)| role.clone()).collect(),
            "run" => crate::team_page::who_run_it(rules),
            AS_IT_IS => rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| rules.app_may(role).contains(&one.power)).collect(),
            _ => return Err("Say who may do each thing: those who run the team, or everyone.".to_string()),
        };
        Ok(crate::team_page::InApp { power: one.power.clone(), says: one.says.clone(), of })
    }).collect::<Result<Vec<_>, _>>()?;
    let block = crate::team_page::Block { part: format!("app.{}", app.app), powers, ..Default::default() };
    match blocks.iter_mut().find(|have| have.part == block.part) {
        Some(have) => *have = block,
        // What changes later stays after all that holds now.
        None => blocks.insert(blocks.iter().position(|have| have.step.is_some()).unwrap_or(blocks.len()), block),
    }
    page_changed(current, state, me, &rules.title, rules.is_a.as_deref(), &blocks, now)?.map(|(document, _)| document).map_err(said_missing)
}

const CHANGED_MEANWHILE: &str = "The team changed while this was open. Look at what changes again before you sign.";

const ONLY_THEY_ADD: &str = "Only those who run the team can add an app to it.";

/// What a new version with an app in it would change, and the mark of it.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct AppPreview {
    #[serde(flatten)]
    pub changed: ChangedOut,
    /// It is signed with this, and not where it would be another one by then.
    pub seen: String,
}

/// What adding an app to a team would change, in the agreement's sentences.
pub(crate) async fn app_preview(state: &Arc<AppState>, team: &str, app: AppSetup) -> Result<AppPreview, String> {
    let (me, current, stands) = open_to_change(state, team).await?.ok_or(ONLY_THEY_ADD)?;
    let next = app_changed(&current, &stands, &me, app, crate::agreements::now_ms())?;
    Ok(AppPreview { changed: shown_change(&current, Some(&stands), &next), seen: crate::team_page::mark_of(&next) })
}

/// Adds an app to a team: a new version of its agreement, signed by this
/// identity. True when it holds at once, false while others must sign.
/// `seen`: the mark of the version a person was shown.
pub(crate) async fn app_add(state: &Arc<AppState>, team: &str, app: AppSetup, seen: Option<&str>) -> Result<bool, String> {
    let (me, current, stands) = open_to_change(state, team).await?.ok_or(ONLY_THEY_ADD)?;
    let next = app_changed(&current, &stands, &me, app, crate::agreements::now_ms())?;
    if seen.is_some_and(|seen| seen != crate::team_page::mark_of(&next)) {
        return Err(CHANGED_MEANWHILE.into());
    }
    propose(state, team, new_version(next, stage_now(&stands).as_deref()), None).await.map(|(_, placed)| placed)
}

/// What adding an app to a team would change.
#[tauri::command]
pub(crate) async fn team_app_preview(team: String, app: AppSetup, state: tauri::State<'_, Arc<AppState>>) -> Result<AppPreview, String> {
    app_preview(state.inner(), &team, app).await
}

/// Adds an app to a team as a new version of its agreement.
#[tauri::command]
pub(crate) async fn team_app_add(team: String, app: AppSetup, seen: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    app_add(state.inner(), &team, app, Some(&seen)).await
}

/// The roles that run a team, as an app or a secret is given to them.
#[tauri::command]
pub(crate) async fn team_who_runs(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<String>, String> {
    Ok(open_to_change(state.inner(), &team).await?.map(|(_, _, stands)| crate::team_page::who_run_it(&stands.rules)).unwrap_or_default())
}

// ── A team's secrets ────────────────────────────────────────────────────

/// A secret whose value is old, for the team's page.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct OldSecret {
    pub name: String,
    /// When its value was set.
    pub since: u64,
}

/// The secrets `me` can set whose value has stood for as many months as the
/// team's agreement says, or longer.
fn old_secrets(me: &str, state: &teams::State, pieces: &Pieces, now: u64) -> Vec<OldSecret> {
    let mine = secrets_named(state).into_iter().any(|(name, _)| crate::team_secrets::may(state, me, &crate::team_secrets::set_power(&name), now));
    let Some(old) = crate::team_secrets::old_after_ms(state.rules.lengths.secret_change_months()).filter(|_| !state.ended && !pieces.secrets.is_empty() && mine) else {
        return Vec::new();
    };
    secrets_of(me, state, pieces, None, now).into_iter().filter(|secret| secret.i_can_set).filter_map(|secret| Some(OldSecret { since: secret.set_at.filter(|at| now.saturating_sub(*at) >= old)?, name: secret.name })).collect()
}

/// One of a team's secrets, for its page: never the value.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct SecretOut {
    pub name: String,
    /// Who the agreement lets use it: "run", "everyone", or "as_it_is"
    /// for the holders of `roles`.
    pub who: String,
    pub roles: Vec<String>,
    /// False while the agreement names it and nobody has set a value.
    pub set: bool,
    pub set_by: Option<String>,
    pub set_at: Option<u64>,
    pub i_can_use: bool,
    pub i_can_set: bool,
    /// This identity can open the value now.
    pub here: bool,
    /// People who may use it and have not been handed the value yet.
    pub waiting: Vec<String>,
    /// People it was shared with who may no longer use it: change the
    /// value where it comes from.
    pub no_longer: Vec<String>,
    pub paused: bool,
}

/// The secrets a team's agreement names, each with the roles that may use it.
fn secrets_named(state: &teams::State) -> Vec<(String, Vec<String>)> {
    let prefix = format!("app:{}:", crate::team_secrets::APP);
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (role, powers) in &state.rules.app_powers {
        for name in powers.iter().filter_map(|power| power.strip_prefix(&prefix)?.strip_suffix(":use")) {
            match out.iter_mut().find(|(have, _)| have == name) {
                Some(have) => have.1.push(role.clone()),
                None => out.push((name.to_string(), vec![role.clone()])),
            }
        }
    }
    out.iter_mut().for_each(|(_, roles)| roles.sort());
    out.sort();
    out
}

/// Who holds something of an app's, by the roles that do: everyone in the
/// team, those who run it, or neither.
fn held_by(rules: &teams::Rules, roles: &[String]) -> &'static str {
    let same = |of: &[String]| roles.len() == of.len() && roles.iter().all(|role| of.contains(role));
    if roles.len() == rules.roles.len() {
        "everyone"
    } else if same(&crate::team_page::who_run_it(rules)) {
        "run"
    } else {
        AS_IT_IS
    }
}

fn secrets_of(me: &str, state: &teams::State, pieces: &Pieces, seed: Option<&[u8; 32]>, now: u64) -> Vec<SecretOut> {
    let standing = crate::team_secrets::read(state, &pieces.secrets, &pieces.secrets_shared, now, &flowsta_certificates::NoRecords);
    let paused: Vec<&String> = state.paused_tools.iter().map(|(tool, _)| tool).collect();
    secrets_named(state)
        .into_iter()
        .map(|(name, roles)| {
            let secret = standing.iter().find(|secret| secret.name == name);
            let (waiting, no_longer) = secret.map(|secret| crate::team_secrets::standing(state, secret, now)).unwrap_or_default();
            let tool = format!("app:{}:{name}", crate::team_secrets::APP);
            SecretOut {
                who: held_by(&state.rules, &roles).to_string(),
                roles,
                set: secret.is_some(),
                set_by: secret.map(|secret| secret.set_by.clone()),
                set_at: secret.map(|secret| secret.version),
                i_can_use: crate::team_secrets::may(state, me, &crate::team_secrets::use_power(&name), now),
                i_can_set: crate::team_secrets::may(state, me, &crate::team_secrets::set_power(&name), now),
                here: secret.zip(seed).is_some_and(|(secret, seed)| secret.held(me, seed)),
                waiting,
                no_longer,
                paused: paused.iter().any(|have| **have == tool),
                name,
            }
        })
        .collect()
}

/// A team's secrets, for its page.
pub(crate) async fn secrets_out(state: &Arc<AppState>, team: &str) -> Result<Vec<SecretOut>, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    Ok(secrets_of(&me, &record.state, &pieces, crate::delivery::identity_seed(state).as_ref(), crate::agreements::now_ms()))
}

/// A team's secrets as an app's powers, with one more named: who may use
/// it ("run" or "everyone"); those who run the team set it. `apps`: what
/// the agreement says now.
fn with_secret(apps: &[AppSetup], name: &str, who: &str) -> AppSetup {
    let app = crate::team_secrets::APP;
    let mut powers: Vec<AppPowerSetup> = apps.iter().filter(|have| have.app == app).flat_map(|have| have.powers.clone()).filter(|power| !power.power.starts_with(&format!("app:{app}:{name}:"))).collect();
    powers.push(AppPowerSetup { power: crate::team_secrets::use_power(name), says: crate::team_secrets::says(name, false), who: who.to_string() });
    powers.push(AppPowerSetup { power: crate::team_secrets::set_power(name), says: crate::team_secrets::says(name, true), who: "run".to_string() });
    AppSetup { app: app.to_string(), powers }
}

/// The team's secrets with one more named, as its agreement would say them.
async fn secret_added(state: &Arc<AppState>, team: &str, name: &str, who: &str) -> Result<AppSetup, String> {
    if !crate::team_secrets::name_ok(name) {
        return Err("A secret's name is up to 40 small letters, digits and underscores.".into());
    }
    if who != "run" && who != "everyone" {
        return Err("A secret is used by those who run the team, or by everyone in it.".into());
    }
    let (_, current, stands) = open_to_change(state, team).await?.ok_or(ONLY_THEY_ADD)?;
    let apps = apps_stand(&current, &stands).ok_or(NOT_FROM_HERE)?;
    Ok(with_secret(&apps, name, who))
}

/// What naming a secret in the team's agreement would change.
pub(crate) async fn secret_preview(state: &Arc<AppState>, team: &str, name: &str, who: &str) -> Result<AppPreview, String> {
    app_preview(state, team, secret_added(state, team, name, who).await?).await
}

/// Names a secret in the team's agreement: a new version of it, signed by
/// this identity. True when it holds at once.
pub(crate) async fn secret_name(state: &Arc<AppState>, team: &str, name: &str, who: &str, seen: Option<&str>) -> Result<bool, String> {
    app_add(state, team, secret_added(state, team, name, who).await?, seen).await
}

/// Sets a secret's value, or with no value takes the secret's value away:
/// sealed to everyone who may use or set it now, and to nobody else.
pub(crate) async fn secret_set(state: &Arc<AppState>, team: &str, name: &str, value: Option<&[u8]>) -> Result<(), String> {
    let (me, _, current, _, record) = open_team(state, team).await?;
    let now = crate::agreements::now_ms();
    if !crate::team_secrets::holds(&record.state, &me, &crate::team_secrets::set_power(name)) {
        return Err(NOT_YOURS_TO_SET.into());
    }
    let to = crate::team_secrets::holders(&record.state, name, now);
    let piece = crate::team_secrets::make(team, name, value, &to, now, |text| sign_in(state, &record.state, &me, text, now))?;
    write(state, &current, &Piece::Secret(piece)).await
}

/// The names of a team's secrets that hold `value`, of those `me` can open;
/// each with whether it is that to the last byte, or but for a line end.
fn secrets_with(me: &str, seed: &[u8; 32], state: &teams::State, pieces: &Pieces, value: &[u8], now: u64) -> Vec<(String, bool)> {
    crate::team_secrets::read(state, &pieces.secrets, &pieces.secrets_shared, now, &flowsta_certificates::NoRecords)
        .into_iter()
        .filter_map(|secret| {
            let opened = secret.open(me, seed)?;
            crate::team_secrets::same_value(&opened.value, value).then(|| (secret.name.clone(), opened.value == value))
        })
        .collect()
}

/// What is said where other secrets hold the value a person gives: each by
/// its name, with its team where that is another one.
fn same_value_line(found: &[(Option<String>, String)]) -> String {
    let named: Vec<String> = found.iter().map(|(team, name)| team.as_ref().map_or_else(|| name.clone(), |team| format!("{name} in \u{201c}{team}\u{201d}"))).collect();
    let better = "Safer: make a separate value where it comes from, and save that one.";
    match named.split_last() {
        Some((one, [])) => format!("{one} has this same value, so whoever gets one of them has both. {better}"),
        Some((last, rest)) => format!("{} and {last} have this same value, so whoever gets one of them has them all. {better}", rest.join(", ")),
        None => String::new(),
    }
}

const NOT_YOURS_TO_SET: &str = "The team's agreement does not let you set this secret.";

/// How long the other teams are looked through for a value given here, each.
const LOOK_THROUGH: std::time::Duration = std::time::Duration::from_secs(5);

/// Sets a secret to the value a person gives. `Some`: nothing was set, and
/// what to say first, since another secret this identity can open holds
/// this value; with `anyway` it is set all the same. The value the secret
/// has already is not taken: it would look new and be the old one.
/// Whoever wants just that (to seal it anew) takes the value away first.
pub(crate) async fn secret_given(state: &Arc<AppState>, team: &str, name: &str, value: &[u8], anyway: bool) -> Result<Option<String>, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if !crate::team_secrets::holds(&record.state, &me, &crate::team_secrets::set_power(name)) {
        return Err(NOT_YOURS_TO_SET.into());
    }
    let now = crate::agreements::now_ms();
    let seed = crate::delivery::identity_seed(state).ok_or("Unlock your Vault first.")?;
    let here = secrets_with(&me, &seed, &record.state, &pieces, value, now);
    if here.iter().any(|(have, exactly)| have == name && *exactly) {
        return Err(format!("{name} has this value already. Change it where it comes from, then save the new one here. To save the same value again, take it away first on the team's page."));
    }
    if !anyway {
        let mut found: Vec<(Option<String>, String)> = here.into_iter().filter(|(have, _)| have != name).map(|(name, _)| (None, name)).collect();
        let mut not_all = false;
        for (held, _) in held_all(state).await?.into_iter().filter(|(held, _)| held.team != team) {
            let other = async {
                let pieces = read(state, &held).await.ok()?;
                let record = pieces.read(&held.team, &flowsta_certificates::NoRecords).ok()?;
                let named = secrets_with(&me, &seed, &record.state, &pieces, value, now);
                Some(named.into_iter().map(|(name, _)| (Some(record.state.rules.title.clone()), name)).collect::<Vec<_>>())
            };
            match tokio::time::timeout(LOOK_THROUGH, other).await {
                Ok(Some(more)) => found.extend(more),
                _ => not_all = true,
            }
        }
        if !found.is_empty() {
            return Ok(Some(same_value_line(&found)));
        }
        if not_all {
            return Ok(Some("One of your other teams could not be read just now, so your Vault can't say whether a secret there has this same value.".into()));
        }
    }
    secret_set(state, team, name, Some(value)).await.map(|_| None)
}

/// Whether this identity may set the secret `name` in a team: the team's
/// title, and whether a value is set already.
pub(crate) async fn secret_for_set(state: &Arc<AppState>, team: &str, name: &str) -> Result<(String, bool), String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if !crate::team_secrets::holds(&record.state, &me, &crate::team_secrets::set_power(name)) {
        return Err(NOT_YOURS_TO_SET.into());
    }
    let now = crate::agreements::now_ms();
    let is_set = crate::team_secrets::read(&record.state, &pieces.secrets, &pieces.secrets_shared, now, &flowsta_certificates::NoRecords).iter().any(|secret| secret.name == name);
    Ok((record.state.rules.title.clone(), is_set))
}

/// The team a caller names: by its id, or by its title when exactly one of
/// this identity's teams has it.
pub(crate) async fn team_named(state: &Arc<AppState>, word: &str) -> Result<String, String> {
    let teams = teams_out(state).await?;
    if teams.iter().any(|team| team.team == word) {
        return Ok(word.to_string());
    }
    let said = word.trim().to_lowercase();
    let mut named = teams.iter().filter(|team| team.in_team && !team.ended && team.title.trim().to_lowercase() == said);
    match (named.next(), named.next()) {
        (Some(one), None) => Ok(one.team.clone()),
        (Some(_), Some(_)) => Err("More than one of your teams has that name. Name it by its id.".into()),
        _ => Err("You are in no team by that name.".into()),
    }
}

/// A secret opened for one use by this identity: the secret as it stands
/// and its value. Refused unless the agreement lets them use it now.
pub(crate) async fn secret_for_use(state: &Arc<AppState>, team: &str, name: &str) -> Result<(String, crate::team_secrets::Secret, crate::team_secrets::Opened, u32), String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    let now = crate::agreements::now_ms();
    if !crate::team_secrets::may(&record.state, &me, &crate::team_secrets::use_power(name), now) {
        return Err("The team's agreement does not let you use this secret.".into());
    }
    let seed = crate::delivery::identity_seed(state).ok_or("Unlock your Vault first.")?;
    let secret = crate::team_secrets::read(&record.state, &pieces.secrets, &pieces.secrets_shared, now, &flowsta_certificates::NoRecords).into_iter().find(|secret| secret.name == name).ok_or("Nobody has set this secret yet.")?;
    let opened = secret.open(&me, &seed).ok_or("This secret has not been handed to you yet. It arrives once the Vault of someone who holds it has been open.")?;
    Ok((record.state.rules.title.clone(), secret, opened, record.state.rules.lengths.secret_yes_minutes()))
}

/// Every secret's value this identity can open, in all its teams, to look
/// for in text that is about to go out. Then whether some have not been
/// handed to this identity yet, and how many teams did not read just now.
pub(crate) async fn secrets_opened(state: &Arc<AppState>) -> Result<(Vec<crate::secret_check::Looked>, bool, usize), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let seed = crate::delivery::identity_seed(state).ok_or("Unlock your Vault first.")?;
    let now = crate::agreements::now_ms();
    let (mut out, mut missing, mut unread) = (Vec::new(), false, 0);
    for (held, _) in held_all(state).await? {
        let other = async {
            let pieces = read(state, &held).await.ok()?;
            let record = pieces.read(&held.team, &flowsta_certificates::NoRecords).ok()?;
            Some((pieces, record))
        };
        let Ok(Some((pieces, record))) = tokio::time::timeout(LOOK_THROUGH, other).await else {
            unread += 1;
            continue;
        };
        for secret in crate::team_secrets::read(&record.state, &pieces.secrets, &pieces.secrets_shared, now, &flowsta_certificates::NoRecords) {
            match secret.open(&me, &seed) {
                Some(opened) => out.push(crate::secret_check::Looked { team: record.state.rules.title.clone(), name: secret.name.clone(), opened }),
                None => missing = true,
            }
        }
    }
    Ok((out, missing, unread))
}

/// Writes down one use of a secret: who, when, and the command as approved.
pub(crate) async fn secret_used(state: &Arc<AppState>, team: &str, secret: &crate::team_secrets::Secret, command: &str) -> Result<(), String> {
    let (me, _, current, _, record) = open_team(state, team).await?;
    let now = crate::agreements::now_ms();
    let piece = crate::team_secrets::used(secret, command, &me, now, |text| sign_in(state, &record.state, &me, text, now))?;
    write(state, &current, &Piece::SecretUsed(piece)).await
}

/// The uses of a team's secrets on record, latest first.
pub(crate) async fn secret_uses(state: &Arc<AppState>, team: &str) -> Result<Vec<Value>, String> {
    let (_, _, _, pieces, record) = open_team(state, team).await?;
    Ok(crate::team_secrets::read_used(&record.state, &pieces.secrets_used, crate::agreements::now_ms(), &flowsta_certificates::NoRecords).into_iter().take(200).map(|used| json!({ "name": used.name, "by": used.by, "at": used.at, "command": used.command })).collect())
}

/// Hands each secret this identity can open to whoever may use it now and
/// has not been given it. True when something was written.
async fn hand_secrets_on(state: &Arc<AppState>, me: &str, current: &Secrets, pieces: &Pieces, team: &teams::State) -> Result<bool, String> {
    if pieces.secrets.is_empty() || !crate::phrase_keys::counts_in(state, team, me) {
        return Ok(false);
    }
    let Some(seed) = crate::delivery::identity_seed(state) else { return Ok(false) };
    let now = crate::agreements::now_ms();
    let mut wrote = false;
    for secret in crate::team_secrets::read(team, &pieces.secrets, &pieces.secrets_shared, now, &flowsta_certificates::NoRecords) {
        let (waiting, _) = crate::team_secrets::standing(team, &secret, now);
        if waiting.is_empty() {
            continue;
        }
        let Some(opened) = secret.open(me, &seed) else { continue };
        for to in waiting {
            let piece = crate::team_secrets::share(&secret, &opened, &to, me, now, |text| sign_in(state, team, me, text, now))?;
            write(state, current, &Piece::SecretShared(piece)).await?;
            wrote = true;
        }
    }
    Ok(wrote)
}

/// The format of what a registered app says it lets people do in a team.
const APP_DECLARES: &str = "flowsta.app-team-powers.v1";

/// What an app's registration says it lets people do in a team, as the
/// answers an agreement is written from: each power held by whoever the
/// app suggests. `None` when the app declares nothing, or declares
/// something an agreement cannot carry.
pub(crate) fn declared(value: &Value) -> Option<AppSetup> {
    if value["format"] != APP_DECLARES {
        return None;
    }
    let powers = value["powers"]
        .as_array()?
        .iter()
        .map(|one| {
            Some(AppPowerSetup {
                power: one["power"].as_str()?.to_string(),
                says: one["says"].as_str()?.to_string(),
                who: one["suggest"].as_str()?.to_string(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let app = AppSetup { app: value["app"].as_str()?.to_string(), powers };
    // The id a team's own secrets go by is no app's.
    if app.app == crate::team_secrets::APP {
        return None;
    }
    let checked = app_powers(std::slice::from_ref(&app)).ok()?;
    // In the order an agreement states them.
    let powers = checked.into_iter().map(|one| AppPowerSetup { power: one.power, says: one.says, who: if one.everyone { "everyone" } else { "run" }.to_string() }).collect();
    Some(AppSetup { app: app.app, powers })
}

/// An app that can be added to a team: what it says it lets people do
/// there, filled in with who holds each.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppOffer {
    /// The app's id in teams, then each power with who would hold it:
    /// what the agreement says now where the team has the app, what the
    /// app suggests otherwise.
    pub setup: AppSetup,
    /// The app's name and who registered it, as Flowsta's registry gives them.
    pub name: String,
    pub by: Option<String>,
    /// The team's agreement names this app already.
    pub added: bool,
    /// Where the team has the app: the app's words for each thing it has
    /// come to offer since, which nobody in the team holds yet.
    pub gained: Vec<String>,
    /// It can take the team's data off a device once its person is no
    /// longer in the team.
    pub removes: bool,
}

/// Whether an app's registration says it can do this once its person is no
/// longer in a team: `remove`, take the team's data off the device, or
/// `copy`, hand over what the person added.
pub(crate) fn leaving(declared: &Value, what: &str) -> bool {
    declared["format"] == APP_DECLARES && declared["leaving"].as_array().is_some_and(|can| can.iter().any(|one| one == what))
}

/// The same for each app connected here, by the id it has in teams.
fn apps_remove(state: &AppState) -> BTreeMap<String, bool> {
    let ids: Vec<String> = state.linked_third_party_apps.lock().unwrap().iter().filter_map(|app| app.client_id.clone()).collect();
    let kept = state.verified_apps.lock().unwrap();
    ids.iter().filter_map(|id| kept.get(id)?.team_powers.as_ref()).filter_map(|powers| Some((powers["app"].as_str()?.to_string(), leaving(powers, "remove")))).collect()
}

/// The apps to offer a team, of the registered apps connected to this
/// Vault: those that declare something for teams, one entry per app id,
/// in the order of their names.
fn offers(connected: &[crate::commands::VerifiedAppInfo], stands: &[AppSetup]) -> Vec<AppOffer> {
    let mut out: Vec<AppOffer> = Vec::new();
    for info in connected {
        let Some(mut setup) = info.team_powers.as_ref().and_then(declared) else { continue };
        if out.iter().any(|have| have.setup.app == setup.app) {
            continue;
        }
        let has = stands.iter().find(|have| have.app == setup.app);
        let mut gained = Vec::new();
        if let Some(has) = has {
            for one in &mut setup.powers {
                match has.powers.iter().find(|now| now.power == one.power) {
                    Some(now) => one.who = now.who.clone(),
                    None => gained.push(one.says.clone()),
                }
            }
        }
        out.push(AppOffer { setup, name: info.name.clone(), by: info.organization_name.clone(), added: has.is_some(), gained, removes: info.team_powers.as_ref().is_some_and(|powers| leaving(powers, "remove")) });
    }
    out.sort_by(|a, b| (a.name.to_lowercase(), &a.setup.app).cmp(&(b.name.to_lowercase(), &b.setup.app)));
    out
}

/// What the "Add an app" screen opens with.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct AppsOffered {
    pub apps: Vec<AppOffer>,
    /// Everyone in the team runs it, so there is no one else to give a power to.
    pub everyone_runs: bool,
    /// The roles that run it.
    pub run: Vec<String>,
    /// Each thing apps let people do in the team now, and the roles that may.
    pub held: std::collections::BTreeMap<String, Vec<String>>,
}

/// The apps this identity could add to a team: none for someone who may
/// not change its agreement. Each connected app's registration is read
/// again, so what an app declared since it was connected is here; the
/// copy kept at connecting stands in when Flowsta cannot be reached.
pub(crate) async fn apps_offered(state: &Arc<AppState>, team: &str) -> Result<AppsOffered, String> {
    let Some((_, current, stands)) = open_to_change(state, team).await? else { return Ok(AppsOffered::default()) };
    let Some(apps) = apps_stand(&current, &stands) else { return Ok(AppsOffered::default()) };
    let mut ids: Vec<String> = state.linked_third_party_apps.lock().unwrap().iter().filter_map(|app| app.client_id.clone()).collect();
    ids.sort();
    ids.dedup();
    futures::future::join_all(ids.iter().map(|id| crate::ipc_server::refresh_team_powers(state, id))).await;
    let connected: Vec<_> = {
        let kept = state.verified_apps.lock().unwrap();
        ids.iter().filter_map(|id| kept.get(id).cloned()).collect()
    };
    let mut held: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (role, powers) in &stands.rules.app_powers {
        for power in powers {
            held.entry(power.clone()).or_default().push(role.clone());
        }
    }
    let run = crate::team_page::who_run_it(&stands.rules);
    Ok(AppsOffered { apps: offers(&connected, &apps), held, everyone_runs: run.len() == stands.rules.roles.len(), run })
}

/// An app a team has that has come to offer more since.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppNews {
    pub name: String,
    /// The app's words for each thing nobody in the team holds yet.
    pub gained: Vec<String>,
}

/// Of the apps a team has, those that offer something the agreement does
/// not give anyone yet, for someone who may change the agreement; nothing
/// for anyone else. Read from what this Vault kept of each connected app's
/// registration (kept fresh whenever the app asks about teams): Flowsta is
/// not asked.
pub(crate) async fn apps_news(state: &Arc<AppState>, team: &str) -> Result<Vec<AppNews>, String> {
    let Some((_, current, stands)) = open_to_change(state, team).await? else { return Ok(Vec::new()) };
    let Some(apps) = apps_stand(&current, &stands) else { return Ok(Vec::new()) };
    let mut ids: Vec<String> = state.linked_third_party_apps.lock().unwrap().iter().filter_map(|app| app.client_id.clone()).collect();
    ids.sort();
    ids.dedup();
    let connected: Vec<_> = {
        let kept = state.verified_apps.lock().unwrap();
        ids.iter().filter_map(|id| kept.get(id).cloned()).collect()
    };
    Ok(news(offers(&connected, &apps)))
}

fn news(offers: Vec<AppOffer>) -> Vec<AppNews> {
    offers.into_iter().filter(|offer| offer.added && !offer.gained.is_empty()).map(|offer| AppNews { name: offer.name, gained: offer.gained }).collect()
}

/// What the apps a team has have come to offer since they were added.
#[tauri::command]
pub(crate) async fn team_apps_news(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<AppNews>, String> {
    apps_news(state.inner(), &team).await
}

/// The apps this identity could add to a team.
#[tauri::command]
pub(crate) async fn team_apps_offered(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<AppsOffered, String> {
    apps_offered(state.inner(), &team).await
}

/// A team as a connected app is told of it: the team, the person's part
/// in it, and what they may do in that app. Never who else is in it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppTeam {
    pub team: String,
    pub title: String,
    pub ended: bool,
    /// The roles this identity holds in the team.
    pub roles: Vec<String>,
    /// Each thing the agreement lets this identity do in the app.
    pub can: Vec<AppCan>,
    /// The app's tools that are paused in the team now: nothing of theirs is done while they are.
    pub paused: Vec<String>,
    /// The agreement lets this identity read what the team keeps.
    pub read: bool,
    /// The agreement lets this identity add to what the team keeps.
    pub contribute: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppCan {
    pub power: String,
    pub says: String,
    /// "do": they act. "ask": it takes a yes from others in the team each time, asked in the Vault.
    pub how: &'static str,
}

/// What the app is told of one team: `None` when the team's agreement
/// names nothing of the app.
fn app_team(me: &str, people: &[MemberOut], works: &WorksOut, app: &str) -> Option<(Vec<String>, Vec<AppCan>, Vec<String>)> {
    let tools: Vec<&ToolOut> = works.tools.iter().filter(|tool| tool.app == app).collect();
    if tools.is_empty() {
        return None;
    }
    let can = tools
        .iter()
        .flat_map(|tool| tool.parts.iter())
        .filter_map(|part| {
            let mine: Vec<&HeldOut> = part.held.iter().filter(|held| held.holders.iter().any(|holder| holder == me)).collect();
            // Held through two roles: the freer way is theirs.
            let how = if mine.iter().any(|held| held.how == "do") { "do" } else { "ask" };
            (!mine.is_empty()).then(|| AppCan { power: part.power.clone(), says: part.says.clone(), how })
        })
        .collect();
    let roles = people.iter().find(|one| one.did == me).map(|one| one.roles.clone()).unwrap_or_default();
    let paused = tools.iter().filter(|tool| tool.paused_by.is_some()).map(|tool| tool.tool.clone()).collect();
    Some((roles, can, paused))
}

/// Of the teams read on this device, those this identity is in whose
/// agreement names the app, as the app is told of them.
fn for_app(teams: &[TeamOut], app: &str) -> Vec<AppTeam> {
    teams
        .iter()
        .filter(|team| team.in_team)
        .filter_map(|team| {
            let (roles, can, paused) = app_team(&team.me, &team.people, team.works.as_ref()?, app)?;
            Some(AppTeam { team: team.team.clone(), title: team.title.clone(), ended: team.ended, roles, can, paused, read: team.i_may.contains(&"read"), contribute: team.i_may.contains(&"contribute") })
        })
        .collect()
}

/// The app's id in teams, for a connected app: from what its registration
/// declares, as kept when it was last read. `None` when it declares nothing.
pub(crate) fn team_app_id(state: &Arc<AppState>, client_id: &str) -> Option<String> {
    let kept = state.verified_apps.lock().unwrap();
    kept.get(client_id).and_then(|info| info.team_powers.as_ref()).and_then(declared).map(|app| app.app)
}

/// The person's teams that use the app, as a connected app is told of them.
pub(crate) async fn teams_for_app(state: &Arc<AppState>, app: &str) -> Result<Vec<AppTeam>, String> {
    Ok(for_app(&teams_out(state).await?, app))
}

/// What a program on this computer is told of a team its person is in:
/// nothing of who else is in it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct MineOut {
    pub team: String,
    pub title: String,
    /// The roles this identity holds there.
    pub roles: Vec<String>,
    /// The roles it may invite someone to.
    pub can_invite_as: Vec<String>,
    /// The roles it may give or take away.
    pub can_give: Vec<String>,
}

/// Of the teams read on this device, those this identity is in that go on.
pub(crate) fn mine(teams: &[TeamOut]) -> Vec<MineOut> {
    teams
        .iter()
        .filter(|team| team.in_team && !team.ended)
        .map(|team| MineOut {
            team: team.team.clone(),
            title: team.title.clone(),
            roles: team.people.iter().find(|p| p.did == team.me).map(|p| p.roles.clone()).unwrap_or_default(),
            can_invite_as: team.can_invite_as.clone(),
            can_give: team.can_give.clone(),
        })
        .collect()
}

/// A change a program on this computer asks its person to make to a team.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    /// Invite an identity, or an email address, to a role.
    Invite { who: String, email: bool, role: String },
    /// Give (`take` false) or take away a role.
    Role { who: String, role: String, take: bool },
}

/// The change `what` names in `team` and the sentence its person reads
/// before saying yes, or why it cannot be asked: someone who may not make
/// a change is not asked about it. `who` is an identity (or, for an
/// invite, an email address) and `shown` is how the person reads them.
pub(crate) fn asked_change(team: &TeamOut, what: &str, who: &str, shown: &str, role: &str) -> Result<(Asked, String), String> {
    if !team.in_team || team.ended {
        return Err("You are not in a team by that name.".into());
    }
    asked_in(&Standing { me: &team.me, title: &team.title, roles: &team.roles, can_invite_as: &team.can_invite_as, can_give: &team.can_give, people: &team.people }, what, who, shown, role)
}

/// What [`asked_change`] reads of a team.
pub(crate) struct Standing<'a> {
    pub me: &'a str,
    pub title: &'a str,
    pub roles: &'a [String],
    pub can_invite_as: &'a [String],
    pub can_give: &'a [String],
    pub people: &'a [MemberOut],
}

/// Whether the person may ask for this kind of change with this role at
/// all, whoever it is about: said before anyone is looked up.
fn may_ask_in(team: &Standing, what: &str, role: &str) -> Result<(), String> {
    if !team.roles.iter().any(|r| r == role) {
        return Err(format!("This team has no role by that name. Its roles: {}.", team.roles.iter().map(|role| role_says(role)).collect::<Vec<_>>().join(", ")));
    }
    match what {
        "invite" if team.can_invite_as.iter().any(|r| r == role) => Ok(()),
        "invite" => Err("You cannot invite someone to that role in this team.".into()),
        "give_role" | "take_role" if team.can_give.iter().any(|r| r == role) => Ok(()),
        "give_role" | "take_role" => Err("You cannot give or take away that role in this team.".into()),
        _ => Err("That is not something a program can ask for in a team.".into()),
    }
}

/// [`may_ask_in`] for a team as read here.
pub(crate) fn may_ask(team: &TeamOut, what: &str, role: &str) -> Result<(), String> {
    if !team.in_team || team.ended {
        return Err("You are not in a team by that name.".into());
    }
    may_ask_in(&Standing { me: &team.me, title: &team.title, roles: &team.roles, can_invite_as: &team.can_invite_as, can_give: &team.can_give, people: &team.people }, what, role)
}

/// Said for every change that does not fit the person it is about (in the
/// team already, not in it, holding the role or not): a program is not
/// told who is in a team.
const NOT_TO_THEM: &str = "That change cannot be made to them in this team.";

fn asked_in(team: &Standing, what: &str, who: &str, shown: &str, role: &str) -> Result<(Asked, String), String> {
    may_ask_in(team, what, role)?;
    if who == team.me {
        return Err("That is you. Change your own roles on the team's page in your Vault.".into());
    }
    let member = team.people.iter().find(|p| p.did == who);
    // The title is the team's own words: set apart from the sentence.
    let title = format!("\u{201c}{}\u{201d}", team.title);
    match what {
        "invite" => {
            if member.is_some() {
                return Err(NOT_TO_THEM.into());
            }
            let email = !who.starts_with("did:");
            let then = if email { " An email is sent to them." } else { "" };
            Ok((Asked::Invite { who: who.into(), email, role: role.into() }, format!("Invite {shown} to {title} as {}.{then}", role_says(role))))
        }
        _ => {
            let take = what == "take_role";
            let Some(member) = member.filter(|m| !m.keeper) else { return Err(NOT_TO_THEM.into()) };
            if member.roles.iter().any(|r| r == role) != take {
                return Err(NOT_TO_THEM.into());
            }
            let sentence = if take { format!("Take the role {} from {shown} in {title}.", role_says(role)) } else { format!("Give {shown} the role {} in {title}.", role_says(role)) };
            Ok((Asked::Role { who: who.into(), role: role.into(), take }, sentence))
        }
    }
}

/// Makes a change its person said yes to, as the team's page would: this
/// identity proposes and signs it. True when it is in the history now (an
/// invite waits for the person invited; other changes wait where the
/// agreement asks for more signatures).
pub(crate) async fn make_asked(state: &Arc<AppState>, team: &str, asked: &Asked) -> Result<bool, String> {
    match asked {
        Asked::Invite { who, email: true, role } => crate::email_invites::invite_to_team(state, team, who, vec![role.clone()], None, None, false).await.map(|_| false),
        Asked::Invite { who, email: false, role } => propose(state, team, json!({ "act": "add", "member": who, "kind": "person", "roles": [role] }), None).await.map(|_| false),
        Asked::Role { who, role, take } => {
            let change = member_change(if *take { "take_role" } else { "give_role" }, Some(who), Some(role)).ok_or("That is not something that can be done to a team.")?;
            propose(state, team, change, None).await.map(|(_, placed)| placed)
        }
    }
}

/// What a connected app is told of one identity it asked about in a team.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppMember {
    pub did: String,
    /// "person" or "ai" for someone in the team. `None` for anyone else,
    /// a computer that keeps copies for the team included.
    pub kind: Option<&'static str>,
    /// The powers the agreement lets them act on in the app now. A power
    /// held only by asking each time is not one of them, nor is one whose
    /// tool is paused.
    pub can: Vec<String>,
}

/// The answer to an app that asks about identities it met in a team's
/// space: nothing of anyone it did not name.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppMembers {
    pub team: String,
    /// Which of the team's homes this was read from.
    pub generation: u32,
    /// The newest point in the team's history here. What the app writes now
    /// names it: whether its author could do that is then asked of that
    /// point ([`could_for_app`]), and not of whoever holds the power later.
    pub point: String,
    /// The point this home began at.
    pub started: String,
    /// Always false: a team that has ended is answered as no such team.
    pub ended: bool,
    /// The app's tools that are paused in the team now.
    pub paused: Vec<String>,
    /// One for each identity asked about, in the order asked.
    pub members: Vec<AppMember>,
}

/// What the app is told of `who` in a team as its history reads at
/// `now`. `None` when the reader is not a person in the team, the team
/// has ended, or its agreement names nothing of the app.
///
/// Each answer is the library's own reading of that member's standing
/// ([`teams::State::membership`]): an AI that is paused, past its end
/// date or answered for by nobody may do nothing, an AI never does more
/// than who answers for it, and a power whose tool is paused is held by
/// nobody.
fn members_in(state: &teams::State, me: &str, app: &str, who: &[String], now: u64) -> Option<(Vec<String>, Vec<AppMember>)> {
    if state.ended || state.person(me).is_none() {
        return None;
    }
    let seen = works(state, me);
    let tools: Vec<&ToolOut> = seen.tools.iter().filter(|tool| tool.app == app).collect();
    if tools.is_empty() {
        return None;
    }
    let paused = tools.iter().filter(|tool| tool.paused_by.is_some()).map(|tool| tool.tool.clone()).collect();
    let own = format!("app:{app}:");
    let members = who
        .iter()
        .map(|did| {
            // Someone who came in through the team's link holds nothing in an app until the team gives them a role.
            let standing = state.membership(did, now).filter(|one| !matches!(one.kind, teams::Kind::Keeper | teams::Kind::ByLink));
            let kind = standing.as_ref().map(|one| if one.kind == teams::Kind::Ai { "ai" } else { "person" });
            let can = standing.map(|one| one.app_may.into_iter().filter(|power| power.starts_with(&own)).collect()).unwrap_or_default();
            AppMember { did: did.clone(), kind, can }
        })
        .collect();
    Some((paused, members))
}

/// What a connected app is told of the identities it names, in one of the
/// person's teams that uses it: whether each is in the team, as a person
/// or an AI, and what the agreement lets them do in the app. An app's own
/// network cannot read the team's history, so each member's copy of the
/// app asks its own Vault before it counts what someone else wrote. Only
/// the named team's history is read.
pub(crate) async fn check_for_app(state: &Arc<AppState>, team: &str, app: &str, who: &[String]) -> Result<Option<AppMembers>, String> {
    let me = crate::agreements::me(state).unwrap_or_default();
    let Some(held) = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team) else { return Ok(None) };
    let Ok(pieces) = read(state, &held).await else { return Ok(None) };
    let Ok((record, known)) = pieces.read_timed(&held.team, &flowsta_certificates::NoRecords) else { return Ok(None) };
    let Some(current) = held.current_by(&pieces, &record) else { return Ok(None) };
    if !began_here(&pieces, &record, &known, &current) {
        return Err("The change that moved this team has not reached this device yet.".into());
    }
    Ok(members_in(&record.state, &me, app, who, crate::agreements::now_ms()).map(|(paused, members)| AppMembers { team: team.to_string(), generation: current.generation, point: record.state.head.clone(), started: current.cause, ended: false, paused, members }))
}

/// True when the history here has the change this home began with. A home's
/// key can arrive before it, and a home can have lost its place before the
/// next one is here: what an app then signed, with this home's number and
/// the newest point read here, would name a point from before the home it
/// is in, and count for nobody for good.
fn began_here(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, current: &Secrets) -> bool {
    pieces.homes(record, known, &flowsta_certificates::NoRecords).iter().any(|(_, cause)| *cause == current.cause)
}

/// Something an app holds of a team, and what it wants to know of it:
/// could its author do this when they did it?
#[derive(Deserialize, Clone, Debug)]
pub(crate) struct Made {
    /// The identity that made it.
    pub who: String,
    /// One of the app's own powers. `None` asks only whether they were
    /// taking part in the team.
    #[serde(default)]
    pub power: Option<String>,
    /// The newest point in the team's history when it was made, as the
    /// record names it.
    pub at: String,
    /// The record's own time, Unix milliseconds.
    pub made: u64,
    /// The home whose space it was first made in, by its number.
    pub generation: u32,
    /// Other points it can't be older than: for a vote, its poll's.
    #[serde(default)]
    pub not_before: Vec<String>,
    /// Only a person counts, no AI.
    #[serde(default)]
    pub person: bool,
}

/// The answers, in the order asked: "yes", "no" or "not_known".
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct CouldOut {
    pub team: String,
    /// The newest point in the history they were read from. The answers
    /// belong to it: once it is another they are asked for again, and one
    /// that is not known also a day later, since a change that lost its
    /// place arrives without moving this.
    pub point: String,
    pub answers: Vec<&'static str>,
}

/// [`Made`], answered from a history. Nothing is older than the change
/// that began the home it was made in, whatever the record says. That
/// change is this history's own word for the number: where two homes had
/// one number for a moment, what was made in the one that lost its place
/// is a no, as the same would be for somebody it was made to keep out.
fn could_in(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, asked: &[Made], now: u64) -> Result<Vec<&'static str>, String> {
    use flowsta_team_history::{Could, Did};
    let records = flowsta_certificates::NoRecords;
    let founding = pieces.founding.as_ref().ok_or("This team's founding agreement has not arrived yet.")?;
    let homes = pieces.homes(record, known, &records);
    let began = |generation: u32| (generation as usize).checked_sub(1).and_then(|at| homes.get(at)).map(|(_, cause)| cause.as_str());
    let limits: Vec<Option<Vec<&str>>> = asked.iter().map(|one| Some([began(one.generation)?].into_iter().chain(one.not_before.iter().map(String::as_str)).collect())).collect();
    let mut entries = pieces.entries.clone();
    entries.extend(pieces.aside.iter().filter(|entry| !pieces.entries.contains(entry)).cloned());
    // A change that is here and has neither taken its place nor lost it: it
    // waits for its time, or for one before it. Read from the point before
    // it, what was made since would be a no today and a yes later.
    let line: std::collections::BTreeSet<&str> = record.applied.iter().map(|applied| applied.hash.as_str()).collect();
    let all = Pieces { entries: entries.clone(), ..Pieces::default() };
    let here: std::collections::BTreeSet<String> = entries.iter().map(teams::Entry::hash).collect();
    let named: std::collections::BTreeSet<&str> = asked.iter().flat_map(|one| [one.at.as_str()].into_iter().chain(one.not_before.iter().map(String::as_str))).filter(|point| here.contains(*point) && !line.contains(point)).collect();
    let lost: std::collections::BTreeSet<String> = all.lost(record, named.iter().copied()).into_iter().collect();
    let waits = |point: &str| named.contains(point) && !lost.contains(point);
    // A home this history has not come to yet: its change may be on the way.
    let here: Vec<(usize, Did)> = asked
        .iter()
        .zip(&limits)
        .enumerate()
        .filter(|(_, (one, _))| !waits(&one.at) && !one.not_before.iter().any(|point| waits(point)))
        .filter_map(|(n, (one, limits))| Some((n, Did { who: &one.who, power: one.power.as_deref(), at: &one.at, made: one.made, not_before: limits.as_deref()?, person: one.person })))
        .collect();
    let history = flowsta_team_history::History { founding, founding_signed: &pieces.founding_signed, entries: &entries, heads: &pieces.heads, proposals: &[], timed: &[], holders: None };
    let questions: Vec<Did> = here.iter().map(|(_, did)| *did).collect();
    let mut answers = vec!["not_known"; asked.len()];
    for ((n, _), could) in here.iter().zip(history.could(record, known, &questions, &records, now)?) {
        answers[*n] = match could {
            Could::Yes => "yes",
            Could::No => "no",
            Could::NotKnown => "not_known",
        };
    }
    Ok(answers)
}

/// Whether the authors of what an app holds of a team could do it when
/// they did it. Read from the team's history as this device holds it. The
/// caller has made sure that the app holds a space of the team here: it is
/// answered for a team that ended, too, and for one its person is no
/// longer in, as long as the app holds something of it. `None` for a team
/// this Vault holds nothing of.
pub(crate) async fn could_for_app(state: &Arc<AppState>, team: &str, asked: &[Made]) -> Result<Option<CouldOut>, String> {
    // One at a time: each reads the whole history.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let Some(held) = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team) else { return Ok(None) };
    let pieces = read(state, &held).await?;
    if pieces.missed {
        return Err("This team's home has not reached this device yet.".into());
    }
    let (record, known) = pieces.read_timed(&held.team, &flowsta_certificates::NoRecords)?;
    let answers = could_in(&pieces, &record, &known, asked, crate::agreements::now_ms())?;
    Ok(Some(CouldOut { team: team.to_string(), point: record.state.head, answers }))
}

/// A team's space for one app: what the app needs to run a private
/// network only the team's members can join, and to seal what it keeps
/// there. Made from the home's seed and the team's key for one registered app alone, so it is
/// the same in every member's Vault, different for every app, and says
/// nothing of the team's own home or of another app's space.
///
/// It is made for the registered app that asks (its client id), not only
/// for the id the app goes by in teams: another app that declared the
/// same id would be handed another space, whatever Flowsta's registry
/// says of who holds the id.
///
/// The space follows the team's home. When someone goes the team
/// moves to a new home, and from then each member's Vault gives the new
/// space as soon as it holds the new home: until every member's Vault
/// has it, members can be on different spaces, and whoever went
/// still knows the old one. An app moves its data when `generation`
/// goes up. A space whoever went knows is not given again.
#[derive(Serialize, Clone, PartialEq)]
pub(crate) struct Space {
    pub team: String,
    pub app: String,
    /// Which of the team's homes it comes from, by its number.
    pub generation: u32,
    /// The point in the team's history this home began at: the change that
    /// caused it, or the team's id for the first. Nothing in the space was
    /// made before it.
    #[serde(rename = "started")]
    pub home: String,
    /// The space's own name, 32 hex characters. The number alone does not
    /// name it: where two changes were made at once, the team can be in
    /// one home for a moment and then in another of the same number. An
    /// app keeps one network for each name. It opens nothing.
    pub space: String,
    /// The network seed, 64 hex characters.
    pub network_seed: String,
    /// The space's key, 32 bytes in base64.
    pub key: String,
    /// This device had the time to hear what the team did while it was off,
    /// and hears it now. Until then the team can have moved on from this
    /// space without this Vault knowing: what an app finds in it may have
    /// been written by someone who was removed.
    pub caught_up: bool,
}

// Never printed.
impl std::fmt::Debug for Space {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Space {{ team: {}, app: {}, generation: {} }}", self.team, self.app, self.generation)
    }
}

/// One 32-byte value made from the home's secrets (`root`) for
/// a purpose, a team, an app (its id in teams and its client id) and a
/// generation. The parts are set apart by a byte none of them holds.
///
/// The network seed is made from the home's seed and the team's key
/// together, and the space's key from the team's key. Whoever holds the
/// home's seed alone (a computer that keeps copies for the team and holds
/// no key) can't work out which network an app's space runs on, so it
/// can't join it: an app may keep things there that are not sealed.
fn space_part(root: &[u8], purpose: &str, secrets: &Secrets, app: &str, client_id: &str) -> [u8; 32] {
    use hmac::{Hmac, Mac};
    let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(root).expect("a key of any length");
    for part in ["flowsta.team-space.v3", purpose, &secrets.team, app, client_id, &secrets.generation.to_string()] {
        mac.update(part.as_bytes());
        mac.update(&[0]);
    }
    mac.finalize().into_bytes().into()
}

/// True for an id made of letters, digits, '.', '_' and '-' only.
fn plain_id(id: &str, most: usize) -> bool {
    !id.is_empty() && id.len() <= most && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// The space of the registered app `client_id`, known in teams as `app`,
/// in the home these secrets open. `None` when the secrets do not hold
/// or either id is not a plain one.
fn space_of(secrets: &Secrets, app: &str, client_id: &str) -> Option<Space> {
    let key = secrets.key_bytes().filter(|_| secrets.holds())?;
    if !plain_id(app, 64) || !plain_id(client_id, 128) || secrets.team.contains('\0') {
        return None;
    }
    let both = [secrets.seed.as_bytes(), &[0], &key].concat();
    Some(Space {
        team: secrets.team.clone(),
        app: app.to_string(),
        generation: secrets.generation,
        home: secrets.cause.clone(),
        space: hex::encode(&space_part(&both, "name", secrets, app, client_id)[..16]),
        network_seed: hex::encode(space_part(&both, "seed", secrets, app, client_id)),
        key: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, space_part(&key, "key", secrets, app, client_id)),
        caught_up: false,
    })
}

/// The space of a registered app in one of the person's teams: only for a
/// team they are in, that goes on, and whose agreement names the app.
/// Anything else is one answer, `None`, so an app learns nothing of a
/// team that has not added it. An error when the team is theirs and its
/// home has not reached this device yet.
pub(crate) async fn space_for_app(state: &Arc<AppState>, team: &str, app: &str, client_id: &str) -> Result<Option<Space>, String> {
    if !teams_for_app(state, app).await?.iter().any(|one| one.team == team && !one.ended) {
        return Ok(None);
    }
    // Asked before the home is read: what is said of it then holds for what is read.
    let caught_up = crate::agreements::me(state).is_some_and(|me| crate::team_past::caught_up(&me, team, crate::agreements::now_ms()));
    // In the team, and its home has not reached this device: not "no such team".
    let not_here = || "This team's home has not reached this device yet.".to_string();
    let held = held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team).ok_or_else(not_here)?;
    let secrets = match held.now {
        Some(_) => held.current().cloned(),
        // Before this device's first round: never the space of a home the team is no longer in.
        None => {
            let pieces = read(state, &held).await?;
            let record = pieces.read(team, &flowsta_certificates::NoRecords)?;
            held.current_by(&pieces, &record)
        }
    };
    Ok(space_of(&secrets.ok_or_else(not_here)?, app, client_id).map(|space| Space { caught_up, ..space }))
}

/// Where a link from an app opens the Vault: New team, or a team's "Add
/// an app". The link only says where to open; it changes nothing.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct TeamLink {
    /// The team to open on "Add an app". `None`: New team.
    pub team: Option<String>,
    /// A team's code, from a link to ask to join it.
    pub join: Option<String>,
}

/// The link as the operating system hands it to the Vault:
/// `flowsta://teams/v1` or `flowsta://teams/v1?team=<the team's id>`.
pub(crate) fn link_from_url(url: &str) -> Option<TeamLink> {
    let rest = url.trim().strip_prefix("flowsta://teams/v1")?;
    if rest.is_empty() || rest == "?" {
        return Some(TeamLink { team: None, join: None });
    }
    if let Some(code) = rest.strip_prefix("?join=") {
        return crate::team_join::plain_code(code.split('&').next()?).map(|code| TeamLink { team: None, join: Some(code) });
    }
    let team = rest.strip_prefix("?team=")?.split('&').next()?;
    let shaped = (1..=128).contains(&team.len()) && team.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    shaped.then(|| TeamLink { team: Some(team.to_string()), join: None })
}

/// The last such link handed over and not yet shown: the Vault may be
/// locked, starting, or on another page.
static HELD_LINK: std::sync::Mutex<Option<TeamLink>> = std::sync::Mutex::new(None);

/// Holds a link to Teams for the page. False when the URL is not one.
pub(crate) fn hold_link(url: &str) -> bool {
    let Some(link) = link_from_url(url) else { return false };
    *HELD_LINK.lock().unwrap() = Some(link);
    true
}

/// The link to Teams that is waiting, once: the page that takes it shows it.
#[tauri::command]
pub(crate) fn team_link_take() -> Option<TeamLink> {
    HELD_LINK.lock().unwrap().take()
}

/// Whether a link to Teams is waiting, without taking it.
#[tauri::command]
pub(crate) fn team_link_waiting() -> bool {
    HELD_LINK.lock().unwrap().is_some()
}

/// The Change screen's opening state for a team. `None` when this
/// identity may not change its agreement, or the agreement is not one
/// the screen writes.
pub(crate) async fn change_open(state: &Arc<AppState>, team: &str) -> Result<Option<Answers>, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if record.state.ended || !record.state.may_change(&me) {
        return Ok(None);
    }
    Ok(current_agreement(&pieces, &record).and_then(|document| read_setup(&document, &record.state)))
}

/// What the answers would change, in the agreement's sentences, before
/// anything is signed.
pub(crate) async fn change_preview(state: &Arc<AppState>, team: &str, setup: &Setup, keep: &[String]) -> Result<ChangedOut, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    let current = current_agreement(&pieces, &record).ok_or("The team's agreement is not here yet.")?;
    let next = changed_agreement(&current, &record.state, &me, setup, keep, crate::agreements::now_ms())?;
    Ok(shown_change(&current, Some(&record.state), &next))
}

/// Proposes the new version and signs it. It holds once everyone the
/// agreement asks has signed. Gives whether it is in force already.
pub(crate) async fn change_agreement(state: &Arc<AppState>, team: &str, setup: &Setup, keep: &[String]) -> Result<bool, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    let current = current_agreement(&pieces, &record).ok_or("The team's agreement is not here yet.")?;
    let next = changed_agreement(&current, &record.state, &me, setup, keep, crate::agreements::now_ms())?;
    propose(state, team, new_version(next, stage_now(&record.state).as_deref()), None).await.map(|(_, placed)| placed)
}

#[tauri::command]
pub(crate) async fn team_change_open(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<Option<Answers>, String> {
    change_open(state.inner(), &team).await
}

#[tauri::command]
pub(crate) async fn team_change_preview(team: String, setup: Setup, keep: Vec<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<ChangedOut, String> {
    change_preview(state.inner(), &team, &setup, &keep).await
}

#[tauri::command]
pub(crate) async fn team_change_agreement(team: String, setup: Setup, keep: Vec<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    change_agreement(state.inner(), &team, &setup, &keep).await
}

/// How a team works, sentence by sentence, made from its rules; and
/// whether this identity may change them.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct RulesOut {
    pub sentences: Vec<crate::team_rules::Sentence>,
    /// The few rules shown first, each in a few words.
    pub facts: Vec<crate::team_rules::Fact>,
    pub i_may_change: bool,
    /// The agreement these are the rules of. A change names it, so that
    /// what was looked at is what is changed.
    pub version: String,
    /// The answer each rule a page can change has now, by its sentence's id.
    /// Empty where the agreement holds more than is changed from here.
    pub answers: serde_json::Map<String, Value>,
    /// One person can change the agreement, others are in the team, and
    /// nobody is named to take over: the page asks, quietly.
    pub ask_who_takes_over: bool,
    /// The team's roles, for a step to be of.
    pub roles: Vec<String>,
    /// Those of them that can be taken away: nobody holds them, and they
    /// name nobody who started the team.
    pub free_roles: Vec<String>,
    /// For each count that can become steps: the role its first step would be of.
    pub step_starts: serde_json::Map<String, Value>,
    /// The words its people wrote, and what each role is there for.
    pub words: Vec<crate::team_words::WordsOut>,
    pub about: Vec<crate::team_words::AboutOut>,
    /// Who it names, where a sentence says only "the person it names".
    pub named: Vec<crate::team_words::NamedOut>,
    /// The agreement holds something that is not shown here.
    pub holds_more: bool,
}

pub(crate) async fn rules_of(state: &Arc<AppState>, team: &str) -> Result<RulesOut, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    let stands = crate::team_words::Stands::of(&record.state);
    let rules = &stands.rules;
    let i_may_change = !record.state.ended && record.state.may_change(&me);
    // Changed from here only where the agreement in force is one a new version of it could be shown in full.
    let here = i_may_change && record.state.happened.is_empty() && current_agreement(&pieces, &record).is_some_and(|current| changed_by_sentence(&current));
    let people = record.state.members.iter().filter(|member| member.kind == teams::Kind::Person).count();
    let founders = current_agreement(&pieces, &record).map(|current| crate::team_rules::founders_roles(&current)).unwrap_or_default();
    let free_roles = if here && rules.roles.len() > 1 { rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| !founders.contains(role) && !role_is_held(&record.state, role)).collect() } else { Vec::new() };
    let said = current_agreement(&pieces, &record).and_then(|current| crate::team_words::said(&current, Some(&stands)));
    Ok(RulesOut {
        holds_more: said.is_none(),
        words: said.as_ref().map(|said| said.words.clone()).unwrap_or_default(),
        about: crate::team_words::about_of(rules),
        named: crate::team_words::named_in(rules),
        free_roles,
        sentences: crate::team_rules::shown(rules),
        facts: crate::team_rules::facts(rules),
        i_may_change,
        version: version_of(&record.state),
        answers: if here { crate::team_rules::answers(rules) } else { Default::default() },
        roles: rules.roles.iter().map(|(role, _)| role.clone()).collect(),
        step_starts: if here { crate::team_rules::step_starts(rules) } else { Default::default() },
        // Asked again once the person named can change the agreement
        // themselves: until someone else is chosen, no change to it is made.
        ask_who_takes_over: here && people > 1 && (rules.if_someone_cannot_act == teams::IfSomeoneCannotAct::NobodyYet || named_can_change(&record.state, rules)),
    })
}

/// Whether a rule of this agreement is changed by its sentence: its words
/// are this Vault's own, now or as the setup screen wrote them, and
/// written again from its rules it is one shown in full.
fn changed_by_sentence(current: &Value) -> bool {
    (crate::team_rules::says_what_it_states(&crate::team_words::alone(current)).is_some() || read_document(current).is_some()) && crate::team_rules::could_change(current)
}

/// The next version of the team's agreement with these rules changed,
/// and what changes, in sentences.
async fn rule_change_of(state: &Arc<AppState>, team: &str, version: &str, edits: &[crate::team_rules::RuleEdit]) -> Result<(Value, Vec<crate::team_rules::RuleChange>, Option<String>), String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if record.state.ended || !record.state.may_change(&me) {
        return Err("Only those who run the team change its agreement.".into());
    }
    if version_of(&record.state) != version {
        return Err("The team's agreement changed while this was open. Look at it again before changing it.".into());
    }
    let current = current_agreement(&pieces, &record).ok_or("The team's agreement is not here yet.")?;
    if !changed_by_sentence(&current) {
        return Err("This team's agreement holds more than can be changed from here yet.".into());
    }
    names_people_in_the_team(&record.state, edits)?;
    let ended: Vec<String> = record.state.rules_ended.iter().map(|(rule, _)| rule.clone()).collect();
    let next = crate::team_rules::next_version_after(&current, &record.state.rules.hash, !record.state.happened.is_empty(), &ended, &me, edits, &crate::agreements::moment_text(crate::agreements::now_ms()))?;
    // Said after what can never be: a role that names who started the team
    // stays, and nobody is asked to take it from people first.
    if edits.iter().any(|edit| edit.value == "take_away" && edit.rule.strip_prefix("role.").is_some_and(|role| role_is_held(&record.state, role))) {
        return Err("Someone holds this role. Take it from them first.".into());
    }
    // The team refuses a version that names, to take over, someone who
    // can change the agreement themselves. Said here, before anything is
    // signed: signed, it would wait and never be made.
    would_hold(&record.state, &teams::rules(&next.0).map_err(|_| "The new version does not read.")?.0)?;
    Ok((next.0, next.1, stage_now(&record.state)))
}

/// The team with the people it has under other rules: each person holds
/// their roles by the names those give them.
fn under(state: &teams::State, new: &teams::Rules) -> teams::State {
    let called = |role: &String| new.was.iter().find(|(_, before)| before == role).map(|(now, _)| now.clone()).unwrap_or_else(|| role.clone());
    let mut next = state.clone();
    next.rules = new.clone();
    for member in &mut next.members {
        member.roles = member.roles.iter().map(called).collect();
        member.answers_to_role = member.answers_to_role.as_ref().map(called);
    }
    next
}

/// The people who take part now.
fn here(state: &teams::State) -> Vec<&teams::Member> {
    state.members.iter().filter(|member| member.kind == teams::Kind::Person && member.away.is_none() && !state.is_suspended(&member.did)).collect()
}

/// Whether the people there are could make this kind of change at all.
fn could_make(state: &teams::State, rules: &teams::Rules, kind: &str, power: teams::May) -> bool {
    let next = under(state, rules);
    let here = here(&next);
    match rules.path(kind) {
        Some(path) => path.steps.iter().all(|step| match &step.of {
            teams::StepOf::Role(role) => here.iter().filter(|member| member.roles.contains(role)).count() >= if let flowsta_agreements::Needed::Count(count) = step.needed { count as usize } else { 1 },
            teams::StepOf::Confirmed(_) => true,
        }),
        None => here.iter().any(|member| rules.may_of(&member.roles).contains(&power)),
    }
}

/// A role these rules have that nobody in the team holds and nobody
/// there could ever give, or let someone in with: people do so only for
/// a role that can do no more than they can. One that was so already is
/// left as it is.
fn out_of_hands(state: &teams::State, new: &teams::Rules) -> Option<String> {
    let could = |rules: &teams::Rules, role: &str| {
        let next = under(state, rules);
        // Letting someone in with a role that has a say takes what giving
        // that role takes too, so being able to let people in is not enough.
        let by_steps = rules.path("give_role").is_some();
        let given = by_steps || rules.roles.iter().any(|(_, may)| may.contains(&teams::May::GiveRole));
        let has_a_say = given && (rules.may(role).iter().any(|power| teams::COUNTED.contains(power) && (by_steps || *power != teams::May::AddMember)) || rules.all_paths().iter().any(|(_, path)| path.roles().iter().any(|have| have == role)));
        [("give_role", teams::May::GiveRole), ("add_member", teams::May::AddMember)].into_iter().any(|(kind, power)| {
            (kind == "give_role" || !has_a_say)
                && could_make(state, rules, kind, power)
                && match rules.path(kind) {
                    Some(path) => rules.covered(&[role], &path.counted_roles()),
                    // Counted as the library counts it (`State::count`): those who
                    // can do all the role can. A share is a share of them; a number
                    // is never more than the people who give roles at all.
                    None => {
                        let all: Vec<&teams::Member> = here(&next).into_iter().filter(|member| rules.may_of(&member.roles).contains(&power)).collect();
                        let could = all.iter().filter(|member| rules.covered(&[role], &member.roles)).count();
                        could > 0 && could >= match rules.needed(power) {
                            Some(flowsta_agreements::Needed::Share(share)) => share.of(could),
                            Some(needed) => needed.of(all.len()).min(all.len()),
                            None => all.len(),
                        }
                    }
                }
        })
    };
    let next = under(state, new);
    let before = |role: &String| new.was.iter().find(|(now, _)| now == role).map_or_else(|| role.clone(), |(_, before)| before.clone());
    new.roles
        .iter()
        .map(|(role, _)| role)
        .find(|role| !role_is_held(&next, role) && !could(new, role) && (!state.rules.has_role(&before(role)) || could(&state.rules, &before(role))))
        .cloned()
}

/// Whether the team, with the people it has, could go on under these
/// rules: what it would refuse once everyone had signed is said before
/// anyone does. Each person holds their roles by the names the new
/// version gives them.
fn would_hold(state: &teams::State, new: &teams::Rules) -> Result<(), String> {
    let next = under(state, new);
    let may = |power: teams::May| here(&next).iter().filter(|member| new.may_of(&member.roles).contains(&power)).count();
    let enough = |kind: &str, power: teams::May| could_make(state, new, kind, power);
    if !enough("change_agreement", teams::May::ChangeAgreement) || may(teams::May::ChangeAgreement) == 0 {
        return Err("Then nobody in the team could change its agreement. Give someone a role that can first.".into());
    }
    if !enough("add_member", teams::May::AddMember) {
        return Err("Then nobody in the team could invite people. Give someone a role that can first.".into());
    }
    if new.if_someone_cannot_act == teams::IfSomeoneCannotAct::NobodyYet && may(teams::May::ChangeAgreement) > 1 {
        return Err("Then more than one person could change this agreement, so it has to say who takes over if one of them can no longer take part. Choose that first.".into());
    }
    if named_can_change(&next, new) {
        return Err(NAMED_CAN_CHANGE.into());
    }
    for ai in next.members.iter().filter(|member| member.kind == teams::Kind::Ai) {
        if !ai.roles.iter().all(|role| new.open_to_an_ai(role)) {
            return Err("An AI in the team holds that role, and an AI can only read, add, pool and train. Take the role from it first.".into());
        }
        let theirs = match (ai.answers_to.as_deref().and_then(|did| next.person(did)), &ai.answers_to_role) {
            (Some(person), _) => person.roles.clone(),
            (None, Some(role)) => vec![role.clone()],
            (None, None) => Vec::new(),
        };
        if !new.covered(&ai.roles, &theirs) {
            return Err("Then an AI in the team could do more than whoever answers for it.".into());
        }
    }
    Ok(())
}

/// Whether anyone in the team holds a role, or an AI answers to it.
fn role_is_held(state: &teams::State, role: &str) -> bool {
    state.members.iter().any(|member| member.roles.iter().any(|held| held == role) || member.answers_to_role.as_deref() == Some(role))
}

/// Whoever a rule names, to take over or to settle a tie, is a person in the team.
fn names_people_in_the_team(state: &teams::State, edits: &[crate::team_rules::RuleEdit]) -> Result<(), String> {
    for (rule, field, why) in [("cannot_act", "named", "Whoever takes over is a person in the team."), ("tie_breaker", "who", "Whoever settles a tie is a person in the team.")] {
        for who in edits.iter().filter(|edit| edit.rule == rule).filter_map(|edit| edit.value.get(field).and_then(Value::as_str)) {
            if !state.members.iter().any(|member| member.did == who && member.kind == teams::Kind::Person) {
                return Err(why.into());
            }
        }
    }
    Ok(())
}

const NAMED_CAN_CHANGE: &str = "The person this agreement names to take over can now change it themselves. Choose who takes over first.";

/// Whether these rules name, to take over, a member who may change the
/// agreement under them: a version of the agreement the team refuses.
fn named_can_change(state: &teams::State, rules: &teams::Rules) -> bool {
    match &rules.if_someone_cannot_act {
        teams::IfSomeoneCannotAct::Named { who, .. } => state.members.iter().any(|member| member.did == *who && rules.may_of(&member.roles).contains(&teams::May::ChangeAgreement)),
        _ => false,
    }
}

/// What changing these rules would change, before anything is signed.
pub(crate) async fn rule_preview(state: &Arc<AppState>, team: &str, version: &str, edits: &[crate::team_rules::RuleEdit]) -> Result<Vec<crate::team_rules::RuleChange>, String> {
    rule_change_of(state, team, version, edits).await.map(|(_, changed, _)| changed)
}

/// Proposes the new version and signs it. Gives whether it is in force already.
pub(crate) async fn rule_change(state: &Arc<AppState>, team: &str, version: &str, edits: &[crate::team_rules::RuleEdit]) -> Result<bool, String> {
    let (document, _, stage) = rule_change_of(state, team, version, edits).await?;
    propose(state, team, new_version(document, stage.as_deref()), None).await.map(|(_, placed)| placed)
}

#[tauri::command]
pub(crate) async fn team_rules(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<RulesOut, String> {
    rules_of(state.inner(), &team).await
}

#[tauri::command]
pub(crate) async fn team_rule_preview(team: String, version: String, edits: Vec<crate::team_rules::RuleEdit>, state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<crate::team_rules::RuleChange>, String> {
    rule_preview(state.inner(), &team, &version, &edits).await
}

#[tauri::command]
pub(crate) async fn team_rule_change(team: String, version: String, edits: Vec<crate::team_rules::RuleEdit>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    rule_change(state.inner(), &team, &version, &edits).await
}

// ---- A team's agreement as a page of blocks ----

/// A team's page, for whoever is in it.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct PageOut {
    pub title: String,
    pub is_a: Option<String>,
    #[serde(flatten)]
    pub page: crate::team_page::Page,
    /// The agreement this is the page of. A change names it.
    pub version: String,
    pub i_may_change: bool,
    /// The roles that stay on the page: someone holds them, or they name
    /// who started the team.
    pub held: Vec<String>,
    /// When this version was made, as it says itself.
    pub made_at: Option<String>,
    /// Who signed it.
    pub signed_by: Vec<String>,
}

/// Who signed the version of a team's agreement that holds: those on the
/// change that made it, or everyone it was between, for the one the team
/// was founded with.
fn version_signed(current: &Value, record: &teams::Record) -> Vec<String> {
    let change = record.applied.iter().rev().find(|applied| matches!(applied.entry.proposal.act, teams::Act::ChangeAgreement { .. }));
    let mut signed: Vec<String> = match change {
        Some(applied) => applied.entry.signatures.iter().map(|signature| signature.signer.clone()).collect(),
        None => current["blocks"].as_array().into_iter().flatten().filter(|block| block["block"] == "parties").filter_map(|block| block["roles"].as_object()).flat_map(|roles| roles.values()).filter_map(Value::as_array).flatten().filter_map(|who| who.as_str().map(String::from)).collect(),
    };
    let mut seen = std::collections::HashSet::new();
    signed.retain(|who| seen.insert(who.clone()));
    signed
}

/// What a team's page shows before its change is signed.
#[derive(Serialize, Clone, Debug, Default)]
pub(crate) struct PageChangeOut {
    pub missing: Vec<crate::team_page::Missing>,
    /// The parts whose rules differ.
    pub parts: Vec<String>,
    /// Every sentence that differs, at its part.
    pub rules: Vec<crate::team_page::PartChange>,
    /// All that whoever signs it is shown.
    pub changed: Option<ChangedOut>,
    /// What this version takes to be in force once whoever looks at it
    /// has signed, as it is counted for this very version.
    pub takes: String,
    /// The mark of the version this shows. It is signed with that, and
    /// not where the version would be another one by then.
    pub seen: String,
    /// The step in force where it was written ([`stage_now`]).
    #[serde(skip)]
    pub stage: Option<String>,
}

/// The page of a team. None where its agreement holds more than a page of
/// blocks does, or something not shown.
pub(crate) async fn page_of(state: &Arc<AppState>, team: &str) -> Result<Option<PageOut>, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    let stands = crate::team_words::Stands::of(&record.state);
    let rules = &stands.rules;
    let Some(current) = current_agreement(&pieces, &record) else { return Ok(None) };
    let Some(said) = crate::team_words::said(&current, Some(&stands)).filter(|_| crate::team_page::holds(rules) && changed_by_sentence(&current)) else { return Ok(None) };
    let founders = crate::team_rules::founders_roles(&current);
    Ok(Some(PageOut {
        title: rules.title.clone(),
        is_a: rules.is_a.clone(),
        // Words that come with a step are in the step.
        page: crate::team_page::page_of(rules, &said.words.into_iter().filter(|one| one.step.is_none()).collect::<Vec<_>>()),
        version: version_of(&record.state),
        i_may_change: !record.state.ended && record.state.may_change(&me),
        held: rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| founders.contains(role) || role_is_held(&record.state, role)).collect(),
        made_at: current["made_at"].as_str().map(String::from),
        signed_by: version_signed(&current, &record),
    }))
}

/// What a new version takes, counted for that version and for the person
/// who would sign it first. Refused where no signatures would be enough.
fn version_takes(state: &teams::State, document: &Value, me: &str) -> Result<String, String> {
    let act = teams::Act::ChangeAgreement { document: document.clone(), stage: stage_now(state) };
    let progress = state.progress(&act, &[me.to_string()]);
    // A step nobody is left to sign asks for nobody, and is never met.
    if progress.needed == 0 {
        return Err("Nobody can change this agreement as it stands: a step of it is for a role that nobody in the team holds now. Give someone that role first.".into());
    }
    // Everyone in the team signing is the one way past the days it is shown for.
    let people = state.members.iter().filter(|member| member.kind == teams::Kind::Person && member.away.is_none()).count();
    let days = match state.rules.objection {
        teams::Objection::Holds { notice_days, .. } | teams::Objection::Stops { notice_days } if state.showing(&act, "", &[me.to_string()]) != teams::Showing::Free => Some(notice_days),
        _ => None,
    };
    let shown = |by_all: bool| days.filter(|_| !by_all).map(|days| format!(" It is shown to the team for {days} {} before it is made.", if days == 1 { "day" } else { "days" })).unwrap_or_default();
    if progress.complete() {
        return Ok(format!("Your signature is enough.{}", shown(false)));
    }
    if !progress.must_sign.is_empty() {
        return Ok("Every person in the team signs this.".into());
    }
    // One person can count in two steps, so steps are said one by one.
    let steps: Vec<String> = progress
        .steps
        .iter()
        .filter(|step| !step.passed_over)
        .filter_map(|step| match &step.of {
            teams::StepOf::Role(role) => Some(format!("{} with the role {}", step.needed, crate::team_rules::role_says(role))),
            teams::StepOf::Confirmed(_) => None,
        })
        .collect();
    if steps.is_empty() {
        return Ok(format!("It takes {} signatures, yours among them.{}", progress.needed, shown(progress.needed >= people)));
    }
    Ok(format!("It takes these signatures: {}.{}", crate::team_rules::join_steps(&steps), shown(false)))
}

/// The next version of a team's agreement with this page: the document,
/// the parts whose rules differ, and all that is shown of it. Or what the
/// page still has to have said.
async fn page_change_of(state: &Arc<AppState>, team: &str, version: &str, title: &str, is_a: Option<&str>, blocks: &[crate::team_page::Block]) -> Result<Result<(Value, PageChangeOut), Vec<crate::team_page::Missing>>, String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if record.state.ended || !record.state.may_change(&me) {
        return Err("Only those who run the team change its agreement.".into());
    }
    if version_of(&record.state) != version {
        return Err("The team's agreement changed while this was open. Look at it again before changing it.".into());
    }
    let current = current_agreement(&pieces, &record).ok_or("The team's agreement is not here yet.")?;
    page_changed(&current, &record.state, &me, title, is_a, blocks, crate::agreements::now_ms())
}

/// The same, from the agreement and the team as they stand.
fn page_changed(current: &Value, state: &teams::State, me: &str, title: &str, is_a: Option<&str>, blocks: &[crate::team_page::Block], now: u64) -> Result<Result<(Value, PageChangeOut), Vec<crate::team_page::Missing>>, String> {
    let stands = crate::team_words::Stands::of(state);
    if !crate::team_page::holds(&stands.rules) || !changed_by_sentence(current) {
        return Err("This team's agreement holds more than can be changed from here yet.".into());
    }
    names_people_in_the_team(state, &crate::team_page::named_on(blocks))?;
    let (document, changes) = match crate::team_page::next(current, &stands, me, title, is_a, blocks, &crate::agreements::moment_text(now)) {
        Ok(next) => next,
        Err(missing) => return Ok(Err(missing)),
    };
    let now = teams::rules(&document).map_err(|_| "The new version does not read.")?.0;
    if let Some(role) = crate::team_page::taken_out(&state.rules, &now).iter().find(|role| role_is_held(state, role)) {
        return Err(format!("Someone holds the role {}. Take it from them first.", crate::team_rules::role_says(role)));
    }
    would_hold(state, &now)?;
    // A role nobody holds can't be the one that says who holds roles.
    if could_make(state, &state.rules, "give_role", teams::May::GiveRole) && !could_make(state, &now, "give_role", teams::May::GiveRole) {
        return Err("Then nobody in the team could say who holds a role. Give someone a role that can first.".into());
    }
    if let Some(role) = out_of_hands(state, &now) {
        let role = crate::team_rules::role_says(&role);
        return Err(format!("Then nobody in the team could give anyone the role {role}: people give a role only if they can do at least as much. Add a role someone holds where {role} decides."));
    }
    let seen = crate::team_page::mark_of(&document);
    // What is signed is what can be shown, all of it.
    let changed = shown_change(current, Some(state), &document);
    if changed.unreadable {
        return Err("What this changes cannot be shown in full, so it is not signed.".into());
    }
    let rules = crate::team_page::by_part(&changes, &changed.now, &changed.before);
    let takes = version_takes(state, &document, me)?;
    Ok(Ok((document, PageChangeOut { missing: Vec::new(), parts: crate::team_page::parts_of(&changes), rules, changed: Some(changed), takes, seen, stage: stage_now(state) })))
}

/// What a team can start from: pages with their blocks.
#[tauri::command]
pub(crate) async fn team_page_templates(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<crate::team_page::TemplateOut>, String> {
    let me = crate::agreements::me(state.inner()).ok_or("Unlock your Vault first.")?;
    Ok(crate::team_page::templates_out(&me, crate::agreements::now_ms()))
}

/// What a page says as it is now. `team`: one that exists, whose page is
/// being changed; none for a team being started.
#[tauri::command]
pub(crate) async fn team_page_look(team: Option<String>, title: String, is_a: Option<String>, blocks: Vec<crate::team_page::Block>, state: tauri::State<'_, Arc<AppState>>) -> Result<crate::team_page::Looked, String> {
    match team {
        None => {
            let me = crate::agreements::me(state.inner()).ok_or("Unlock your Vault first.")?;
            Ok(crate::team_page::look_new(&title, is_a.as_deref(), &me, &blocks, crate::agreements::now_ms()))
        }
        Some(team) => {
            let (_, _, _, _, record) = open_team(state.inner(), &team).await?;
            let mut looked = crate::team_page::look_change(&crate::team_rules::rules_now(&record.state).for_the_next_version(), &blocks);
            // What changing it would refuse is said while it can be changed.
            if looked.missing.is_empty() {
                looked.missing = match page_change_of(state.inner(), &team, &version_of(&record.state), &title, is_a.as_deref(), &blocks).await {
                    Ok(Ok(_)) => Vec::new(),
                    Ok(Err(missing)) => missing.into_iter().filter(|one| one.says != crate::team_page::NOTHING_CHANGED).collect(),
                    Err(why) => vec![crate::team_page::missing(None, why)],
                };
            }
            Ok(looked)
        }
    }
}

/// Starts a team from a page, by this identity alone. Gives the
/// agreement's key: others are invited once it exists.
#[tauri::command]
pub(crate) async fn team_page_start(title: String, is_a: Option<String>, blocks: Vec<crate::team_page::Block>, state: tauri::State<'_, Arc<AppState>>) -> Result<String, String> {
    start_page(state.inner(), &title, is_a.as_deref(), &blocks).await
}

pub(crate) async fn start_page(state: &Arc<AppState>, title: &str, is_a: Option<&str>, blocks: &[crate::team_page::Block]) -> Result<String, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let document = crate::team_page::founding(title, is_a, &me, blocks, crate::agreements::now_ms()).map_err(said_missing)?;
    start_from(state, document).await
}

/// What is missing from a page, as one line.
fn said_missing(missing: Vec<crate::team_page::Missing>) -> String {
    let mut says: Vec<String> = missing.into_iter().map(|one| one.says).collect();
    says.dedup();
    says.join(" ")
}

#[tauri::command]
pub(crate) async fn team_page(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<Option<PageOut>, String> {
    page_of(state.inner(), &team).await
}

/// What changing a team's page would change, before anything is signed.
#[tauri::command]
pub(crate) async fn team_page_preview(team: String, version: String, title: String, is_a: Option<String>, blocks: Vec<crate::team_page::Block>, state: tauri::State<'_, Arc<AppState>>) -> Result<PageChangeOut, String> {
    page_preview(state.inner(), &team, &version, &title, is_a.as_deref(), &blocks).await
}

pub(crate) async fn page_preview(state: &Arc<AppState>, team: &str, version: &str, title: &str, is_a: Option<&str>, blocks: &[crate::team_page::Block]) -> Result<PageChangeOut, String> {
    Ok(match page_change_of(state, team, version, title, is_a, blocks).await? {
        Ok((_, out)) => out,
        Err(missing) => PageChangeOut { missing, ..Default::default() },
    })
}

/// Proposes the new version of a team's agreement with this page, and
/// signs it. Gives whether it is in force already.
#[tauri::command]
pub(crate) async fn team_page_change(team: String, version: String, seen: String, title: String, is_a: Option<String>, blocks: Vec<crate::team_page::Block>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    page_change(state.inner(), &team, &version, &seen, &title, is_a.as_deref(), &blocks).await
}

/// `seen`: the mark of the version that was shown ([`PageChangeOut::seen`]).
pub(crate) async fn page_change(state: &Arc<AppState>, team: &str, version: &str, seen: &str, title: &str, is_a: Option<&str>, blocks: &[crate::team_page::Block]) -> Result<bool, String> {
    let (document, shows) = page_change_of(state, team, version, title, is_a, blocks).await?.map_err(said_missing)?;
    // A rule's day can have come in between: the agreement is the same one, and what this writes is not.
    if shows.seen != seen {
        return Err(CHANGED_MEANWHILE.into());
    }
    propose(state, team, new_version(document, shows.stage.as_deref()), None).await.map(|(_, placed)| placed)
}

pub(crate) fn new_team_draft(title: &str, me: &str, people: &[String], setup: &Setup) -> Result<Value, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the team a name.".into());
    }
    if title.chars().count() > flowsta_agreements::MAX_TITLE {
        return Err(format!("A team's name is {} characters at most.", flowsta_agreements::MAX_TITLE));
    }
    if !crate::team_rules::plain_title(title) {
        return Err(crate::team_rules::TITLE_SHAPE.into());
    }
    if setup.is_a.as_deref().is_some_and(|word| !crate::team_rules::plain_title(word.trim())) {
        return Err(crate::team_rules::IS_SHAPE.into());
    }
    // A team can start with its maker alone: the others are invited once it exists.
    if people.is_empty() && !matches!(setup.kind.as_str(), "owner" | "owners") {
        return Err("Name at least one other person: a team that everyone runs together starts with two or more.".into());
    }
    if people.len() > MAX_STARTING {
        return Err(format!("Start with {MAX_STARTING} people at most. Others can be invited once the team exists."));
    }
    let mut everyone = vec![me.to_string()];
    for person in people {
        if flowsta_agreements::did_key(person).is_none() {
            return Err("One of the people named is not a Flowsta identity.".into());
        }
        if everyone.contains(person) {
            return Err(if person == me { "You are in the team already. Name the others.".into() } else { "Someone is named twice.".into() });
        }
        everyone.push(person.clone());
    }
    let mut document = match setup.kind.as_str() {
        "owner" | "owners" => owner_agreement(title, me, people, setup)?,
        "equals" => teams::group_agreement(title, &everyone, "", "", &[]),
        _ => return Err("Say how the team is run: by one owner, by several, or by everyone together.".into()),
    };
    if let Some(map) = document.as_object_mut() {
        for member in ["made_by", "made_at", "open_until"] {
            map.remove(member);
        }
    }
    Ok(document)
}

/// The founding agreement of a team started from a template, by its
/// maker alone.
pub(crate) fn template_draft(title: &str, me: &str, template: &str) -> Result<Value, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the team a name.".into());
    }
    if title.chars().count() > flowsta_agreements::MAX_TITLE {
        return Err(format!("A team's name is {} characters at most.", flowsta_agreements::MAX_TITLE));
    }
    if !crate::team_rules::plain_title(title) {
        return Err(crate::team_rules::TITLE_SHAPE.into());
    }
    let template = crate::team_rules::templates().into_iter().find(|one| one.id == template).ok_or("That is not a template a team can start from.")?;
    crate::team_rules::from_template(&template, title, me).map(|(document, _)| document)
}

/// Starts a team from a template or from the setup's answers, for the test
/// runs between Vaults. A person starts one from a page of blocks
/// ([`team_page_start`]). Gives the agreement's key.
pub(crate) async fn start(state: &Arc<AppState>, title: &str, people: &[String], setup: Option<Setup>, template: Option<&str>) -> Result<String, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let document = match template {
        Some(_) if !people.is_empty() => return Err("A team started from a template starts with you. Invite the others once it exists.".into()),
        Some(template) => template_draft(title, &me, template)?,
        None => new_team_draft(title, &me, people, &setup.unwrap_or_else(Setup::equals))?,
    };
    start_from(state, document).await
}

/// Makes a team's founding agreement final and signs it.
async fn start_from(state: &Arc<AppState>, document: Value) -> Result<String, String> {
    let draft = crate::agreements::keep_draft(state, document).await?;
    match crate::agreements::make_final(state, &draft, true, None).await? {
        Ok(key) => Ok(key),
        Err(problems) => Err(format!("{} The team's agreement is kept as a draft in Agreements.", problems.iter().map(|problem| problem.says.as_str()).collect::<Vec<_>>().join(" "))),
    }
}

/// A team whose founding agreement is out for signatures.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct StartingOut {
    /// The identity reading it.
    pub me: String,
    /// The agreement's key: the team's id once it exists.
    pub key: String,
    pub title: String,
    pub made_by: Option<String>,
    pub signed: Vec<String>,
    pub waiting_for: Vec<String>,
    pub declined: Vec<String>,
    /// "waiting" while it can still be signed; "declined", "expired" or "withdrawn" when it cannot start as it is.
    pub state: &'static str,
}

/// What a sent agreement says about a team being started, when it is a
/// team's founding agreement that is not complete yet.
pub(crate) fn starting_of(document: &Value, signed: &[Value], now: u64) -> Option<StartingOut> {
    let (rules, _) = teams::rules(document).ok()?;
    let agreement = flowsta_agreements::check(document).ok()?;
    if agreement.replaces.is_some() {
        return None;
    }
    let checked = crate::agreements::checked(document, &agreement, signed);
    let standing = flowsta_agreements::standing(&agreement, &checked, now, &|_, _, _| None);
    let state = match standing.state {
        flowsta_agreements::State::Waiting | flowsta_agreements::State::PartlySigned => "waiting",
        flowsta_agreements::State::Declined => "declined",
        flowsta_agreements::State::Expired => "expired",
        flowsta_agreements::State::Withdrawn => "withdrawn",
        _ => return None,
    };
    let people = |wanted: &dyn Fn(&flowsta_agreements::PartyState) -> bool| -> Vec<String> {
        standing.parties.iter().filter(|(_, state)| wanted(state)).filter_map(|(party, _)| if let flowsta_agreements::Party::Person(did) = party { Some(did.clone()) } else { None }).collect()
    };
    Some(StartingOut {
        me: String::new(),
        key: agreement.hash.clone(),
        title: rules.title,
        made_by: agreement.made_by.clone(),
        signed: people(&|state| matches!(state, flowsta_agreements::PartyState::Signed(_))),
        waiting_for: people(&|state| matches!(state, flowsta_agreements::PartyState::Waiting)),
        declined: people(&|state| matches!(state, flowsta_agreements::PartyState::Declined(_))),
        state,
    })
}

/// The teams being started that this identity is part of.
#[tauri::command]
pub(crate) async fn teams_starting(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<StartingOut>, String> {
    let (now, me) = (crate::agreements::now_ms(), crate::agreements::me(state.inner()).unwrap_or_default());
    Ok(crate::agreements::all(state.inner()).await?.into_iter().filter(|(kept, _, _)| !kept.draft).filter_map(|(kept, _, _)| starting_of(&kept.document, &kept.signed, now)).map(|starting| StartingOut { me: me.clone(), ..starting }).collect())
}

/// The change a page asks for by name: leaving, removing someone, giving
/// or taking a role. None for anything else.
pub(crate) fn member_change(what: &str, member: Option<&str>, role: Option<&str>) -> Option<Value> {
    match (what, member, role) {
        ("leave", None, None) => Some(json!({ "act": "leave" })),
        ("remove", Some(member), None) => Some(json!({ "act": "remove", "member": member })),
        ("notice", None, None) => Some(json!({ "act": "notice" })),
        ("notice_back", None, None) => Some(json!({ "act": "notice_back" })),
        ("suspend", Some(member), None) => Some(json!({ "act": "suspend", "member": member })),
        ("unsuspend", Some(member), None) => Some(json!({ "act": "unsuspend", "member": member })),
        ("give_role", Some(member), Some(role)) => Some(json!({ "act": "give_role", "member": member, "role": role })),
        ("take_role", Some(member), Some(role)) => Some(json!({ "act": "take_role", "member": member, "role": role })),
        _ => None,
    }
}

/// Leaves a team, removes a member, or gives or takes a role. This
/// identity proposes and signs it; where the agreement asks for more
/// signatures it waits for them. True when it went into the history.
#[tauri::command]
pub(crate) async fn team_member_change(team: String, what: String, member: Option<String>, role: Option<String>, note: Option<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    let change = member_change(&what, member.as_deref(), role.as_deref()).ok_or("That is not something that can be done to a team.")?;
    // The reason for a removal the team is shown first travels with it.
    propose(state.inner(), &team, change, note.filter(|_| what == "remove")).await.map(|(_, placed)| placed)
}

/// This person has looked at who can be a member: the reminder goes until it is time again.
#[tauri::command]
pub(crate) async fn team_members_looked(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    members_looked(state.inner(), &team).await
}

/// Asks that the team's agreement be looked at again: one person's ask, placed at once.
#[tauri::command]
pub(crate) async fn team_look_ask(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    look_ask(state.inner(), &team).await.map(|(_, placed)| placed)
}

/// Where asking for another look stands for this person, read now.
async fn look_now(state: &Arc<AppState>, team: &str) -> Result<LookOut, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let (_, _, _, _, record) = open_team(state, team).await?;
    look_out(&record.state, &me).ok_or_else(|| "This team's agreement does not say it can be asked to be looked at again.".to_string())
}

pub(crate) async fn look_ask(state: &Arc<AppState>, team: &str) -> Result<(String, bool), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let look = look_now(state, team).await?;
    if look.asked.contains(&me) {
        return Err("You have asked already. Your name is with the others who ask.".into());
    }
    if !look.i_may_ask {
        return Err("This team's agreement does not count you among those who ask.".into());
    }
    propose(state, team, json!({ "act": "ask_again", "rule": teams::WHOLE }), None).await
}

pub(crate) async fn looked(state: &Arc<AppState>, team: &str) -> Result<(String, bool), String> {
    let look = look_now(state, team).await?;
    if !look.i_may_answer {
        return Err("Only those who can change the team's agreement say that it was looked at.".into());
    }
    if !look.marked {
        return Err("Not enough people have asked for the agreement to be looked at again.".into());
    }
    propose(state, team, json!({ "act": "looked", "rule": teams::WHOLE }), None).await
}

/// Says the agreement was looked at again and stays as it is. Gives
/// whether that is so already, or waits for others who run the team to sign.
#[tauri::command]
pub(crate) async fn team_looked(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    looked(state.inner(), &team).await.map(|(_, placed)| placed)
}

/// Keeps a rule as it is past the day it held until: a new version of
/// the agreement without that day.
#[tauri::command]
pub(crate) async fn team_rule_keep(team: String, rule: String, says: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    rule_keep(state.inner(), &team, &rule, &says).await
}

/// `says` is the sentence the person read: what is kept is that, or nothing.
pub(crate) async fn rule_keep(state: &Arc<AppState>, team: &str, rule: &str, says: &str) -> Result<bool, String> {
    let (_, _, _, _, record) = open_team(state, team).await?;
    if !ends_out(&record.state.rules).iter().any(|end| end.rule == rule && end.says == says) {
        return Err("The team's agreement has changed since this was shown. Read it again.".into());
    }
    let version = record.state.rules.hash.clone();
    rule_change(state, team, &version, &[crate::team_rules::RuleEdit { rule: format!("ends.{rule}"), value: json!("keep"), until: None }]).await
}

/// Says what one thinks of a waiting change: support, a concern or an objection, with words or none.
#[tauri::command]
pub(crate) async fn team_change_signal(team: String, proposal: String, says: String, words: Option<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    say_signal(state.inner(), &team, &proposal, &says, words).await
}

/// Objects to a change shown to the team, or withdraws that objection.
#[tauri::command]
pub(crate) async fn team_change_object(team: String, proposal: String, object: bool, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    say_at_once(state.inner(), &team, json!({ "act": if object { "object" } else { "withdraw" }, "proposal": proposal })).await
}

/// Takes back a change this identity proposed, before it is made: an
/// invite sent to the wrong person, a removal thought better of.
#[tauri::command]
pub(crate) async fn team_change_take_back(team: String, proposal: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    take_back(state.inner(), &team, &proposal).await
}

pub(crate) async fn take_back(state: &Arc<AppState>, team: &str, proposal: &str) -> Result<(), String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    let waiting = pieces.waiting(&record);
    let (found, _) = waiting.iter().find(|(waiting, _)| waiting.hash() == proposal).ok_or("That change is not waiting in this team: it was made already, or taken back.")?;
    if found.by != me {
        return Err("Only whoever proposed a change takes it back.".into());
    }
    say_at_once(state, team, json!({ "act": "take_back", "proposal": proposal })).await
}

/// Invites someone to a team from its page: an identity is proposed as a
/// member, which they accept in their own Vault; an email address gets an
/// invite by email. True when it was an email.
#[tauri::command]
pub(crate) async fn team_invite(team: String, who: String, role: String, until: Option<u64>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    let who = who.trim().to_string();
    if until.is_some_and(|until| until <= crate::agreements::now_ms()) {
        return Err(DAY_HAS_PASSED.into());
    }
    if who.contains('@') && !who.starts_with("did:") {
        crate::email_invites::invite_to_team(state.inner(), &team, &who, vec![role], until, None, false).await?;
        return Ok(true);
    }
    if flowsta_agreements::did_key(&who).is_none() {
        return Err("That is not a Flowsta identity or an email address.".into());
    }
    propose(state.inner(), &team, invite_change(&who, &[role], until), None).await?;
    Ok(false)
}

const DAY_HAS_PASSED: &str = "Choose a day that has not passed yet.";

/// The change that adds a person, in the team until a day when one is given.
pub(crate) fn invite_change(who: &str, roles: &[String], until: Option<u64>) -> Value {
    let mut change = json!({ "act": "add", "member": who, "kind": "person", "roles": roles });
    if let Some(until) = until {
        change["until"] = json!(until);
    }
    change
}

/// Keeps a person who is in the team until a day in it longer: until a
/// later day, or with no end day. True when it is in the history now.
#[tauri::command]
pub(crate) async fn team_member_keep(team: String, member: String, until: Option<u64>, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    if until.is_some_and(|until| until <= crate::agreements::now_ms()) {
        return Err(DAY_HAS_PASSED.into());
    }
    let mut change = json!({ "act": "renew_member", "member": member });
    if let Some(until) = until {
        change["until"] = json!(until);
    }
    propose(state.inner(), &team, change, None).await.map(|(_, placed)| placed)
}

/// The teams this identity holds, for the Teams page.
#[tauri::command]
pub(crate) async fn teams_list(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<TeamOut>, String> {
    teams_out(state.inner()).await
}

/// "Remove now": `shown` is what the page said speaks against it.
#[tauri::command]
pub(crate) async fn team_remove_now(team: String, change: String, shown: crate::team_past::Shown, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    crate::team_past::remove_now(state.inner(), &team, &change, shown)
}

/// "This wasn't me, keep everything", or taking that back.
#[tauri::command]
pub(crate) async fn team_keep_everything(team: String, change: String, keep: bool, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    crate::team_left::keep_everything(state.inner(), &team, &change, keep).await
}

/// The invites to a team this identity has received.
#[tauri::command]
pub(crate) async fn team_invites_list(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<InviteOut>, String> {
    invites_out(state.inner()).await
}

#[tauri::command]
pub(crate) async fn team_invite_clear(proposal: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    clear_invite(state.inner(), &proposal).await
}

#[tauri::command]
pub(crate) async fn team_invite_accept(proposal: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    accept(state.inner(), &proposal).await
}

#[tauri::command]
pub(crate) async fn team_invite_decline(proposal: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    decline(state.inner(), &proposal).await
}

/// Takes a change of one's own that can no longer be made off the list.
#[tauri::command]
pub(crate) async fn team_change_clear(team: String, proposal: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    clear_change(state.inner(), &team, &proposal).await
}

/// Signs a change that waits for signatures. True when it went into the history.
#[tauri::command]
pub(crate) async fn team_change_sign(team: String, proposal: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    sign_change(state.inner(), &team, &proposal).await
}

/// The change that pauses or resumes a tool (`app:...`) or an AI (an identity).
/// Says that what a later stage of the team's agreement waits for has
/// happened: this identity confirms it. Where the agreement asks for
/// more people it waits for them. True when the stage came into force.
#[tauri::command]
pub(crate) async fn team_stage_happened(team: String, event: String, version: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    stage_happened(state.inner(), &team, &event, Some(&version)).await.map(|(_, placed)| placed)
}

/// Why someone cannot say that what a stage waits for has happened. Where
/// people confirm it, it is the word of those the agreement names: anyone
/// else's would stay beside the team's changes and never count.
fn not_theirs_to_say(state: &teams::State, event: &str, who: &str) -> Option<&'static str> {
    let stage = state.to_come().into_iter().find(|stage| stage.id == event)?;
    (matches!(stage.when, teams::When::Confirmed { .. }) && !state.may_confirm(stage).iter().any(|member| member.did == who)).then_some("The team's agreement says who can confirm that this happened, and you are not one of them.")
}

/// `version`: the agreement the person read it in. Another one can have a
/// step by the same id that waits for something else.
pub(crate) async fn stage_happened(state: &Arc<AppState>, team: &str, event: &str, version: Option<&str>) -> Result<(String, bool), String> {
    let (me, _, _, pieces, record) = open_team(state, team).await?;
    if version.is_some_and(|version| version != version_of(&record.state)) {
        return Err("The team's agreement changed while this was open. Look at it again before you say that it happened.".into());
    }
    if let Some(why) = not_theirs_to_say(&record.state, event, &me) {
        return Err(why.into());
    }
    // Said already by someone's Vault, placed and waiting for its time:
    // that change is the one, and a second would only wait behind it.
    if let Some(said) = said_and_waiting(&pieces, team, event, crate::agreements::now_ms()) {
        return Ok((said, false));
    }
    propose(state, team, json!({ "act": "happened", "event": event, "agreement": record.state.rules.hash }), None).await
}

/// The proposal of a change that says the stage `event` has come, is
/// signed and due, and waits only for its time from the nodes.
pub(crate) fn said_and_waiting(pieces: &Pieces, team: &str, event: &str, now: u64) -> Option<String> {
    let (record, known) = pieces.read_timed(team, &flowsta_certificates::NoRecords).ok()?;
    timed_waiting(pieces, &record, &known, now, 0).into_iter().find(|(proposal, _)| matches!(&proposal.act, teams::Act::Happened { event: of, .. } if of == event)).map(|(proposal, _)| proposal.hash())
}

pub(crate) fn pause_change(what: &str, resume: bool) -> Value {
    match (what.starts_with("app:"), resume) {
        (true, false) => json!({ "act": "pause_tool", "tool": what }),
        (true, true) => json!({ "act": "resume_tool", "tool": what }),
        (false, false) => json!({ "act": "pause_ai", "ai": what }),
        (false, true) => json!({ "act": "resume_ai", "ai": what }),
    }
}

/// The change that keeps an AI in a team for longer: as many days as the
/// team's agreement renews one for, on from the end date it has, or from now when that has passed or it has none.
/// `until` is the end date the person was shown, so what they sign is
/// what they read; the library refuses a date that is not later.
pub(crate) fn renew_change(ai: &str, until: Option<u64>, days: u32, now: u64) -> Value {
    json!({ "act": "renew_ai", "ai": ai, "until": until.unwrap_or(now).max(now) + u64::from(days) * 24 * 60 * 60 * 1000 })
}

/// Keeps an AI in a team for the days the team's agreement says, which
/// are the ones the person was shown. For a person who answers for it, or
/// an owner; the library refuses anyone else. True when it went into the
/// history.
#[tauri::command]
pub(crate) async fn team_ai_renew(team: String, ai: String, until: Option<u64>, days: u32, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    if open_team(state.inner(), &team).await?.4.state.rules.lengths.ai_days() != days {
        return Err("The team's agreement now says another number of days. Look again before you renew.".into());
    }
    propose(state.inner(), &team, renew_change(&ai, until, days, crate::agreements::now_ms()), None).await.map(|(_, placed)| placed)
}

/// Pauses or resumes a tool or an AI in a team. One person's signature is
/// enough where the agreement lets them; the library refuses it otherwise.
/// True when it went into the history.
#[tauri::command]
pub(crate) async fn team_pause(team: String, what: String, resume: bool, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    propose(state.inner(), &team, pause_change(&what, resume), None).await.map(|(_, placed)| placed)
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn a_program_asks_only_for_what_its_person_may_do_and_the_sentence_says_it() {
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let person = |did: &str, roles: &[&str], keeper: bool| MemberOut { did: did.into(), ai: false, keeper, added_by: None, roles: words(roles), away: false, by_link: false, until: None, kept: false, suspended: false };
        let (roles, invite_as, give) = (words(&["owner", "editor", "member"]), words(&["editor", "member"]), words(&["editor"]));
        let people = vec![person("did:key:zMe", &["owner"], false), person("did:key:zSam", &["member"], false), person("did:key:zBox", &[], true)];
        let team = Standing { me: "did:key:zMe", title: "Acme", roles: &roles, can_invite_as: &invite_as, can_give: &give, people: &people };
        let ask = |what: &str, who: &str, shown: &str, role: &str| asked_in(&team, what, who, shown, role);
        let not_to_them = Err(NOT_TO_THEM.to_string());

        assert_eq!(ask("invite", "did:key:zKim", "@kim", "member"), Ok((Asked::Invite { who: "did:key:zKim".into(), email: false, role: "member".into() }, "Invite @kim to \u{201c}Acme\u{201d} as member.".into())));
        assert_eq!(ask("invite", "kim@example.com", "kim@example.com", "editor"), Ok((Asked::Invite { who: "kim@example.com".into(), email: true, role: "editor".into() }, "Invite kim@example.com to \u{201c}Acme\u{201d} as editor. An email is sent to them.".into())));
        assert_eq!(ask("invite", "did:key:zKim", "@kim", "owner"), Err("You cannot invite someone to that role in this team.".into()));
        assert!(ask("invite", "did:key:zKim", "@kim", "boss").unwrap_err().starts_with("This team has no role by that name."));
        // What the person may do is said before anyone is looked up.
        assert_eq!(may_ask_in(&team, "invite", "owner"), Err("You cannot invite someone to that role in this team.".into()));
        assert_eq!(may_ask_in(&team, "give_role", "member"), Err("You cannot give or take away that role in this team.".into()));
        assert_eq!(may_ask_in(&team, "take_role", "editor"), Ok(()));

        assert_eq!(ask("give_role", "did:key:zSam", "@sam", "editor"), Ok((Asked::Role { who: "did:key:zSam".into(), role: "editor".into(), take: false }, "Give @sam the role editor in \u{201c}Acme\u{201d}.".into())));
        assert_eq!(ask("give_role", "did:key:zSam", "@sam", "member"), Err("You cannot give or take away that role in this team.".into()));
        // Who is in the team, and what they hold, is not told: one answer for all of it.
        assert_eq!(ask("invite", "did:key:zSam", "@sam", "member"), not_to_them);
        assert_eq!(ask("take_role", "did:key:zSam", "@sam", "editor"), not_to_them);
        assert_eq!(ask("give_role", "did:key:zKim", "@kim", "editor"), not_to_them);
        assert_eq!(ask("give_role", "did:key:zBox", "a computer", "editor"), not_to_them);
        assert!(ask("give_role", "did:key:zMe", "@me", "editor").unwrap_err().starts_with("That is you."));
        assert!(ask("remove", "did:key:zSam", "@sam", "member").is_err());
    }

    use super::*;

    #[test]
    fn a_time_is_looked_for_often_while_it_is_new_and_less_often_after() {
        let start = std::time::Instant::now();
        let at = |secs: u64| start + std::time::Duration::from_secs(secs);
        let mut sought = Vec::new();
        assert!(seek_now(&mut sought, "a", at(0)));
        assert!(!seek_now(&mut sought, "a", at(44)));
        assert!(seek_now(&mut sought, "b", at(44)), "each thing has its own count");
        assert!(seek_now(&mut sought, "a", at(45)));
        // A round that comes late does not shorten the next wait.
        assert!(seek_now(&mut sought, "a", at(100)));
        assert!(!seek_now(&mut sought, "a", at(140)));
        // The nodes have not answered for twenty minutes.
        assert!(seek_now(&mut sought, "a", at(1_200)));
        assert!(!seek_now(&mut sought, "a", at(1_319)));
        assert!(seek_now(&mut sought, "a", at(1_320)));
        // Not looked for in an hour: new again.
        assert!(seek_now(&mut sought, "a", at(5_000)));
        assert!(seek_now(&mut sought, "a", at(5_045)));
        assert_eq!(sought.len(), 1, "what nobody looks for is forgotten");
    }

    fn secrets(generation: u32) -> Secrets {
        Secrets::new("sha256-0123456789abcdef0123456789abcdef", generation)
    }

    #[test]
    fn secrets_are_new_each_time_and_name_one_app_per_generation() {
        let (a, b) = (secrets(1), secrets(1));
        assert!(a.holds() && b.holds());
        assert_ne!(a.seed, b.seed);
        assert_ne!(a.key, b.key);
        assert_eq!(a.app_id(), "team_home_cdef0123456789abcdef_g1");
        let second = secrets(2);
        assert_eq!(second.app_id(), secrets(2).app_id(), "one app for one cause");
        assert!(second.app_id().starts_with("team_home_cdef0123456789abcdef_g2_"));
        assert_ne!(Secrets { cause: "another change".into(), ..second.clone() }.app_id(), second.app_id());
        assert_eq!(Secrets { unnamed: true, ..second }.app_id(), "team_home_cdef0123456789abcdef_g2", "one from before keeps its name");
        assert!(!format!("{:?}", a).contains(&a.seed) && !format!("{:?}", a).contains(&a.key), "never printed");
        assert!(!Secrets { key: "short".into(), ..a.clone() }.holds());
        assert!(!Secrets { generation: 0, ..a }.holds());
    }

    #[test]
    fn the_mail_hands_over_the_secrets_signed_and_a_changed_one_does_not_hold() {
        use ed25519_dalek::Signer;
        let s = secrets(3);
        let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let by = flowsta_agreements::did_of(&key.verifying_key().to_bytes());
        let at = 1_799_000_000_000u64;
        let signed = teams::Signature { signer: by.clone(), at, device_key: None, certificate: None, keys: None, signature: key.sign(hand_over_text(&s, &by, at).as_bytes()).to_bytes().to_vec() };
        let mail: Value = serde_json::from_slice(&key_mail("flowsta.mail.v1", &s, &signed, None)).unwrap();
        let (got, got_signed) = read_key_mail(&mail).expect("the mail reads");
        assert_eq!((&got, &got_signed), (&s, &signed));
        assert_eq!(handed_over_by(&got, &got_signed, &flowsta_certificates::NoRecords), Some(by));
        // Another seed under the same signature: nobody handed that over.
        let swapped = Secrets { seed: secrets(3).seed, ..s.clone() };
        assert_eq!(handed_over_by(&swapped, &signed, &flowsta_certificates::NoRecords), None);
        assert_eq!(handed_over_by(&Secrets { generation: 4, ..s.clone() }, &signed, &flowsta_certificates::NoRecords), None);
        assert_eq!(handed_over_by(&Secrets { cause: "another change".into(), ..s.clone() }, &signed, &flowsta_certificates::NoRecords), None);
        for cause in [json!(null), json!(""), json!("a:b")] {
            let mut other = mail.clone();
            other["cause"] = cause;
            assert_eq!(read_key_mail(&other), None);
        }
        assert_eq!(read_key_mail(&json!({ "mail": "flowsta.mail.v1", "kind": "agreement", "file": "{}" })), None);
        let mut broken = mail.clone();
        broken["key"] = json!("not a key");
        assert_eq!(read_key_mail(&broken), None);
        broken = mail;
        broken.as_object_mut().unwrap().remove("signed");
        assert_eq!(read_key_mail(&broken), None, "secrets nobody signed for are not mail of this kind");
    }

    #[test]
    fn a_person_holds_every_generation_and_the_first_word_for_one_stands() {
        let (one, two) = (secrets(1), secrets(2));
        let mut held = Held { team: one.team.clone(), ..Default::default() };
        assert!(held.take(two.clone()));
        assert!(held.take(one.clone()));
        assert_eq!(held.generations.iter().map(|s| s.generation).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(held.current(), Some(&two));
        assert!(!held.take(secrets(2)), "other secrets for a generation already held are not taken");
        assert_eq!(held.current(), Some(&two));
        assert!(!held.take(Secrets::new("another team", 3)));
        // The network of one home is not held as another.
        assert!(!held.take(Secrets { cause: "another change".into(), ..two }));
    }

    #[test]
    fn a_home_whose_change_lost_its_place_is_left_and_read_and_the_right_one_is_written_to() {
        let (one, two) = (secrets(1), secrets(2));
        let founding = (Some(did(1)), one.team.clone());
        let first = (Some(did(1)), two.cause.clone());
        let other = (Some(did(2)), "the change that went first".to_string());
        let mut held = Held { team: one.team.clone(), made: vec![one.cause.clone(), two.cause.clone()], ..Default::default() };
        assert!(held.take(one.clone()) && held.take(two.clone()));
        let lost = [two.cause.clone()];
        assert!(held.stands(&[founding.clone(), first.clone()], &[]) && !held.stands(&[founding.clone(), first.clone()], &[]));
        assert_eq!(held.current(), Some(&two));
        // A history that has not all arrived here names only the first:
        // that is no reason to go back to a home whoever went can read.
        held.stands(std::slice::from_ref(&founding), &[]);
        assert_eq!(held.current(), Some(&two));
        // Another change goes first and nobody went with it: the team is
        // where it was, and the second home is only read.
        assert!(held.stands(std::slice::from_ref(&founding), &lost));
        assert_eq!((held.current(), held.generations.len()), (Some(&one), 2));
        // Someone went with it: its home carries the same number, and is
        // written to once it is here. Until then the one in use is.
        let homes = [founding.clone(), other.clone()];
        held.stands(&homes, &lost);
        assert_eq!(held.current(), Some(&two), "not here yet, and whoever went knows the first");
        let theirs = Secrets { cause: other.1.clone(), ..secrets(2) };
        assert!(held.take(theirs.clone()) && !held.take(Secrets { cause: other.1.clone(), ..secrets(2) }));
        assert!(held.stands(&homes, &lost));
        assert_eq!(held.current(), Some(&theirs));
        // Before the next home of an ordinary move is here, the last one is written to.
        let mut waits = Held { team: one.team.clone(), generations: vec![one.clone()], ..Default::default() };
        waits.stands(&homes, &[]);
        assert_eq!(waits.current(), Some(&one));
        // Where the team is, is this device's own reading; a home another
        // device took in meanwhile is not lost when this one writes.
        assert!(!serde_json::to_string(&held).unwrap().contains("\"now\""));
        let both = waits.beside(&held);
        assert_eq!((both.generations.len(), both.made.clone()), (3, held.made.clone()));
        assert!(held.made_here(&two) && !held.made_here(&theirs));
        assert_ne!(two.app_id(), theirs.app_id());

        // What was kept before homes were named by their cause is filled
        // in from the history, and runs under the name it had.
        let before = |home: &Secrets| Secrets { cause: String::new(), ..home.clone() };
        let handed = |generation| Handed { to: did(3), generation, cause: String::new(), receipt: None, at: 1 };
        let mut old = Held { team: one.team.clone(), generations: vec![before(&one), before(&two)], mine: vec![2], handed: vec![handed(1), handed(2)], ..Default::default() };
        let name = old.generations[1].app_id();
        assert!(old.stands(&[founding, first], &[]));
        let now = old.current().unwrap();
        assert_eq!((now.cause.as_str(), now.app_id()), (two.cause.as_str(), name));
        assert!(old.made_here(now) && old.mine.is_empty() && old.handed_to(now, &did(3)) && !old.made_here(&old.generations[0]));
    }

    #[test]
    fn a_change_lost_its_place_only_when_another_stands_there() {
        let none = flowsta_certificates::NoRecords;
        let start = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(start.founding.as_ref().unwrap()).unwrap().hash;
        // 3 is removed, and places their own leaving at the same point.
        let (mut removed, mut left) = (start.clone(), start.clone());
        change(&mut removed, teams::Act::Remove { member: did(3) }, 2, &[1, 2], 1);
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let mut both = removed.clone();
        both.entries.extend(left.entries.clone());
        let record = both.read(&team, &none).unwrap();
        assert_eq!(record.applied.len(), 1);
        let stands = record.applied[0].hash.clone();
        let mut lost = if removed.entries[0].hash() == stands { left } else { removed };
        let gone = lost.entries[0].hash();
        let asked = [stands.as_str(), gone.as_str()];
        assert_eq!(both.lost(&record, asked), [gone.clone()]);
        // Where neither has arrived, or only one, nothing was lost.
        assert!(start.lost(&start.read(&team, &none).unwrap(), asked).is_empty());
        assert!(lost.lost(&lost.read(&team, &none).unwrap(), asked).is_empty());
        // What follows the one that lost is lost with it.
        change(&mut lost, teams::Act::Leave, 2, &[2], 2);
        let after = lost.entries[1].hash();
        both.entries.push(lost.entries[1].clone());
        let record = both.read(&team, &none).unwrap();
        assert_eq!((record.applied.len(), record.applied[0].hash.clone()), (1, stands));
        assert_eq!(both.lost(&record, [after.as_str()]), [after.clone()]);
    }

    #[test]
    fn what_lost_its_place_goes_along_to_a_new_home_and_reads_there_as_it_did() {
        let none = flowsta_certificates::NoRecords;
        let start = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(start.founding.as_ref().unwrap()).unwrap().hash;
        let (mut removed, mut left) = (start.clone(), start.clone());
        change(&mut removed, teams::Act::Remove { member: did(3) }, 2, &[1, 2], 1);
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let mut both = removed.clone();
        both.entries.extend(left.entries.clone());
        // By the rule one of them goes first; two people saw the other first, so that one stands.
        let by_rule = both.read(&team, &none).unwrap().applied[0].hash.clone();
        let (mut aside, stood) = if removed.entries[0].hash() == by_rule { (removed, left) } else { (left, removed) };
        let stands = stood.entries[0].hash();
        both.heads = vec![note(&both, 1, 1, &stands), note(&both, 2, 1, &stands)];
        // Followed by one more change, and by one that could never be made.
        change(&mut aside, teams::Act::Leave, 2, &[2], 2);
        let mut never = aside.entries[1].clone();
        never.proposal.by = did(9);
        both.entries.extend([aside.entries[1].clone(), never]);
        let (record, known) = both.read_timed(&team, &none).unwrap();
        assert_eq!(record.applied.iter().map(|one| one.hash.clone()).collect::<Vec<_>>(), [stands.clone()]);
        let beside = both.beside(&record, &known, &[], &none);
        assert_eq!(beside.iter().map(teams::Entry::hash).collect::<Vec<_>>(), [by_rule.clone(), aside.entries[1].hash()]);
        assert!(both.beside(&record, &known, &beside, &none).is_empty(), "once each");
        assert_eq!(both.beside(&record, &known, &beside[..1], &none), beside[1..]);
        // For whoever has only the new home: the same history, whatever arrives of it first.
        let home = Secrets { cause: stands.clone(), ..Secrets::new(&team, 2) };
        let sealed = |piece: Piece| { let (cipher, nonce) = piece.seal(&home).unwrap(); Piece::open(&cipher, &nonce, &home).unwrap() };
        let carried = Pieces::gather(beside.iter().cloned().map(Piece::Aside).map(sealed));
        assert_eq!((carried.aside.clone(), carried.entries.len()), (beside.clone(), 0));
        let part = Pieces { aside: carried.aside.clone(), ..start.clone() };
        assert!(part.read(&team, &none).unwrap().applied.is_empty(), "never read as the change that stands");
        let made = Made { who: did(1), power: None, at: by_rule, made: T0 + DAY, generation: 1, not_before: Vec::new(), person: true };
        let ask = |pieces: &Pieces| {
            let (record, known) = pieces.read_timed(&team, &none).unwrap();
            could_in(pieces, &record, &known, std::slice::from_ref(&made), T0 + DAY).unwrap()[0]
        };
        assert_eq!(ask(&start), "not_known");
        assert_eq!(ask(&part), "not_known", "what stands in its place is not here yet");
        // What was made at the point that lost its place is read as the team stood before it.
        let joined = Pieces { entries: stood.entries.clone(), ..part };
        assert_eq!(joined.read(&team, &none).unwrap().applied[0].hash, stands);
        assert_eq!((ask(&joined), ask(&both)), ("yes", "yes"));
        // And whoever makes the home after that one takes them along again.
        let (record, known) = joined.read_timed(&team, &none).unwrap();
        assert_eq!(joined.beside(&record, &known, &[], &none), beside);
        assert!(start.beside(&start.read(&team, &none).unwrap(), &BTreeMap::new(), &[], &none).is_empty());
    }

    #[test]
    fn whoever_was_put_out_does_not_fill_what_goes_along() {
        let none = flowsta_certificates::NoRecords;
        let start = group(&[1, 2, 3, 4]);
        let team = flowsta_agreements::check(start.founding.as_ref().unwrap()).unwrap().hash;
        let (mut removed, mut honest) = (start.clone(), start.clone());
        change(&mut removed, teams::Act::Remove { member: did(3) }, 2, &[1, 2, 4], 1);
        change(&mut honest, teams::Act::Leave, 4, &[4], 4);
        let stands = removed.entries[0].hash();
        let mut both = removed;
        // 3 writes leavings of their own at the same point, each another one.
        for at in 0..60 {
            let mut junk = start.clone();
            change_at(&mut junk, teams::Act::Leave, 3, &[3], 3, T0 + 200_000 + at);
            both.entries.extend(junk.entries);
        }
        both.entries.extend(honest.entries.clone());
        both.heads = [1, 2, 4].map(|who| note(&both, who, 1, &stands)).to_vec();
        let (record, known) = both.read_timed(&team, &none).unwrap();
        assert_eq!(record.applied[0].hash, stands);
        let beside = both.beside(&record, &known, &[], &none);
        assert!(beside.contains(&honest.entries[0]));
        assert_eq!(beside.len(), BESIDE_EACH + 1);
        assert!(both.beside(&record, &known, &beside, &none).is_empty(), "nor more of them at each round");
    }

    #[test]
    fn what_someone_made_counts_when_they_could_make_it_then() {
        const PIN: &str = "app:notes:pin";
        let mut pieces = group_with(&[1, 2, 3], &[(PIN.to_string(), "Pin a note".to_string())], &|_| ());
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        change(&mut pieces, teams::Act::Remove { member: did(3) }, 1, &[1, 2], 1);
        let gone = pieces.entries[0].hash();
        let (record, known) = pieces.read_timed(&team, &flowsta_certificates::NoRecords).unwrap();
        let made = |who: u8, at: &str, generation: u32| Made { who: did(who), power: Some(PIN.into()), at: at.into(), made: T0 + DAY, generation, not_before: Vec::new(), person: true };
        let asked = [
            made(3, &team, 1),
            Made { power: None, ..made(3, &team, 1) },
            made(1, &gone, 2),
            // Gone by then, whichever home is named; and a point from before the home it is in.
            made(3, &gone, 1),
            made(3, &gone, 2),
            made(3, &team, 2),
            made(1, &team, 2),
            // A vote before its poll, another app's power, and someone who was never there.
            Made { not_before: vec![gone.clone()], ..made(1, &team, 1) },
            Made { power: Some("app:notes:burn".into()), ..made(1, &team, 1) },
            made(9, &team, 1),
            // A point, a limit and a home this device has not read yet.
            made(1, "elsewhere", 1),
            Made { not_before: vec!["elsewhere".into()], ..made(1, &gone, 1) },
            made(1, &gone, 3),
            made(1, &gone, 0),
        ];
        let answers = could_in(&pieces, &record, &known, &asked, T0 + 2 * DAY).unwrap();
        assert_eq!(answers, ["yes", "yes", "yes", "no", "no", "no", "no", "no", "no", "no", "not_known", "not_known", "not_known", "not_known"]);
        assert!(could_in(&Pieces::default(), &record, &known, &asked, T0).is_err());
    }

    #[test]
    fn a_homes_key_is_handed_over_only_by_the_history_that_names_it() {
        let none = flowsta_certificates::NoRecords;
        let start = group(&[1, 2, 3, 4]);
        let team = flowsta_agreements::check(start.founding.as_ref().unwrap()).unwrap().hash;
        let read = |pieces: &Pieces| pieces.read(&team, &none).unwrap();
        let homes = |pieces: &Pieces| pieces.makers_and_causes(&read(pieces), &none);
        // Two people are removed at the same point, one in each of these.
        let (mut first, mut second) = (start.clone(), start.clone());
        change(&mut first, teams::Act::Remove { member: did(3) }, 1, &[1, 2, 4], 1);
        change(&mut second, teams::Act::Remove { member: did(4) }, 2, &[1, 2, 3], 2);
        let mut both = first.clone();
        both.entries.extend(second.entries.clone());
        let stands = read(&both).applied[0].hash.clone();
        let (lost, kept_out) = if first.entries[0].hash() == stands { (second, did(4)) } else { (first, did(3)) };
        let one = Secrets { cause: team.clone(), ..Secrets::new(&team, 1) };
        let two = Secrets { cause: lost.entries[0].hash(), ..Secrets::new(&team, 2) };
        let place = |held: &mut Held, pieces: &Pieces| {
            held.placed(pieces, &read(pieces), &homes(pieces));
            held.current().cloned()
        };
        let mut held = Held { team: team.clone(), generations: vec![one.clone(), two.clone()], made: vec![one.cause.clone(), two.cause.clone()], ..Default::default() };

        // Another device of the maker has the home and not the change yet:
        // it writes to that home, and whoever it keeps out still reads as
        // someone in the team here.
        assert_eq!(held.current_by(&start, &read(&start)), Some(two.clone()));
        assert_eq!(place(&mut held, &start), Some(two.clone()));
        assert!(read(&start).state.member(&kept_out).is_some());
        assert_eq!(held.to_hand_over(&homes(&start)), None);
        // No app is told of it by then: what it signed would name a point from before this home.
        let began = |pieces: &Pieces, home: &Secrets| {
            let (record, known) = pieces.read_timed(&team, &none).unwrap();
            began_here(pieces, &record, &known, home)
        };
        assert!(began(&start, &one) && !began(&start, &two) && began(&lost, &two) && !began(&both, &two));
        // With the change, it is handed over, and they are not in the team.
        assert_eq!(place(&mut held, &lost), Some(two.clone()));
        assert_eq!(held.to_hand_over(&homes(&lost)), Some(&two));
        assert!(read(&lost).state.member(&kept_out).is_none());
        // The other change goes first, and its home is not here: the one
        // in use is written to and goes to nobody, since whoever it keeps
        // out is in the team again.
        assert_eq!(place(&mut held, &both), Some(two.clone()));
        assert!(read(&both).state.member(&kept_out).is_some());
        assert_eq!(held.to_hand_over(&homes(&both)), None);
        // What was made in the home that lost its place is a no, as it was
        // made at a point from before the one that stands began.
        let (record, known) = both.read_timed(&team, &none).unwrap();
        let made = |at: &str, generation| Made { who: did(1), power: None, at: at.into(), made: T0 + DAY, generation, not_before: Vec::new(), person: true };
        let asked = [made(&two.cause, 2), made(&stands, 2), made(&two.cause, 1)];
        assert_eq!(could_in(&both, &record, &known, &asked, T0 + DAY).unwrap(), ["no", "yes", "yes"]);
        // Before the first round of a device, what it read says where the team is.
        let next = Secrets { cause: stands, ..Secrets::new(&team, 2) };
        assert!(held.take(next.clone()));
        let fresh = Held { now: None, ..held.clone() };
        assert_eq!(fresh.current_by(&both, &read(&both)), Some(next.clone()));
        assert_eq!(place(&mut held, &both), Some(next.clone()));
        assert_eq!(held.to_hand_over(&homes(&both)), Some(&next));
    }

    #[test]
    fn a_home_nothing_was_read_from_is_not_left_for_an_older_one() {
        let none = flowsta_certificates::NoRecords;
        let start = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(start.founding.as_ref().unwrap()).unwrap().hash;
        // A change nobody goes with stands where the removal would.
        let (mut removed, mut noticed) = (start.clone(), start.clone());
        change(&mut removed, teams::Act::Remove { member: did(3) }, 1, &[1, 2], 1);
        let agreement = start.read(&team, &none).unwrap().state.rules.hash.clone();
        change(&mut noticed, teams::Act::Suspend { member: did(3), agreement }, 1, &[1, 2], 1);
        let mut both = removed.clone();
        both.entries.extend(noticed.entries.clone());
        let (number, head) = (1, noticed.entries[0].hash());
        for voucher in [1, 2] {
            both.heads.push(teams::Head { team: team.clone(), number, head: head.clone(), signed: sign(voucher, &teams::head_text(&team, number, &head, &did(voucher), T0 + 90_000), T0 + 90_000) });
        }
        let record = both.read(&team, &none).unwrap();
        assert_eq!(record.applied[0].hash, head);
        let homes = both.makers_and_causes(&record, &none);
        assert_eq!(homes.len(), 1);
        let one = Secrets { cause: team.clone(), ..Secrets::new(&team, 1) };
        let two = Secrets { cause: removed.entries[0].hash(), ..Secrets::new(&team, 2) };
        let mut held = Held { team, generations: vec![one.clone(), two.clone()], ..Default::default() };
        both.unread = vec![two.cause.clone()];
        held.placed(&both, &record, &homes);
        assert_eq!(held.current(), Some(&two), "what says it stands may be in it");
        both.unread.clear();
        held.placed(&both, &record, &homes);
        assert_eq!(held.current(), Some(&one));
    }

    #[test]
    fn a_piece_opens_only_with_its_generations_key() {
        let (one, two) = (secrets(1), secrets(2));
        let piece = Piece::Founding(json!({ "format": "flowsta.agreement.v1", "title": "Acme" }));
        let (cipher, nonce) = piece.seal(&one).unwrap();
        assert_eq!(Piece::open(&cipher, &nonce, &one), Some(piece));
        assert_eq!(Piece::open(&cipher, &nonce, &two), None);
        let mut bent = cipher.clone();
        bent[0] ^= 1;
        assert_eq!(Piece::open(&bent, &nonce, &one), None);
        // The pointer left in the old home is sealed with the new key.
        let pointer = Piece::Moved(two.clone());
        let (cipher, nonce) = pointer.seal(&two).unwrap();
        assert_eq!(Piece::open(&cipher, &nonce, &one), None, "the old key does not read where the team went");
        assert_eq!(Piece::open(&cipher, &nonce, &two), Some(pointer));
    }

    #[test]
    fn pieces_gather_in_any_order_and_once_each() {
        let founding = Piece::Founding(json!({ "title": "Acme" }));
        let signed = Piece::FoundingSigned(json!({ "act": "sign", "signer": "did:flowsta:uA" }));
        let (two, three) = (secrets(2), secrets(3));
        let got = Pieces::gather([Piece::Moved(three.clone()), signed.clone(), founding.clone(), signed, Piece::Moved(two.clone()), Piece::Moved(three.clone()), founding]);
        assert_eq!(got.founding, Some(json!({ "title": "Acme" })));
        assert_eq!(got.founding_signed.len(), 1);
        assert_eq!(got.moved, [three, two], "each pointer once");
        // A home with no founding agreement yet says so; nothing is guessed.
        let empty = Pieces::default();
        assert!(empty.read("t", &flowsta_certificates::NoRecords).unwrap_err().contains("has not arrived yet"));
        // A record that is not a piece is nothing.
        assert_eq!(Piece::from_value(&json!({ "home": PIECE_FORMAT, "generation": 1, "piece": "something later", "body": {} })), None);
        assert_eq!(Piece::from_value(&json!({ "home": "other", "piece": "founding", "body": {} })), None);
    }

    // ── Who makes each home ──────────────────────────────────────────────

    const T0: u64 = 1_799_139_600_000;

    pub(crate) fn did(seed: u8) -> String {
        let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
        flowsta_agreements::did_of(&key.verifying_key().to_bytes())
    }

    /// The recovery phrase's seed of a test person, and the one of their
    /// device: neither is their identity's.
    fn phrase(seed: u8) -> [u8; 32] {
        let mut all = [seed; 32];
        all[0] = 0xA0;
        all
    }

    pub(crate) fn device(seed: u8) -> ed25519_dalek::SigningKey {
        let mut all = [seed; 32];
        all[0] = 0xB0;
        ed25519_dalek::SigningKey::from_bytes(&all)
    }

    /// The certificate of that device, which their phrase signed.
    pub(crate) fn certificate(seed: u8) -> flowsta_certificates::DeviceCertificate {
        use flowsta_certificates::Capability;
        flowsta_certificates::DeviceCertificate::issue(&[seed; 32], device(seed).verifying_key().to_bytes(), "0123456789abcdef0123456789abcdef", &[Capability::Approve, Capability::Login, Capability::Read, Capability::Sign], 1_000).with_enrollment(&phrase(seed))
    }

    pub(crate) fn keys(seed: u8) -> teams::PersonKeys {
        teams::PersonKeys { phrase_key: flowsta_certificates::public_key(&phrase(seed)), mail_key: None, devices_off: None }
    }

    /// A founding agreement with the keys of everyone who starts the team.
    /// One that is not written right comes back as it is, for what the test
    /// says of it.
    pub(crate) fn named(document: &Value) -> Value {
        let mut document = document.clone();
        let Ok((_, founders)) = teams::rules(&document) else { return document };
        for (founder, _) in founders {
            let seed = (0..=255u8).find(|seed| did(*seed) == founder).expect("a test person");
            teams::name_keys(&mut document, &founder, &keys(seed));
        }
        document
    }

    /// Signed with a person's own device.
    pub(crate) fn sign(seed: u8, text: &str, at: u64) -> teams::Signature {
        use ed25519_dalek::Signer;
        let key = device(seed);
        teams::Signature { signer: did(seed), at, device_key: Some(key.verifying_key().to_bytes()), certificate: Some(certificate(seed)), keys: None, signature: key.sign(text.as_bytes()).to_bytes().to_vec() }
    }

    /// The same with their identity's key alone, which every device of
    /// theirs holds, also one that was stolen.
    pub(crate) fn sign_with_identity_alone(seed: u8, text: &str, at: u64) -> teams::Signature {
        use ed25519_dalek::Signer;
        teams::Signature { signer: did(seed), at, device_key: None, certificate: None, keys: None, signature: ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).sign(text.as_bytes()).to_bytes().to_vec() }
    }

    /// Their signature on the change that brings them in.
    pub(crate) fn coming_in(seed: u8, team: &str, proposal: &str, at: u64) -> teams::Signature {
        teams::Signature { keys: Some(keys(seed)), ..sign(seed, &teams::accept_text(team, proposal, &keys(seed), &did(seed), at), at) }
    }

    /// Signatures on a change, with the keys of whoever it brings in.
    fn signed_by_all(state: &teams::State, proposal: &teams::Proposal, seeds: &[u8], at: u64) -> Vec<teams::Signature> {
        let hash = proposal.hash();
        seeds.iter().map(|seed| if state.names_keys(proposal, &did(*seed)) { coming_in(*seed, &state.team, &hash, at) } else { sign(*seed, &teams::sign_text(&state.team, &hash, &did(*seed), at), at) }).collect()
    }

    /// A record about an agreement, signed with a person's own device.
    pub(crate) fn record(act: flowsta_agreements::Act, seed: u8, hash: &str, at: u64) -> Value {
        use ed25519_dalek::Signer;
        let key = device(seed);
        let mut record = flowsta_agreements::Signed { act, party: did(seed), signer: did(seed), at, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: Some(key.verifying_key().to_bytes()), certificate: Some(certificate(seed)), signature: Vec::new() };
        record.signature = key.sign(record.statement(hash).as_bytes()).to_bytes().to_vec();
        record.to_value()
    }

    /// A group of these people, founded: the pieces a home would hold.
    pub(crate) fn group(seeds: &[u8]) -> Pieces {
        group_with(seeds, &[], &|_| ())
    }

    /// The same, with powers of an app's own, and the agreement edited before anyone signs.
    pub(crate) fn group_with(seeds: &[u8], powers: &[(String, String)], edit: &dyn Fn(&mut Value)) -> Pieces {
        let people: Vec<String> = seeds.iter().map(|seed| did(*seed)).collect();
        let mut document = teams::group_agreement("The three of us", &people, "2027-01-05T09:00:00Z", "2027-02-04T09:00:00Z", powers);
        edit(&mut document);
        let document = named(&document);
        let hash = flowsta_agreements::check(&document).expect("the agreement reads").hash;
        // The first of them made it: their record of that, then everyone's signature.
        let signed = seeds[..1]
            .iter()
            .map(|seed| (seed, flowsta_agreements::Act::Made))
            .chain(seeds.iter().map(|seed| (seed, flowsta_agreements::Act::Sign)))
            .map(|(seed, act)| {
                record(act, *seed, &hash, T0 + 1000)
            })
            .collect();
        Pieces { founding: Some(document), founding_signed: signed, ..Default::default() }
    }

    /// Adds a change to the pieces: proposed by `by`, signed by `signers`, placed by `placer`.
    pub(crate) fn change(pieces: &mut Pieces, act: teams::Act, by: u8, signers: &[u8], placer: u8) {
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let number = pieces.read(&team, &flowsta_certificates::NoRecords).unwrap().state.number;
        let at = T0 + 10_000 + number * 1000;
        change_at(pieces, act, by, signers, placer, at);
    }

    fn change_at(pieces: &mut Pieces, act: teams::Act, by: u8, signers: &[u8], placer: u8, at: u64) {
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &flowsta_certificates::NoRecords).unwrap().state;
        // A wait to replace an owner begins under the agreement as it stands.
        let act = match act {
            teams::Act::ReplaceStart { who, takes, agreement } if agreement.is_empty() => teams::Act::ReplaceStart { who, takes, agreement: state.rules.hash.clone() },
            other => other,
        };
        let proposal = teams::Proposal { team: team.clone(), act, by: did(by), at, open_until: None, note: None, using: None, rests_on: None };
        let hash = proposal.hash();
        let signatures = signed_by_all(&state, &proposal, signers, at + 1);
        let placed = sign(placer, &teams::place_text(&team, &teams::placed_as(&hash, &signatures), &state.head, state.number + 1, &did(placer), at + 2), at + 2);
        pieces.entries.push(teams::Entry { proposal, signatures, previous: state.head.clone(), number: state.number + 1, placed });
    }

    #[test]
    fn what_is_signed_with_the_identitys_key_alone_counts_for_nothing_in_a_team() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group(&[1, 2]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &none).unwrap().state;
        let add = teams::Proposal { team: team.clone(), act: teams::Act::Add { member: did(3), kind: teams::Kind::Person, roles: state.members[0].roles.clone(), answers_to: None, answers_to_role: None, until: None, agreement: state.rules.hash.clone() }, by: did(1), at: T0 + 5000, open_until: None, note: None, using: None, rests_on: None };
        let (hash, at) = (add.hash(), T0 + 5001);
        let text = |seed: u8| teams::sign_text(&team, &hash, &did(seed), at);
        // A change, as 1's laptop would sign it after it was stolen.
        let stolen = sign_with_identity_alone(1, &text(1), at);
        assert!(stolen.holds(&text(1), &none).is_ok() && state.would_take(&add, &stolen).is_err());
        assert!(!has_signed(&state, &add, &did(1), &[(hash.clone(), stolen.clone())]));
        assert!(signed_by_its_maker(&state, &add, std::slice::from_ref(&stolen), &none).is_err());
        // Beside the good ones it is left out, and the change is made all the same.
        let good = vec![sign(1, &text(1), at), sign(2, &text(2), at), coming_in(3, &team, &hash, at)];
        let mut all = good.clone();
        all.insert(0, stolen);
        let placing = signatures_to_place(&state, &add, all, at + 1000);
        assert_eq!(placing.len(), 3);
        // Someone coming in names their keys, and names them with a device of theirs.
        let bare = sign(3, &text(3), at);
        assert!(state.would_take(&add, &bare).is_err());
        let accept = teams::accept_text(&team, &hash, &keys(3), &did(3), at);
        let by_identity = teams::Signature { keys: Some(keys(3)), ..sign_with_identity_alone(3, &accept, at) };
        assert!(by_identity.holds(&accept, &none).is_ok() && state.would_take(&add, &by_identity).is_err());
        // A word handed over, asked or noted in the team is held to the same.
        assert!(state.counts(&sign(1, "a word", at), "a word", &none).is_ok());
        assert!(state.counts(&sign_with_identity_alone(1, "a word", at), "a word", &none).is_err());
        // Placed under what was signed with it: the keys cannot be swapped afterwards.
        change(&mut pieces, add.act.clone(), 1, &[1, 2, 3], 1);
        assert!(pieces.read(&team, &none).unwrap().state.keys_of(&did(3)).is_some_and(|known| known.phrase_key == keys(3).phrase_key));
        let entry = pieces.entries.last_mut().unwrap();
        let last = entry.signatures.last_mut().unwrap();
        last.keys = Some(keys(9));
        assert!(pieces.read(&team, &none).unwrap().applied.is_empty());
    }

    const DAY: u64 = 24 * 60 * 60 * 1000;
    /// A time the nodes held something at, well after the test team's start.
    const HELD: i64 = 1_800_000_000_000;

    #[test]
    fn a_team_that_someone_else_changed_is_read_again_by_an_open_page() {
        let mut pieces = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let mut seen = BTreeMap::new();
        let mut looks = |pieces: &Pieces, key: &str| looks_new(&mut seen, key.to_string(), Looks::of(pieces, &pieces.read(&team, &flowsta_certificates::NoRecords).unwrap()));
        assert!(!looks(&pieces, "one"), "the first time there is nothing to compare it with");
        assert!(!looks(&pieces, "one"));
        change(&mut pieces, teams::Act::Leave, 3, &[3], 3);
        assert!(looks(&pieces, "one") && !looks(&pieces, "one"));
        // A change that waits is shown too.
        let waits = pieces.entries[0].proposal.clone();
        pieces.proposals.push(waits);
        assert!(looks(&pieces, "one"));
        assert!(!looks(&pieces, "another"), "each by itself");
    }

    #[test]
    fn someone_in_the_team_until_a_day_is_ended_by_a_vault_once_the_day_is_well_past() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group_with(&[1, 2], &[], &|_| ());
        pieces.holders = Some(nodes(2));
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &none).unwrap().state;
        let day = T0 + 30 * DAY;
        // The change an invite makes names the day when it has one.
        assert_eq!(invite_change(&did(3), &["member".to_string()], Some(day))["until"], json!(day));
        assert!(invite_change(&did(3), &["member".to_string()], None).get("until").is_none());
        change(&mut pieces, teams::Act::Add { member: did(3), kind: teams::Kind::Person, roles: state.members[0].roles.clone(), answers_to: None, answers_to_role: None, until: Some(day), agreement: state.rules.hash.clone() }, 1, &[1, 2, 3], 1);
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert_eq!(record.state.member(&did(3)).and_then(|guest| guest.until), Some(day));
        let (people, i_may, _) = standing_in(&record.state, &did(3), day + 1);
        let guest = people.iter().find(|person| person.did == did(3)).unwrap();
        assert_eq!((guest.until, guest.kept), (Some(day), false));
        assert!(i_may.is_empty() && record.state.goes_on_without(&did(3)), "past their day, with a team that goes on without them");
        assert!(!standing_in(&record.state, &did(3), day).1.is_empty(), "on their last day they still take part");
        // A Vault of someone in the team says so by itself, a while past the day, and nobody outside does.
        assert_eq!(member_to_end(&pieces, &record, &known, &did(1), day + PLACE_TIMED_AFTER_MS - 1), None);
        let well_past = day + PLACE_TIMED_AFTER_MS + 30 * 60 * 1000;
        assert_eq!(member_to_end(&pieces, &record, &known, &did(1), well_past), Some(did(3)));
        assert_eq!(member_to_end(&pieces, &record, &known, &did(9), well_past), None);
        assert_eq!(member_to_end(&Pieces { holders: None, ..pieces.clone() }, &record, &known, &did(1), well_past), None);
        // The change that ends it rests on the network's time, is due once the day is past, and moves the home as a leaving does.
        let mut said = pieces.clone();
        change(&mut said, teams::Act::EndMember { member: did(3), agreement: state.rules.hash.clone() }, 2, &[2], 2);
        let end = said.entries.last().unwrap().clone();
        assert!(needs_time(&record.state, &end.proposal, &[did(2)]));
        assert!(!due(&record.state, &known, &end.proposal, &[did(2)], day) && due(&record.state, &known, &end.proposal, &[did(2)], day + 1));
        let ended = teams::apply(&record.state, &end, &none, &|_| Some(day + DAY)).expect("the day has come");
        assert!(someone_went(&record.state, &ended) && ended.member(&did(3)).is_none());
        assert!(!made_under_another(&end.proposal.act, &record.state));
        // To them it is their day that came, and not a leaving.
        said.timed.push(held_at(&proposal_about(&end.proposal.hash()), (day + DAY) as i64));
        let (ended, known) = said.read_timed(&team, &none).unwrap();
        let past = crate::team_past::past_of(&said, &ended, &known, &did(3), &none).expect("their time ended");
        assert_eq!((past.how, past.answered), (crate::team_past::How::Day, 0));
        assert_eq!(names(&json!({ "act": "end_member", "member": did(3) })), Some(("agreement", "end_member")));
        assert_eq!(names(&json!({ "act": "renew_member", "member": did(3) })), Some(("agreement", "renew_member")));
    }

    #[test]
    fn a_tie_a_teams_own_end_and_notice_to_leave_are_read_for_the_page_and_the_round() {
        let none = flowsta_certificates::NoRecords;
        let proposed = |team: &str, act: teams::Act, by: u8| teams::Proposal { team: team.to_string(), act, by: did(by), at: T0 + 20_000, open_until: None, note: None, using: None, rests_on: None };

        // A tie: four people, adding takes more than half, and the first of them settles a tie after 5 days.
        let pieces = group_with(&[1, 2, 3, 4], &[], &|document| {
            document["blocks"][2]["custom"]["needed"]["add_member"] = json!("more_than_half");
            document["blocks"][2]["custom"]["tie_breaker"] = json!({ "who": did(1), "after_days": 5 });
        });
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        let state = &record.state;
        let add = proposed(&team, teams::Act::Add { member: did(5), kind: teams::Kind::Person, roles: state.members[0].roles.clone(), answers_to: None, answers_to_role: None, until: None, agreement: state.rules.hash.clone() }, 2);
        // Two of four is a tie; one or three is not. Until it is shown, there is no day yet.
        assert_eq!(tie_out(state, &known, &add, &[did(2), did(3)]), Some(TieOut { who: did(1), days: 5, from: None }));
        assert_eq!(tie_out(state, &known, &add, &[did(2)]), None);
        assert_eq!(tie_out(state, &known, &add, &[did(2), did(3), did(4)]), None);
        // With the tie-breaker's own signature in the half, it waits for its days; without, it is only short of signatures.
        assert!(tie_signed(state, &add, &[did(1), did(2)]) && !tie_signed(state, &add, &[did(2), did(3)]));
        assert!(needs_time(state, &add, &[did(1), did(2)]));

        // A team's own end: on a day, or after ten days with fewer than three people.
        let on = T0 + 60 * DAY;
        let mut ends = group_with(&[1, 2, 3], &[], &|document| document["blocks"][2]["custom"]["team_ends"] = json!({ "on": on, "below": 3, "after_days": 10 }));
        ends.holders = Some(nodes(2));
        let team = flowsta_agreements::check(ends.founding.as_ref().unwrap()).unwrap().hash;
        let (record, known) = ends.read_timed(&team, &none).unwrap();
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_ON, on)));
        // A Vault of someone in the team says so by itself a while past the day, and nobody outside does.
        assert_eq!(team_end_to_say(&ends, &record, &known, &did(1), on + PLACE_TIMED_AFTER_MS - 1), None);
        let well_past = on + PLACE_TIMED_AFTER_MS + 30 * 60 * 1000;
        assert_eq!(team_end_to_say(&ends, &record, &known, &did(1), well_past), Some(teams::TEAM_ENDS_ON));
        assert_eq!(team_end_to_say(&ends, &record, &known, &did(9), well_past), None);
        assert_eq!(team_end_to_say(&Pieces { holders: None, ..ends.clone() }, &record, &known, &did(1), well_past), None);
        // The change that says so rests on the network's time and is due once the day has come.
        let ended = proposed(&team, teams::Act::Ended { rule: teams::TEAM_ENDS_ON.to_string(), agreement: record.state.rules.hash.clone() }, 1);
        assert!(needs_time(&record.state, &ended, &[did(1)]));
        assert!(!due(&record.state, &known, &ended, &[did(1)], on - 1) && due(&record.state, &known, &ended, &[did(1)], on));
        // One of the three leaves: too few from then, and the earlier of the two ends counts.
        change(&mut ends, teams::Act::Leave, 3, &[3], 3);
        let left = ends.entries.last().unwrap().clone();
        let (record, known) = ends.read_timed(&team, &none).unwrap();
        assert_eq!(record.state.below_since, Some(left.hash()), "{:?}", record.set_aside.iter().map(|aside| aside.why.clone()).collect::<Vec<_>>());
        // The days count from a time the Vaults of the people who stay ask for; until there is one, only the day stands.
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_ON, on)));
        assert!(times_wanted(&ends, &record, &known, &did(1), T0 + DAY).contains(&left.hash()));
        // The nodes held the leaving, but nobody else's Vault has seen it yet: still no start.
        ends.timed.push(held_at(&left.hash(), HELD));
        let (record, known) = ends.read_timed(&team, &none).unwrap();
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_ON, on)));
        // One of the two who stay saw it at once; one person's word is not enough.
        let first = note(&ends, 1, left.number, &left.hash());
        ends.timed.push(held_at(&head_about(&first), HELD));
        ends.heads.push(first);
        let (record, known) = ends.read_timed(&team, &none).unwrap();
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_ON, on)));
        let mut outside = ends.clone();
        outside.heads.push(note(&ends, 9, left.number, &left.hash()));
        assert!(times_wanted(&outside, &record, &known, &did(9), T0 + DAY).is_empty(), "nobody outside the team looks for a time, even for a note of their own");
        // The other saw it two days later: the ten days count from then, not from when the leaving was held.
        let seen = note(&ends, 2, left.number, &left.hash());
        ends.timed.push(held_at(&head_about(&seen), HELD + 2 * DAY as i64));
        ends.heads.push(seen);
        let (record, known) = ends.read_timed(&team, &none).unwrap();
        let at = HELD as u64 + 12 * DAY;
        assert!(at < on);
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_BELOW, at)));
        let too_few = proposed(&team, teams::Act::Ended { rule: teams::TEAM_ENDS_BELOW.to_string(), agreement: record.state.rules.hash.clone() }, 1);
        assert!(!due(&record.state, &known, &too_few, &[did(1)], at - 1) && due(&record.state, &known, &too_few, &[did(1)], at));

        // Two people, and one leaves: the days count from the first note of the one who stays, never from the nodes' time on the leaving alone.
        // Of a pair, neither removes the other: one's leaving waits on their notice, whoever signs.
        let bound = group_with(&[1, 2], &[], &|document| document["blocks"][2]["custom"]["leave_notice"] = json!({ "days": 7 }));
        let team = flowsta_agreements::check(bound.founding.as_ref().unwrap()).unwrap().hash;
        assert!(leaves_on_notice(&bound.read(&team, &none).unwrap().state, &proposed(&team, teams::Act::Leave, 2), &[did(2)]), "one of a pair leaves on notice");
        let mut pair = group_with(&[1, 2], &[], &|document| document["blocks"][2]["custom"]["team_ends"] = json!({ "on": on, "below": 2, "after_days": 10 }));
        pair.holders = Some(nodes(2));
        let team = flowsta_agreements::check(pair.founding.as_ref().unwrap()).unwrap().hash;
        change(&mut pair, teams::Act::Leave, 2, &[2], 2);
        let gone = pair.entries.last().unwrap().clone();
        pair.timed.push(held_at(&gone.hash(), HELD));
        let (record, known) = pair.read_timed(&team, &none).unwrap();
        assert_eq!(record.state.below_since, Some(gone.hash()), "{:?}", record.set_aside.iter().map(|aside| aside.why.clone()).collect::<Vec<_>>());
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_ON, on)), "the nodes' time on the leaving alone starts nothing");
        let own = note(&pair, 1, gone.number, &gone.hash());
        pair.timed.push(held_at(&head_about(&own), HELD + 3 * DAY as i64));
        pair.heads.push(own);
        let (record, known) = pair.read_timed(&team, &none).unwrap();
        assert_eq!(team_end(&record.state, &known), Some((teams::TEAM_ENDS_BELOW, HELD as u64 + 13 * DAY)));

        // Notice before leaving: every person gives 7 days.
        let mut asks = group_with(&[1, 2, 3], &[], &|document| document["blocks"][2]["custom"]["leave_notice"] = json!({ "days": 7 }));
        asks.holders = Some(nodes(2));
        let team = flowsta_agreements::check(asks.founding.as_ref().unwrap()).unwrap().hash;
        let (record, known) = asks.read_timed(&team, &none).unwrap();
        let leave = proposed(&team, teams::Act::Leave, 3);
        assert_eq!(record.state.owes_notice(&did(3)), Some(7));
        // Their own signature leaves on notice; with the two who could remove them, at once.
        assert!(leaves_on_notice(&record.state, &leave, &[did(3)]) && needs_time(&record.state, &leave, &[did(3)]));
        assert!(!leaves_on_notice(&record.state, &leave, &[did(1), did(2), did(3)]));
        // Giving up a role of one's own is counted by nobody, whoever else signed; where the rule names no role, it is not held to notice.
        let gives = proposed(&team, teams::Act::TakeRole { member: did(3), role: record.state.members[0].roles[0].clone() }, 3);
        assert!(has_its_number(&record.state, &gives, &[did(1), did(3)]) && !has_its_number(&record.state, &gives, &[did(1)]));
        assert!(!needs_time(&record.state, &gives, &[did(3)]));
        // No notice said: a leaving is never due.
        assert!(!due(&record.state, &known, &leave, &[did(3)], T0 + 400 * DAY));
        // Where every person owes notice, a role brings nothing new to a person.
        assert!(!brings_notice(&record.state, &did(2), "member"));
        assert_eq!(member_change("notice", None, None), Some(json!({ "act": "notice" })));
        assert_eq!(member_change("notice_back", None, None), Some(json!({ "act": "notice_back" })));
        assert_eq!(member_change("notice", Some(&did(2)), None), None, "nobody says it for someone else");
        assert_eq!(names(&json!({ "act": "notice" })), Some(("agreement", "notice")));
        // Said: the leaving is due once the notice has stood for its days.
        change(&mut asks, teams::Act::Notice { agreement: record.state.rules.hash.clone() }, 3, &[3], 3);
        let said = asks.entries.last().unwrap().clone();
        let (record, known) = asks.read_timed(&team, &none).unwrap();
        assert_eq!(record.state.notice_of(&did(3)), Some((said.hash().as_str(), 7)));
        // Its days count from when someone else's Vault had seen it; their own Vault's word is not enough.
        assert!(!due(&record.state, &known, &leave, &[did(3)], T0 + 400 * DAY));
        assert!(times_wanted(&asks, &record, &known, &did(1), T0 + DAY).contains(&said.hash()));
        asks.timed.push(held_at(&said.hash(), HELD));
        let own = note(&asks, 3, said.number, &said.hash());
        asks.timed.push(held_at(&head_about(&own), HELD));
        asks.heads.push(own);
        let (record, known) = asks.read_timed(&team, &none).unwrap();
        assert!(!due(&record.state, &known, &leave, &[did(3)], T0 + 400 * DAY));
        let seen = note(&asks, 1, said.number, &said.hash());
        asks.timed.push(held_at(&head_about(&seen), HELD + DAY as i64));
        asks.heads.push(seen);
        let (record, known) = asks.read_timed(&team, &none).unwrap();
        let from = HELD as u64 + 8 * DAY;
        assert!(!due(&record.state, &known, &leave, &[did(3)], from - 1) && due(&record.state, &known, &leave, &[did(3)], from));
        // A notice can be used for 30 days once its days are over, and no longer.
        assert!(due(&record.state, &known, &leave, &[did(3)], from + 30 * DAY) && !due(&record.state, &known, &leave, &[did(3)], from + 30 * DAY + 1));
        // Taken back: no notice stands.
        change(&mut asks, teams::Act::NoticeBack { agreement: record.state.rules.hash.clone() }, 3, &[3], 3);
        assert_eq!(asks.read(&team, &none).unwrap().state.notice_of(&did(3)), None);
    }

    #[test]
    fn a_version_the_team_could_not_go_on_under_is_refused_before_anyone_signs() {
        let none = flowsta_certificates::NoRecords;
        let pieces = group(&[1, 2]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &none).unwrap().state;
        let role = state.members[0].roles[0].clone();
        assert_eq!(would_hold(&state, &state.rules), Ok(()));
        let with = |change: &dyn Fn(&mut teams::Rules)| {
            let mut new = state.rules.clone();
            change(&mut new);
            would_hold(&state, &new)
        };
        let held = |new: &mut teams::Rules, power: teams::May| new.roles.iter_mut().find(|(name, _)| *name == role).unwrap().1.retain(|have| *have != power);
        // A role with the power is not enough: somebody has to hold it.
        for (power, why) in [(teams::May::AddMember, "invite people"), (teams::May::ChangeAgreement, "change its agreement")] {
            assert!(with(&|new| {
                held(new, power);
                new.roles.push(("steward".into(), vec![power]));
            })
            .unwrap_err()
            .contains(why));
        }
        // Two could change it, and it says nobody takes over.
        assert!(with(&|new| new.if_someone_cannot_act = teams::IfSomeoneCannotAct::NobodyYet).unwrap_err().contains("more than one person"));
        // A rename alone holds; and the one named to take over is found under the new name.
        assert_eq!(with(&|new| assert!(new.rename_role(&role, "keeper"))), Ok(()));
        assert_eq!(
            with(&|new| {
                assert!(new.rename_role(&role, "keeper"));
                new.if_someone_cannot_act = teams::IfSomeoneCannotAct::Named { phrase_key: None, who: did(2), days: 30 };
            }),
            Err(NAMED_CAN_CHANGE.into())
        );
        // An AI holds a role that now lets its holders invite.
        let mut with_ai = state.clone();
        let ai = teams::Member { did: did(9), kind: teams::Kind::Ai, roles: vec!["helper".into()], answers_to: Some(did(1)), ..with_ai.members[0].clone() };
        with_ai.members.push(ai);
        let helper = |powers: &[teams::May]| {
            let mut new = state.rules.clone();
            new.roles.push(("helper".into(), powers.to_vec()));
            would_hold(&with_ai, &new)
        };
        assert_eq!(helper(&[teams::May::Read]), Ok(()));
        assert!(helper(&[teams::May::Read, teams::May::AddMember]).unwrap_err().contains("An AI in the team holds that role"));
    }

    #[test]
    fn who_can_be_a_member_is_looked_at_again_after_its_months_and_not_before() {
        let none = flowsta_certificates::NoRecords;
        let says = |months: Option<u32>| {
            group_with(&[1, 2], &[], &move |document| {
                let mut said = json!({ "says": "People who bake" });
                if let Some(months) = months {
                    said["again_every_months"] = json!(months);
                }
                document["blocks"][2]["custom"]["who_can_be"] = said;
            })
        };
        let pieces = says(Some(6));
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let record = pieces.read(&team, &none).unwrap();
        // From the day the agreement was made: 2027-01-05.
        let made = crate::team_rules::day_start("2027-01-05T09:00:00Z").unwrap();
        assert!(!time_to_look(&pieces, &record, None, made + 6 * MONTH_MS - 1));
        assert!(time_to_look(&pieces, &record, None, made + 6 * MONTH_MS));
        // Once this person has looked, six months from then.
        let looked = made + 7 * MONTH_MS;
        assert!(!time_to_look(&pieces, &record, Some(looked), looked + 1) && time_to_look(&pieces, &record, Some(looked), looked + 6 * MONTH_MS));
        // Never, where the team says no months.
        let pieces = says(None);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        assert!(!time_to_look(&pieces, &pieces.read(&team, &none).unwrap(), None, made + 600 * MONTH_MS));
        let kept: Held = serde_json::from_value(json!({ "team": team, "generations": [] })).expect("what was kept before reads");
        assert_eq!(kept.looked_at, None);
    }

    #[test]
    fn giving_up_a_role_that_carries_notice_waits_on_the_notice_as_a_leaving_does() {
        let none = flowsta_certificates::NoRecords;
        let proposed = |team: &str, act: teams::Act, by: u8| teams::Proposal { team: team.to_string(), act, by: did(by), at: T0 + 20_000, open_until: None, note: None, using: None, rests_on: None };
        // Three members; the third is also the steward, and stewards give 7 days of notice.
        let mut pieces = group_with(&[1, 2, 3], &[], &|document| {
            let may = document["blocks"][1]["custom"]["roles"]["member"].clone();
            document["blocks"][1]["custom"]["roles"]["steward"] = may;
            document["blocks"][0]["roles"]["steward"] = json!([did(3)]);
            document["blocks"][2]["custom"]["leave_notice"] = json!({ "days": 7, "roles": ["steward"] });
        });
        pieces.holders = Some(nodes(2));
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        let state = &record.state;
        assert_eq!(state.member(&did(3)).map(|steward| steward.roles.len()), Some(2));
        assert_eq!((state.owes_notice(&did(3)), state.owes_notice(&did(1))), (Some(7), None));
        // Their own signature: it waits on their notice, is counted by nobody, and is never due with no notice said.
        let gives = proposed(&team, teams::Act::TakeRole { member: did(3), role: "steward".into() }, 3);
        assert!(gives_up_on_notice(state, &gives, &did(3), "steward", &[did(3)]));
        assert!(needs_time(state, &gives, &[did(3)]) && has_its_number(state, &gives, &[did(3)]));
        assert!(!due(state, &known, &gives, &[did(3)], T0 + 400 * DAY));
        // With the two who could remove them, at once.
        assert!(!gives_up_on_notice(state, &gives, &did(3), "steward", &[did(1), did(2), did(3)]));
        // Their other role carries none, and a role someone else takes from them is not theirs to give notice for.
        let plain = proposed(&team, teams::Act::TakeRole { member: did(3), role: "member".into() }, 3);
        assert!(!gives_up_on_notice(state, &plain, &did(3), "member", &[did(3)]) && !needs_time(state, &plain, &[did(3)]));
        let taken = proposed(&team, teams::Act::TakeRole { member: did(3), role: "steward".into() }, 1);
        assert!(!gives_up_on_notice(state, &taken, &did(3), "steward", &[did(1)]));
        // The role brings notice to someone who does not owe it yet.
        assert!(brings_notice(state, &did(2), "steward") && !brings_notice(state, &did(3), "steward"));
        // Notice said and seen by someone else's Vault a day later: due 7 days from then, for 30 days.
        change(&mut pieces, teams::Act::Notice { agreement: state.rules.hash.clone() }, 3, &[3], 3);
        let said = pieces.entries.last().unwrap().clone();
        pieces.timed.push(held_at(&said.hash(), HELD));
        for (by, at) in [(3, HELD), (1, HELD + DAY as i64)] {
            let seen = note(&pieces, by, said.number, &said.hash());
            pieces.timed.push(held_at(&head_about(&seen), at));
            pieces.heads.push(seen);
        }
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert_eq!(record.state.notice_of(&did(3)), Some((said.hash().as_str(), 7)), "{:?}", record.set_aside.iter().map(|aside| aside.why.clone()).collect::<Vec<_>>());
        let from = HELD as u64 + 8 * DAY;
        assert!(!due(&record.state, &known, &gives, &[did(3)], from - 1) && due(&record.state, &known, &gives, &[did(3)], from));
        assert!(!due(&record.state, &known, &gives, &[did(3)], from + 30 * DAY + 1));
    }

    #[test]
    fn someone_the_team_suspended_shows_as_suspended_and_sits_out() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group_with(&[1, 2, 3], &[], &|_| ());
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &none).unwrap().state;
        assert_eq!(member_change("suspend", Some(&did(3)), None), Some(json!({ "act": "suspend", "member": did(3) })));
        assert_eq!(member_change("unsuspend", Some(&did(3)), None), Some(json!({ "act": "unsuspend", "member": did(3) })));
        assert_eq!(names(&json!({ "act": "suspend", "member": did(3) })), Some(("agreement", "suspend")));
        assert_eq!(names(&json!({ "act": "unsuspend", "member": did(3) })), Some(("agreement", "unsuspend")));
        assert!(!sits_out(&state, &did(3)));
        change(&mut pieces, teams::Act::Suspend { member: did(3), agreement: state.rules.hash.clone() }, 1, &[1, 2], 1);
        let record = pieces.read(&team, &none).unwrap();
        assert!(record.state.is_suspended(&did(3)), "{:?}", record.set_aside.iter().map(|aside| aside.why.clone()).collect::<Vec<_>>());
        let (people, i_may, can_invite_as) = standing_in(&record.state, &did(3), T0 + DAY);
        assert!(people.iter().find(|person| person.did == did(3)).unwrap().suspended && !people[0].suspended);
        assert!(i_may.iter().all(|may| *may == "read") && can_invite_as.is_empty());
        assert!(sits_out(&record.state, &did(3)) && !sits_out(&record.state, &did(1)));
        assert_eq!(sits_out_why(&record.state, &did(3)), SUSPENDED_WAITS);
        // Who a rule names is a person in the team, suspended or not.
        let naming = |rule: &str, value: Value| names_people_in_the_team(&record.state, &[crate::team_rules::RuleEdit { rule: rule.into(), value, until: None }]);
        assert!(naming("tie_breaker", json!({ "who": did(3), "after_days": 7 })).is_ok() && naming("tie_breaker", json!("none")).is_ok());
        assert_eq!(naming("tie_breaker", json!({ "who": did(9), "after_days": 7 })).unwrap_err(), "Whoever settles a tie is a person in the team.");
        assert_eq!(naming("cannot_act", json!({ "named": did(9) })).unwrap_err(), "Whoever takes over is a person in the team.");
        // Lifted by the team, they take part again.
        change(&mut pieces, teams::Act::Unsuspend { member: did(3), agreement: state.rules.hash.clone() }, 2, &[1, 2], 2);
        let lifted = pieces.read(&team, &none).unwrap().state;
        assert!(!lifted.is_suspended(&did(3)) && !sits_out(&lifted, &did(3)));
    }

    fn nodes(need: usize) -> crate::node_time::Holders {
        use crate::node_time::tests::node;
        crate::node_time::Holders { need, nodes: vec![node(1), node(2), node(3)] }
    }

    /// The proof that nodes 1 and 2 held `about` at this time.
    fn held_at(about: &str, at: i64) -> crate::node_time::Timed {
        crate::node_time::tests::timed(about, &[(1, at), (2, at)])
    }

    fn note(pieces: &Pieces, by: u8, number: u64, head: &str) -> teams::Head {
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let at = T0 + 50_000;
        teams::Head { team: team.clone(), number, head: head.to_string(), signed: sign(by, &teams::head_text(&team, number, head, &did(by), at), at) }
    }

    #[test]
    fn a_wait_to_replace_an_owner_runs_on_the_nodes_time_and_on_someone_else_having_seen_it() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group(&[1, 2, 3]);
        pieces.holders = Some(nodes(2));
        // The nodes' times, all well before this test's "now", so what
        // would stand by this device's clock is decided by them alone.
        let held0 = T0 as i64 - 60 * DAY as i64;
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let days = match pieces.read(&team, &none).unwrap().state.rules.if_someone_cannot_act {
            teams::IfSomeoneCannotAct::TheOthers { days } => days as i64,
            other => panic!("the test team's rule: {other:?}"),
        };
        // 1 and 2 begin the wait to replace 3 (it is counted as removing 3 is: two of them), and at once place its end too.
        change(&mut pieces, teams::Act::ReplaceStart { who: did(3), takes: None, agreement: String::new() }, 1, &[1, 2], 1);
        let start = pieces.entries[0].clone();
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert_eq!(record.state.replacing.len(), 1, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        let now = start.placed.at + 1000;
        assert_eq!(times_wanted(&pieces, &record, &known, &did(1), now), vec![start.hash()], "whoever placed it gets its time");
        // What the page is given: the wait, not yet timed; who may end or cancel it.
        let shown = replacing_out(&record.state, &known, &did(2));
        assert_eq!((shown.len(), shown[0].began, shown[0].over_at, shown[0].i_may_finish, shown[0].i_may_cancel), (1, None, None, true, false));
        assert!(replacing_out(&record.state, &known, &did(3))[0].i_may_cancel && !replacing_out(&record.state, &known, &did(3))[0].i_may_finish);
        assert_eq!(can_replace(&record.state, &did(2)), (vec![did(1)], Some(days as u32)), "not the owner whose wait has begun");
        let mut stuck = record.state.clone();
        stuck.replacing[0].rest = !stuck.rest_decides(&did(3));
        assert!(can_replace(&stuck, &did(2)).0.contains(&did(3)), "a wait that can't be finished the way it began keeps nobody from beginning another");
        let over = replacing_out(&stuck, &known, &did(2));
        assert!(over[0].stale && !over[0].i_may_finish && !shown[0].stale, "and nobody is offered to finish it");
        assert_eq!(replace_change("start", Some("x"), None).unwrap()["act"], "replace_start");
        // The format names the person "who": a change that holds any other
        // word for them is refused when it is read.
        assert_eq!(replace_change("start", Some("x"), None).unwrap(), json!({ "act": "replace_start", "who": "x" }));
        assert!(replace_change("finish", None, None).is_none() && replace_change("cancel", None, Some("h")).is_some());
        assert!(times_wanted(&pieces, &record, &known, &did(2), now).is_empty(), "nobody else does, at first");
        assert_eq!(times_wanted(&pieces, &record, &known, &did(2), now + PLACE_BY_ANYONE_AFTER_MS), vec![start.hash()], "ten minutes on, anyone does");
        change(&mut pieces, teams::Act::ReplaceFinish { start: start.proposal.hash() }, 1, &[1, 2], 1);
        let finish = pieces.entries[1].clone();
        let fin = proposal_about(&finish.proposal.hash());
        let applied = |pieces: &Pieces| pieces.read(&team, &none).unwrap().applied.len();
        assert_eq!(applied(&pieces), 1, "with no time, the end waits");

        // The nodes held the start, and held the end long after: not enough
        // while nobody but the two concerned is known to have seen the start.
        pieces.timed.push(held_at(&start.hash(), held0));
        pieces.timed.push(held_at(&fin, held0 + (days + 3) * DAY as i64));
        assert_eq!(applied(&pieces), 1);
        // The owner's own note does not count, nor the note of whoever began it.
        for by in [1, 3] {
            let own = note(&pieces, by, 1, &start.hash());
            pieces.timed.push(held_at(&head_about(&own), held0 + 1000));
            pieces.heads.push(own);
        }
        assert_eq!(applied(&pieces), 1);
        // 2's Vault saw the start: its note follows it. The note needs its own time.
        let seen = note(&pieces, 2, 1, &start.hash());
        pieces.heads.push(seen.clone());
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert_eq!(times_wanted(&pieces, &record, &known, &did(2), now), vec![head_about(&seen)], "2's Vault gets a time for its note");
        assert!(!times_wanted(&pieces, &record, &known, &did(3), now).contains(&head_about(&seen)));
        // One in 2's name, dated before it and made with their identity's key alone, does not take its place.
        let mut in_their_name = pieces.clone();
        in_their_name.heads.insert(0, teams::Head { signed: sign_with_identity_alone(2, &teams::head_text(&team, 1, &start.hash(), &did(2), seen.signed.at - 10), seen.signed.at - 10), ..seen.clone() });
        assert_eq!(times_wanted(&in_their_name, &record, &known, &did(2), now), vec![head_about(&seen)]);
        assert_eq!(applied(&pieces), 1);

        // Held four days after the start: the wait counts from there, and
        // the end, three days past the wait counted from the start, is early.
        let mut late = pieces.clone();
        late.timed.push(held_at(&head_about(&seen), held0 + 4 * DAY as i64));
        assert_eq!(applied(&late), 1, "the wait began when someone else had seen it");
        // Held two days after the start: the wait is over by the end's time.
        pieces.timed.push(held_at(&head_about(&seen), held0 + 2 * DAY as i64));
        // Someone who leaves after a change that rests on its time still
        // moves the home: its makers are read with the same times.
        {
            let mut moved = pieces.clone();
            let before = moved.read(&team, &none).unwrap().applied.len();
            assert_eq!(before, 2, "the wait and its end are both in the history");
            change(&mut moved, teams::Act::Leave, 2, &[2], 2);
            let record = moved.read(&team, &none).unwrap();
            assert_eq!(record.applied.len(), 3, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
            assert_eq!(moved.makers(&record, &none).len(), 2, "one home more for the leaving");
        }
        // Written and signed but not placed, the end waits for its time:
        // its proposer's Vault looks for it, anyone's after ten minutes,
        // and the page shows it waiting.
        let mut waiting = pieces.clone();
        waiting.entries.truncate(1);
        waiting.proposals.push(finish.proposal.clone());
        waiting.signatures.extend(finish.signatures.iter().map(|signature| (finish.proposal.hash(), signature.clone())));
        waiting.timed.retain(|timed| timed.about != fin);
        let (record, known) = waiting.read_timed(&team, &none).unwrap();
        assert_eq!(record.applied.len(), 1);
        let at = finish.placed.at + 1000;
        assert_eq!(timed_waiting(&waiting, &record, &known, at, 0).len(), 1);
        assert_eq!(times_wanted(&waiting, &record, &known, &did(1), at), vec![fin.clone()]);
        assert!(times_wanted(&waiting, &record, &known, &did(2), at).is_empty());
        assert_eq!(times_wanted(&waiting, &record, &known, &did(2), at + PLACE_BY_ANYONE_AFTER_MS), vec![fin.clone()]);
        assert_eq!(timing_out(&waiting, &record, &known, at).len(), 1);
        // A signature on it that does not hold changes none of that.
        let mut scribbled = waiting.clone();
        scribbled.signatures.push((finish.proposal.hash(), sign(2, "something else", at)));
        assert_eq!(timed_waiting(&scribbled, &record, &known, at, 0).len(), 1);
        // An entry that carries it and does not hold takes it out of nothing.
        let mut junked = waiting.clone();
        junked.entries.push(teams::Entry { signatures: Vec::new(), ..finish.clone() });
        let (record_junked, known_junked) = junked.read_timed(&team, &none).unwrap();
        assert_eq!(timed_waiting(&junked, &record_junked, &known_junked, at, 0).len(), 1);
        // One by the owner in question, who may not end it, is not waited
        // for, and crowds nothing out.
        let theirs = teams::Proposal { by: did(3), ..finish.proposal.clone() };
        let mut crowded = waiting.clone();
        crowded.signatures.push((theirs.hash(), sign(3, &teams::sign_text(&team, &theirs.hash(), &did(3), theirs.at + 1), theirs.at + 1)));
        crowded.proposals.push(theirs);
        assert_eq!(timed_waiting(&crowded, &record, &known, at, 0).iter().map(|(proposal, _)| proposal.by.clone()).collect::<Vec<_>>(), vec![did(1)]);
        // Once the time it has is enough, no more is looked for.
        let mut timed = waiting.clone();
        timed.timed.push(held_at(&fin, held0 + 40 * DAY as i64));
        let (record_timed, known_timed) = timed.read_timed(&team, &none).unwrap();
        assert!(times_wanted(&timed, &record_timed, &known_timed, &did(1), at).is_empty() && timed_waiting(&timed, &record_timed, &known_timed, at, 0).len() == 1);
        // An end written while the wait still runs is given no time.
        let mut running = waiting.clone();
        running.timed.retain(|timed| timed.about != head_about(&seen));
        running.timed.push(held_at(&head_about(&seen), T0 as i64 - 10 * DAY as i64));
        let (record_running, known_running) = running.read_timed(&team, &none).unwrap();
        assert!(times_wanted(&running, &record_running, &known_running, &did(1), at).is_empty() && timing_out(&running, &record_running, &known_running, at).is_empty());
        // The end held once too early, then again in time: the later word counts.
        let mut again = waiting.clone();
        again.timed.push(held_at(&fin, held0 + 5 * DAY as i64));
        let (record_again, known_again) = again.read_timed(&team, &none).unwrap();
        assert_eq!(times_wanted(&again, &record_again, &known_again, &did(1), at), vec![fin.clone()], "it is asked for again");
        again.entries.push(finish.clone());
        assert_eq!(applied(&again), 1, "placed with that time it would not stand");
        again.timed.push(held_at(&fin, held0 + 40 * DAY as i64));
        assert_eq!(applied(&again), 2);
        // A timed change that held and lost its place to another at the
        // same moment is placed again by itself, with its time.
        {
            let mut raced = pieces.clone();
            raced.entries.truncate(1);
            let mut beside = raced.clone();
            change(&mut beside, teams::Act::TakeBack { proposal: "cd".repeat(32) }, 2, &[2], 2);
            let other = beside.entries[1].clone();
            raced.entries.push(other.clone());
            raced.entries.push(finish.clone());
            raced.heads.push(note(&raced, 2, 2, &other.hash()));
            let (record, known) = raced.read_timed(&team, &none).unwrap();
            assert_eq!((record.applied.len(), record.set_aside.len(), record.state.replacing.len()), (2, 1, 1), "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
            let lost = timed_waiting(&raced, &record, &known, at, 0);
            assert_eq!(lost.iter().map(|(proposal, _)| proposal.hash()).collect::<Vec<_>>(), vec![finish.proposal.hash()]);
            assert_eq!(known.get(&fin), Some(&(held0 as u64 + (days as u64 + 3) * DAY)), "it keeps its time");
        }
        // And an early word turning up after the fact undoes nothing.
        let mut after_the_fact = pieces.clone();
        after_the_fact.timed.push(held_at(&fin, held0 + 5 * DAY as i64));
        assert_eq!(applied(&after_the_fact), 2);
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert_eq!(record.applied.len(), 2, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        assert!(record.state.replacing.is_empty() && record.state.member(&did(3)).is_some_and(|member| member.away.is_some()));
        assert_eq!(known.get(&start.hash()), Some(&(held0 as u64 + 2 * DAY)), "the wait began with the note");
        assert!(times_wanted(&pieces, &record, &known, &did(1), now).is_empty() && times_wanted(&pieces, &record, &known, &did(2), now).is_empty());
        // A time for the note cannot be got before the note exists: what
        // is sealed for it holds its signature.
        assert!(!head_about(&seen).contains(&seen.head) && head_about(&seen) != head_about(&teams::Head { signed: sign(2, "something else", seen.signed.at), ..seen.clone() }));

        // The proofs travel with the history: someone handed it reads the same team.
        let carried = History::of(&pieces, &record).expect("a history");
        assert_eq!((carried.timed.len(), carried.heads.len()), (pieces.timed.len(), 3));
        let mut handed = Pieces { founding: Some(carried.founding.clone()), founding_signed: carried.signed.clone(), entries: carried.entries.iter().filter_map(|entry| teams::Entry::from_value(entry).ok()).collect(), heads: carried.heads.iter().filter_map(head_of).collect(), timed: carried.timed.clone(), ..Default::default() };
        assert_eq!(applied(&handed), 1, "a Vault with no list of nodes reads no time");
        handed.holders = Some(nodes(2));
        assert_eq!(handed.read(&team, &none).unwrap().state, record.state);
        // And each piece goes into a home and comes out as it was.
        let piece = Piece::Timed(pieces.timed[0].clone());
        let key = secrets(1);
        let (cipher, nonce) = piece.seal(&key).unwrap();
        assert_eq!(Piece::open(&cipher, &nonce, &key), Some(piece));

        // One node alone cannot move a time: it says it held the start a
        // year before, and the note too. Nothing changes for a reader who
        // asks for two.
        let mut one_lies = late.clone();
        one_lies.timed.push(crate::node_time::tests::timed(&start.hash(), &[(3, held0 - 365 * DAY as i64)]));
        one_lies.timed.push(crate::node_time::tests::timed(&head_about(&seen), &[(3, held0 - 365 * DAY as i64)]));
        assert_eq!(applied(&one_lies), 1);
        // Nor can it bring the end forward by naming a late time for it.
        let mut early = Pieces { timed: Vec::new(), ..pieces.clone() };
        early.timed.push(held_at(&start.hash(), held0));
        early.timed.push(held_at(&head_about(&seen), held0 + 2 * DAY as i64));
        early.timed.push(held_at(&fin, held0 + 5 * DAY as i64));
        early.timed.push(crate::node_time::tests::timed(&fin, &[(3, held0 + 400 * DAY as i64)]));
        assert_eq!(applied(&early), 1, "two nodes held the end on day five");

        // Who joins or leaves later changes nothing about a wait that is
        // over: 2 leaves, and the history still reads as it did.
        change(&mut pieces, teams::Act::Leave, 2, &[2], 2);
        let after = pieces.read(&team, &none).unwrap();
        assert_eq!(after.applied.len(), 3, "{:?}", after.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
    }

    #[test]
    fn a_change_shown_to_the_team_first_is_shown_by_its_proposers_vault_timed_from_when_another_saw_it_and_made_when_due() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group_with(&[1, 2, 3], &[], &|document| {
            document["blocks"][2]["custom"]["objection"] = json!({ "notice_days": 2, "holds_days": 7 });
        });
        pieces.holders = Some(nodes(2));
        let held0 = T0 as i64 - 10 * DAY as i64;
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &none).unwrap().state;
        assert_eq!(state.rules.objection, teams::Objection::Holds { notice_days: 2, holds_days: 7 });
        // 1 proposes to add someone; 2 and the person joining sign. 3 has not.
        let add = teams::Proposal { team: team.clone(), act: teams::Act::Add { member: did(4), kind: teams::Kind::Person, roles: state.members[0].roles.clone(), answers_to: None, answers_to_role: None, until: None, agreement: state.rules.hash.clone() }, by: did(1), at: T0 + 5000, open_until: None, note: None, using: None, rests_on: None };
        let hash = add.hash();
        let signed = |seed: u8| signed_by_all(&state, &add, &[seed], T0 + 6000).remove(0);
        pieces.proposals.push(add.clone());
        pieces.signatures.extend([1, 2, 4].map(|seed| (hash.clone(), signed(seed))));
        let agreed = vec![did(1), did(2), did(4)];
        let now = T0 + 20_000;
        let read = |pieces: &Pieces| pieces.read_timed(&team, &none).unwrap();
        let (record, known) = read(&pieces);
        assert!(record.state.progress(&add.act, &agreed).complete(), "enough have signed");
        // Not shown yet: its proposer's Vault shows it, nobody else's.
        assert_eq!(to_show(&pieces, &record, &[], &did(1), now), vec![add.clone()]);
        assert!(to_show(&pieces, &record, &[], &did(2), now).is_empty());
        assert!(to_show(&pieces, &record, &[hash.clone()], &did(1), now).is_empty(), "not one taken off the list");
        assert_eq!(shown_out(&record.state, &known, &add, &agreed).map(|out| out.state), Some("not_shown"));
        assert!(!needs_time(&record.state, &add, &agreed) && timed_waiting(&pieces, &record, &known, now, 0).is_empty());
        // Signed by every person in the team, nothing holds it.
        assert_eq!(shown_out(&record.state, &known, &add, &[did(1), did(2), did(3), did(4)]), None);

        change(&mut pieces, teams::Act::Open { shows: Box::new(add.clone()) }, 1, &[1], 1);
        let open = pieces.entries[0].clone();
        let (record, known) = read(&pieces);
        assert_eq!(record.state.shown.len(), 1, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        assert!(to_show(&pieces, &record, &[], &did(1), now).is_empty(), "shown once");
        let out = shown_out(&record.state, &known, &add, &agreed).unwrap();
        assert_eq!((out.state, out.days, out.from), ("shown", Some(2), None), "its days have no start yet");
        assert_eq!(times_wanted(&pieces, &record, &known, &did(1), open.placed.at + 1000), vec![open.hash()], "whoever showed it gets its time");

        // The nodes held it. Its proposer's own note gives it no start.
        pieces.timed.push(held_at(&open.hash(), held0));
        let own = note(&pieces, 1, 1, &open.hash());
        pieces.timed.push(held_at(&head_about(&own), held0 + 1000));
        pieces.heads.push(own);
        let (record, known) = read(&pieces);
        assert!(!known.contains_key(&open.hash()) && timed_waiting(&pieces, &record, &known, now, 0).is_empty());
        // 2's Vault saw it: its note gets a time, and the days count from there.
        let seen = note(&pieces, 2, 1, &open.hash());
        pieces.heads.push(seen.clone());
        assert_eq!(times_wanted(&pieces, &record, &known, &did(2), now), vec![head_about(&seen)]);
        pieces.timed.push(held_at(&head_about(&seen), held0 + DAY as i64));
        let (record, known) = read(&pieces);
        let began = (held0 + DAY as i64) as u64;
        assert_eq!(known.get(&open.hash()), Some(&began));
        assert_eq!(shown_out(&record.state, &known, &add, &agreed).unwrap().from, Some(began + 2 * DAY));
        // One person's note is enough: 3's Vault asks for no time of its own.
        let mut more = pieces.clone();
        let third = note(&more, 3, 1, &open.hash());
        more.heads.push(third.clone());
        let (record_more, known_more) = read(&more);
        assert!(!times_wanted(&more, &record_more, &known_more, &did(3), now).contains(&head_about(&third)));

        // Its days are over by this device's clock: its time is looked for, by its proposer's Vault first.
        let about = proposal_about(&hash);
        assert_eq!(timed_waiting(&pieces, &record, &known, now, 0).len(), 1);
        assert_eq!(times_wanted(&pieces, &record, &known, &did(1), now), vec![about.clone()]);
        assert!(!times_wanted(&pieces, &record, &known, &did(2), now).contains(&about));
        assert!(times_wanted(&pieces, &record, &known, &did(2), now + PLACE_BY_ANYONE_AFTER_MS).contains(&about));
        // A piece in 1's name that 1 never signed, dated ahead, keeps nothing from being shown.
        let mut junked = pieces.clone();
        junked.entries.clear();
        junked.proposals.push(teams::Proposal { act: teams::Act::Open { shows: Box::new(add.clone()) }, at: now + 300 * DAY, ..add.clone() });
        junked.proposals.push(teams::Proposal { act: teams::Act::Open { shows: Box::new(add.clone()) }, at: now - 1000, ..add.clone() });
        let (record_junked, _) = read(&junked);
        assert_eq!(to_show(&junked, &record_junked, &[], &did(1), now), vec![add.clone()]);

        // Placed: it stands only with a time from the nodes that is past its days.
        let placed_as = teams::placed_as(&hash, &[1, 2, 4].map(signed));
        let entry = teams::Entry { proposal: add.clone(), signatures: [1, 2, 4].map(signed).to_vec(), previous: record.state.head.clone(), number: record.state.number + 1, placed: sign(1, &teams::place_text(&team, &placed_as, &record.state.head, record.state.number + 1, &did(1), now), now) };
        let applied = |pieces: &Pieces| read(pieces).0.applied.len();
        let mut placed = pieces.clone();
        placed.entries.push(entry.clone());
        assert_eq!(applied(&placed), 1, "with no time it waits");
        let mut early = placed.clone();
        early.timed.push(held_at(&about, held0 + 2 * DAY as i64));
        assert_eq!(applied(&early), 1, "shown for one day only");
        placed.timed.push(held_at(&about, held0 + 4 * DAY as i64));
        let (made, _) = read(&placed);
        assert_eq!(made.applied.len(), 2, "{:?}", made.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        assert!(made.state.person(&did(4)).is_some() && made.state.shown.is_empty());

        // 3 objects: it waits seven days from the same start.
        let mut objected = pieces.clone();
        change(&mut objected, teams::Act::Object { proposal: hash.clone() }, 3, &[3], 3);
        let (record, known) = read(&objected);
        let out = shown_out(&record.state, &known, &add, &agreed).unwrap();
        assert_eq!((out.state, out.days, out.from, out.objections), ("shown", Some(7), Some(began + 7 * DAY), vec![did(3)]), "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        let entry = teams::Entry { previous: record.state.head.clone(), number: record.state.number + 1, placed: sign(1, &teams::place_text(&team, &placed_as, &record.state.head, record.state.number + 1, &did(1), now), now), ..entry };
        let mut held = objected.clone();
        held.entries.push(entry);
        held.timed.push(held_at(&about, held0 + 4 * DAY as i64));
        assert_eq!(applied(&held), 2, "three days shown is not seven");
        // Withdrawn, it is two days again.
        change(&mut objected, teams::Act::Withdraw { proposal: hash.clone() }, 3, &[3], 3);
        let (record, known) = read(&objected);
        assert_eq!(shown_out(&record.state, &known, &add, &agreed).map(|out| (out.days, out.objections.len())), Some((Some(2), 0)));
    }

    #[test]
    fn a_date_has_come_when_enough_nodes_held_the_change_that_says_so_past_it() {
        let (me, dana) = (did(1), did(2));
        let date = 1_830_000_000_000 / DAY_MS * DAY_MS;
        assert_eq!(day_words(date), "December 28, 2027");
        assert_eq!((day_words(0), day_words(951_782_400_000), day_words(1_709_164_800_000)), ("January 1, 1970".into(), "February 29, 2000".into(), "February 29, 2024".into()));
        let setup = Setup { kind: "owner".into(), later: vec![LaterSetup { when: "date".into(), date: Some(date), people: None, what: None, decide: None, ..Default::default() }], ..Setup::equals() };
        let draft = new_team_draft("Acme", &me, std::slice::from_ref(&dana), &setup).unwrap();
        assert!(draft.to_string().contains("From December 28, 2027 (the start of that day, UTC), everyone in the team runs it together."));
        let refused = |date| new_team_draft("Acme", &me, std::slice::from_ref(&dana), &Setup { later: vec![LaterSetup { when: "date".into(), date, people: None, what: None, decide: None, ..Default::default() }], ..setup.clone() }).unwrap_err();
        assert!(refused(None).contains("Pick the day") && refused(Some(date + 5)).contains("Pick the day"));
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        let signed = [(1u8, flowsta_agreements::Act::Made), (1, flowsta_agreements::Act::Sign), (2, flowsta_agreements::Act::Sign)]
            .into_iter()
            .map(|(seed, act)| {
                record(act, seed, &agreement.hash, T0 + 1000)
            })
            .collect();
        let none = flowsta_certificates::NoRecords;
        let mut pieces = Pieces { founding: Some(document), founding_signed: signed, holders: Some(nodes(2)), ..Default::default() };
        let team = pieces.read(&agreement.hash, &none).unwrap().state.team.clone();
        let state = pieces.read(&team, &none).unwrap().state;
        assert!(!state.may_change(&dana));
        let stage = later_out(&state, &dana)[0].id.clone();
        // Anyone in the team says the date has come.
        change(&mut pieces, teams::Act::Happened { event: stage, agreement: state.rules.hash.clone() }, 2, &[2], 2);
        let said = pieces.entries[0].clone();
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert!(record.applied.is_empty() && needs_time(&record.state, &said.proposal, &[]));
        let sa = proposal_about(&said.proposal.hash());
        // Written and signed, it waits for its time: before the date, and
        // until the date is a while past, no time is looked for.
        let mut saying = Pieces { entries: Vec::new(), ..pieces.clone() };
        saying.proposals.push(said.proposal.clone());
        saying.signatures.extend(said.signatures.iter().map(|signature| (said.proposal.hash(), signature.clone())));
        assert!(times_wanted(&saying, &record, &known, &dana, date - 1).is_empty() && times_wanted(&saying, &record, &known, &dana, date + 1000).is_empty());
        assert_eq!(times_wanted(&saying, &record, &known, &dana, date + PLACE_TIMED_AFTER_MS + 1000), vec![sa.clone()]);
        assert_eq!(timing_out(&saying, &record, &known, date + 1000).len(), 1);
        let stage_id = later_out(&state, &dana)[0].id.clone();
        assert_eq!(said_and_waiting(&saying, &team, &stage_id, date + 1000), Some(said.proposal.hash()));
        assert_eq!((said_and_waiting(&saying, &team, &stage_id, date - 1), said_and_waiting(&saying, &team, "another", date + 1000)), (None, None));
        let in_force = |pieces: &Pieces| pieces.read(&team, &none).unwrap().state.may_change(&dana);
        // A Vault says a date has come by itself, a while past it, once.
        {
            let unsaid = Pieces { entries: Vec::new(), ..pieces.clone() };
            let fresh = unsaid.read(&team, &none).unwrap();
            assert_eq!(date_to_say(&unsaid, &fresh, &known, &me, date + PLACE_TIMED_AFTER_MS - 1), None, "not before the date is well past");
            let due = date + PLACE_TIMED_AFTER_MS + 30 * 60 * 1000;
            assert_eq!(date_to_say(&unsaid, &fresh, &known, &me, due), Some(said.proposal.act.clone()).and_then(|act| match act { teams::Act::Happened { event, .. } => Some(event), _ => None }));
            assert_eq!(date_to_say(&unsaid, &fresh, &known, &did(9), due), None, "nobody outside the team says it");
            // What names the stage and could never stand does not keep it from being said.
            let mut junk = unsaid.clone();
            junk.entries.push(teams::Entry { number: 7, ..said.clone() });
            junk.proposals.push(teams::Proposal { by: did(9), ..said.proposal.clone() });
            junk.proposals.push(teams::Proposal { at: said.proposal.at + 1, ..said.proposal.clone() });
            assert!(date_to_say(&junk, &fresh, &known, &me, due).is_some(), "an entry out of place, a stranger's proposal and one nobody signed");
            assert_eq!(date_to_say(&Pieces { holders: None, ..unsaid.clone() }, &fresh, &known, &me, due), None, "with no list of nodes no time can come");
            // Said by this identity under a day ago, whatever became of it:
            // not said again yet. Someone else's saying it stops nobody,
            // and neither does a proposal in this identity's name that it
            // did not sign.
            let again = teams::Proposal { at: due - 1000, ..said.proposal.clone() };
            let mut own = unsaid.clone();
            own.proposals.push(again.clone());
            assert!(date_to_say(&own, &fresh, &known, &dana, due).is_some(), "not signed by them");
            own.signatures.push((again.hash(), sign(2, &teams::sign_text(&team, &again.hash(), &dana, due - 999), due - 999)));
            assert_eq!(date_to_say(&own, &fresh, &known, &dana, due), None);
            assert_eq!(date_to_say(&own, &fresh, &known, &me, due), None, "said by someone in the team within the hour, signed: it is on its way");
            assert!(date_to_say(&own, &fresh, &known, &me, due + 61 * 60 * 1000).is_some(), "an hour on and still not in the history, another Vault says it");
            assert_eq!(date_to_say(&own, &fresh, &known, &dana, due + 61 * 60 * 1000), None, "its own Vault, once a day");
            assert!(date_to_say(&own, &fresh, &known, &dana, due + DAY_MS).is_some(), "a day on");
        }
        // Any number of proofs that say nothing shuts no real one out, and
        // what is passed on is one proof for each end of each node's words.
        {
            let junk = crate::node_time::Timed { held: Vec::new(), ..held_at(&sa, date as i64) };
            let mut flooded = pieces.clone();
            flooded.timed.extend((0..3000).map(|n| crate::node_time::Timed { about: if n % 2 == 0 { sa.clone() } else { format!("{n}") }, ..junk.clone() }));
            flooded.timed.push(held_at(&sa, (date + 60_000) as i64));
            flooded.timed.push(held_at(&sa, (date + 120_000) as i64));
            flooded.timed.push(held_at(&sa, (date + 90_000) as i64));
            assert!(in_force(&flooded));
            let hash = sa.clone();
            assert_eq!(flooded.telling(&|about| about == hash).len(), 2);
            assert_eq!(flooded.words(flooded.holders.as_ref().unwrap())[&hash].len(), 4);
        }
        // Held by two nodes the day before: the date has not come.
        let mut early = pieces.clone();
        early.timed.push(held_at(&sa, (date - DAY_MS) as i64));
        assert!(!in_force(&early));
        // One node naming a time past the date does not bring it.
        early.timed.push(crate::node_time::tests::timed(&sa, &[(3, (date + 400 * DAY_MS) as i64)]));
        assert!(!in_force(&early));
        // Two nodes past the date: it is in force.
        pieces.timed.push(crate::node_time::tests::timed(&sa, &[(1, date as i64 + 5), (2, (date + DAY_MS) as i64)]));
        assert!(in_force(&pieces));
    }

    #[test]
    fn in_a_team_of_only_the_two_concerned_the_wait_counts_from_when_the_owners_own_vault_saw_it() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group(&[1, 3]);
        pieces.holders = Some(nodes(2));
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        change(&mut pieces, teams::Act::ReplaceStart { who: did(3), takes: None, agreement: String::new() }, 1, &[1], 1);
        let start = pieces.entries[0].clone();
        change(&mut pieces, teams::Act::ReplaceFinish { start: start.proposal.hash() }, 1, &[1], 1);
        let finish = pieces.entries[1].clone();
        pieces.timed.push(held_at(&start.hash(), HELD));
        let fin = proposal_about(&finish.proposal.hash());
        // The nodes held the end long after, but the owner's own Vault has
        // not seen the start: the wait has not begun. The note of whoever
        // began it does not count.
        let own = note(&pieces, 1, 1, &start.hash());
        pieces.timed.push(held_at(&head_about(&own), HELD + 1000));
        pieces.heads.push(own);
        let mut unseen = pieces.clone();
        unseen.timed.push(held_at(&fin, HELD + 40 * DAY as i64));
        assert_eq!(unseen.read(&team, &none).unwrap().applied.len(), 1, "the owner has not seen it");
        // The owner's Vault sees it: its note follows the start, and it
        // gets a time for that note.
        let seen = note(&pieces, 3, 1, &start.hash());
        pieces.heads.push(seen.clone());
        let (record, known) = pieces.read_timed(&team, &none).unwrap();
        assert_eq!(times_wanted(&pieces, &record, &known, &did(3), HELD as u64), vec![head_about(&seen)]);
        pieces.timed.push(held_at(&head_about(&seen), HELD + DAY as i64));
        let mut early = pieces.clone();
        early.timed.push(held_at(&fin, HELD + 30 * DAY as i64));
        assert_eq!(early.read(&team, &none).unwrap().applied.len(), 1, "the wait counts from when the owner's Vault had seen it");
        pieces.timed.push(held_at(&fin, HELD + 32 * DAY as i64));
        let record = pieces.read(&team, &none).unwrap();
        assert_eq!(record.applied.len(), 2, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());

        // Of the signatures on a waiting change, only those that hold and
        // are not dated ahead go into the history with it, one a signer.
        {
            let hash = start.proposal.hash();
            let at = start.proposal.at + 1;
            let good = sign(1, &teams::sign_text(&team, &hash, &did(1), at), at);
            let mut wrong = good.clone();
            wrong.at += 1;
            let ahead = sign(3, &teams::sign_text(&team, &hash, &did(3), at + 400 * DAY), at + 400 * DAY);
            let other = sign(3, &teams::sign_text(&team, &"ab".repeat(32), &did(3), at), at);
            let before = sign(3, &teams::sign_text(&team, &hash, &did(3), 5), 5);
            assert_eq!(signatures_to_place(&pieces.read(&team, &none).unwrap().state, &start.proposal, vec![wrong, ahead, other, before, good.clone(), good.clone()], at + 1000), vec![good]);
        }
        // The owner cancels, and a change the other person placed beside
        // it and vouched for goes first: the owner's Vault cancels again.
        let mut began = group(&[1, 3]);
        change(&mut began, teams::Act::ReplaceStart { who: did(3), takes: None, agreement: String::new() }, 1, &[1], 1);
        assert_eq!(cancel_again(&began, &began.read(&team, &none).unwrap(), &did(3)), None);
        // A cancel in the owner's name that nobody signed is not one of theirs.
        let mut forged = began.clone();
        change(&mut forged, teams::Act::ReplaceCancel { start: start.proposal.hash() }, 3, &[], 1);
        let record = forged.read(&team, &none).unwrap();
        assert_eq!((record.set_aside.len(), record.state.replacing.len()), (1, 1));
        assert_eq!(cancel_again(&forged, &record, &did(3)), None);
        let (mut cancelled, mut beside) = (began.clone(), began.clone());
        change(&mut cancelled, teams::Act::ReplaceCancel { start: start.proposal.hash() }, 3, &[3], 3);
        change(&mut beside, teams::Act::TakeBack { proposal: "ab".repeat(32) }, 1, &[1], 1);
        let other = beside.entries[1].clone();
        beside.entries.push(cancelled.entries[1].clone());
        beside.heads.push(note(&beside, 1, 2, &other.hash()));
        let record = beside.read(&team, &none).unwrap();
        assert_eq!((record.applied.len(), record.set_aside.len(), record.state.replacing.len()), (2, 1, 1));
        assert_eq!(cancel_again(&beside, &record, &did(3)), Some(start.proposal.hash()));
        assert_eq!(cancel_again(&beside, &record, &did(1)), None, "only the owner it is about");
        let mut on_its_way = beside.clone();
        on_its_way.proposals.push(teams::Proposal { at: 5, ..cancelled.entries[1].proposal.clone() });
        assert_eq!(cancel_again(&on_its_way, &record, &did(3)), None, "not while one waits to be placed");
        // Made again at the new point, it stands, and is not made a third time.
        change(&mut beside, teams::Act::ReplaceCancel { start: start.proposal.hash() }, 3, &[3], 3);
        let record = beside.read(&team, &none).unwrap();
        assert!(record.state.replacing.is_empty() && cancel_again(&beside, &record, &did(3)).is_none());
    }

    #[test]
    fn a_value_used_twice_is_said_by_the_names_that_have_it() {
        let here = |name: &str| (None, name.to_string());
        assert!(same_value_line(&[here("billing_dev")]).starts_with("billing_dev has this same value, so whoever gets one of them has both. "));
        assert!(same_value_line(&[here("billing_dev"), here("deploy_key"), (Some("Tool Co".into()), "token".into())]).starts_with("billing_dev, deploy_key and token in \u{201c}Tool Co\u{201d} have this same value, so whoever gets one of them has them all. "));
    }

    #[test]
    fn a_teams_secret_is_sealed_to_those_who_may_use_it_handed_on_and_never_in_the_clear() {
        use crate::team_secrets as ts;
        let powers = [(ts::use_power("deploy_key"), "Use the secret deploy_key in a program".to_string()), (ts::set_power("deploy_key"), "Set the secret deploy_key".to_string())];
        let mut pieces = group_with(&[1, 2, 3], &powers, &|_| {});
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &flowsta_certificates::NoRecords).expect("the team reads").state;
        let (now, none) = (T0 + 50_000, flowsta_certificates::NoRecords);
        let mut everyone = vec![did(1), did(2), did(3)];
        everyone.sort();
        assert_eq!(ts::holders(&state, "deploy_key", now), everyone);
        assert!(ts::holders(&state, "other", now).is_empty());
        // Someone who came in through the team's link holds no secret,
        // whatever the role they joined with names, and nothing in an app.
        {
            let mut open = state.clone();
            open.members.iter_mut().find(|member| member.did == did(3)).unwrap().kind = teams::Kind::ByLink;
            let mut two = vec![did(1), did(2)];
            two.sort();
            assert_eq!(ts::holders(&open, "deploy_key", now), two);
            assert!(!ts::may(&open, &did(3), &ts::use_power("deploy_key"), now) && !ts::holds(&open, &did(3), &ts::set_power("deploy_key")));
            assert!(ts::may(&open, &did(2), &ts::use_power("deploy_key"), now) && ts::holds(&open, &did(2), &ts::set_power("deploy_key")));
            // A joining is seen to by one person's Vault, the same for
            // every reader, and by anyone's two minutes on; never by the
            // Vault of someone who joined through a link.
            let joining = teams::Proposal { team: team.clone(), act: teams::Act::Join { key: "00".repeat(32), signed: "00".repeat(64), agreement: open.rules.hash.clone() }, by: did(9), at: now, open_until: Some(now + 1000), note: None, using: None, rests_on: None };
            let first: Vec<u8> = [1u8, 2, 3].into_iter().filter(|seed| joining_is_mine(&open, &joining, &did(*seed), now)).collect();
            assert!(first.len() == 1 && first[0] != 3, "{first:?}");
            assert!([1u8, 2].iter().all(|seed| joining_is_mine(&open, &joining, &did(*seed), now + JOIN_BY_ANYONE_AFTER_MS + 1)));
        }
        assert!(ts::name_ok("deploy_key") && !ts::name_ok("Deploy") && !ts::name_ok("") && !ts::name_ok("a:b") && !ts::name_ok(&"a".repeat(41)));

        // Set by 1 and sealed to 1 and 2 (as if 3 were given the power afterwards).
        let value = b"s3cret-value-0123456789";
        let piece = ts::make(&team, "deploy_key", Some(value), &[did(1), did(2)], now, |text| Ok(sign(1, text, now))).unwrap();
        let written = piece.to_string();
        assert!(!written.contains("s3cret-value") && !written.contains(&B64.encode(value)), "the piece every member holds says nothing of the value");
        let read = ts::read(&state, std::slice::from_ref(&piece), &[], now, &none);
        assert_eq!((read.len(), read[0].name.as_str(), read[0].set_by.clone(), read[0].version), (1, "deploy_key", did(1), now));
        assert_eq!(read[0].open(&did(2), &[2; 32]).map(|opened| opened.value.clone()), Some(value.to_vec()));
        assert!(read[0].open(&did(3), &[3; 32]).is_none() && read[0].open(&did(2), &[3; 32]).is_none());
        // For a list: held or not, the same answer asked twice (the second time without opening it).
        assert!(read[0].held(&did(2), &[2; 32]) && read[0].held(&did(2), &[2; 32]));
        assert!(!read[0].held(&did(3), &[3; 32]) && !read[0].held(&did(3), &[3; 32]));
        assert_eq!(ts::standing(&state, &read[0], now), (vec![did(3)], Vec::new()));
        let shown = secrets_of(&did(3), &state, &Pieces { secrets: vec![piece.clone()], ..pieces.clone() }, Some(&[3; 32]), now);
        assert_eq!((shown.len(), shown[0].set, shown[0].here, shown[0].i_can_use, shown[0].waiting.clone(), shown[0].who.as_str()), (1, true, false, true, vec![did(3)], "everyone"), "in a group everyone runs the team");
        assert_eq!(secrets_of(&did(3), &state, &pieces, None, now).iter().map(|one| (one.name.as_str(), one.set)).collect::<Vec<_>>(), [("deploy_key", false)], "named in the agreement, not set yet");

        // 2, who opened it, hands it on to 3.
        let opened = read[0].open(&did(2), &[2; 32]).unwrap();
        let shared = ts::share(&read[0], &opened, &did(3), &did(2), now + 5, |text| Ok(sign(2, text, now + 5))).unwrap();
        let with = ts::read(&state, std::slice::from_ref(&piece), std::slice::from_ref(&shared), now + 10, &none);
        assert_eq!(with[0].open(&did(3), &[3; 32]).map(|opened| opened.value.clone()), Some(value.to_vec()));
        assert_eq!(ts::standing(&state, &with[0], now + 10), (Vec::new(), Vec::new()));
        // A hand-on from someone outside the team is not taken; one that holds another value does not open.
        let outside = ts::share(&read[0], &opened, &did(3), &did(9), now + 5, |text| Ok(sign(9, text, now + 5))).unwrap();
        assert!(ts::read(&state, std::slice::from_ref(&piece), &[outside], now + 10, &none)[0].open(&did(3), &[3; 32]).is_none());
        let wrong = ts::share(&read[0], &ts::Opened { salt: [7; 32], value: b"something else".to_vec() }, &did(3), &did(2), now + 5, |text| Ok(sign(2, text, now + 5))).unwrap();
        assert!(ts::read(&state, std::slice::from_ref(&piece), &[wrong], now + 10, &none)[0].open(&did(3), &[3; 32]).is_none());

        // The same value under another name is found by whoever can open it, and by nobody else.
        let holding = Pieces { secrets: vec![piece.clone()], ..pieces.clone() };
        assert_eq!(secrets_with(&did(2), &[2; 32], &state, &holding, b"s3cret-value-0123456789\r\n", now), [("deploy_key".to_string(), false)], "a file ends its line");
        assert_eq!(secrets_with(&did(2), &[2; 32], &state, &holding, value, now), [("deploy_key".to_string(), true)]);
        assert!(secrets_with(&did(2), &[2; 32], &state, &holding, b"s3cret-value-012345678", now).is_empty());
        assert!(secrets_with(&did(3), &[3; 32], &state, &holding, value, now).is_empty());
        // A year on it is old, for someone who can set it, and not before.
        let year = now + 365 * 24 * 60 * 60 * 1000;
        assert!(old_secrets(&did(1), &state, &holding, year - 1).is_empty());
        assert_eq!(old_secrets(&did(1), &state, &holding, year), [OldSecret { name: "deploy_key".into(), since: now }]);
        assert!(old_secrets(&did(9), &state, &holding, year).is_empty());
        // As many months as the team says, and never where it says none.
        let mut says = state.clone();
        says.rules.lengths.set("secret_change_months", Some(3));
        let quarter = now + ts::old_after_ms(3).unwrap();
        assert!(quarter < year && old_secrets(&did(1), &says, &holding, quarter - 1).is_empty());
        assert_eq!(old_secrets(&did(1), &says, &holding, quarter).len(), 1);
        says.rules.lengths.set("secret_change_months", Some(0));
        assert!(old_secrets(&did(1), &says, &holding, year * 3).is_empty());

        // The later writing stands; one by someone outside, or changed after signing, does not count.
        let later = ts::make(&team, "deploy_key", Some(b"second-value"), &everyone, now + 100, |text| Ok(sign(2, text, now + 100))).unwrap();
        let by_stranger = ts::make(&team, "deploy_key", Some(b"planted"), &[did(9), did(1)], now + 200, |text| Ok(sign(9, text, now + 200))).unwrap();
        let mut changed = later.clone();
        changed["boxes"].as_array_mut().unwrap().pop();
        changed["version"] = json!(now + 300);
        let all = [piece.clone(), later.clone(), by_stranger, changed];
        let stands = ts::read(&state, &all, std::slice::from_ref(&shared), now + 400, &none);
        assert_eq!((stands.len(), stands[0].version, stands[0].set_by.clone()), (1, now + 100, did(2)));
        assert_eq!(stands[0].open(&did(3), &[3; 32]).map(|opened| opened.value.clone()), Some(b"second-value".to_vec()), "and an earlier hand-on is not of this writing");
        assert!(ts::make(&team, "deploy_key", Some(b""), &everyone, now, |text| Ok(sign(1, text, now))).is_err());
        assert!(ts::make(&team, "Deploy Key", Some(b"x"), &everyone, now, |text| Ok(sign(1, text, now))).is_err());

        // 3 is removed: what 3 was given is 3's still, and the secret says so.
        change(&mut pieces, teams::Act::Remove { member: did(3) }, 1, &[1, 2], 2);
        let after = pieces.read(&team, &none).unwrap().state;
        assert_eq!(ts::standing(&after, &stands[0], now + 400).1, vec![did(3)]);
        assert!(!ts::may(&after, &did(3), &ts::use_power("deploy_key"), now + 400));
        // Taken away by someone who may set it: the name stays in the agreement, with no value.
        let removed = ts::make(&team, "deploy_key", None, &[], now + 500, |text| Ok(sign(1, text, now + 500))).unwrap();
        assert!(ts::read(&after, &[later.clone(), removed], &[], now + 600, &none).is_empty());

        // A use on record: who, when and the command; signed, so nobody writes one for another.
        let used = ts::used(&stands[0], "./deploy.sh --prod", &did(2), now + 700, |text| Ok(sign(2, text, now + 700))).unwrap();
        assert!(!used.to_string().contains("second-value"));
        let mut forged = used.clone();
        forged["command"] = json!("something else");
        // The same use said to be at another time is not 2's word.
        let mut moved = used.clone();
        moved["signed"]["at"] = json!(now + 900);
        assert!(ts::used(&stands[0], &"x".repeat(ts::COMMAND_MAX + 1), &did(2), now, |text| Ok(sign(2, text, now))).is_err());
        assert_eq!(ts::read_used(&after, &[used.clone(), forged, moved, used], now + 1000, &none), [ts::Used { name: "deploy_key".into(), by: did(2), at: now + 700, command: "./deploy.sh --prod".into() }]);

        // What a program printed comes back with the value blanked, as it is and as base64.
        let printed = [b"token=".as_slice(), b"second-value", b" b64=", B64.encode(b"second-value").as_bytes(), b" done"].concat();
        assert_eq!(ts::blank(&printed, b"second-value"), b"token=[secret] b64=[secret] done");
        assert_eq!(ts::blank(b"abc", b"x"), b"abc", "a value too short to tell from text is not hunted for");

        // The pieces go into a home and come out, and an older Vault skips what it does not know.
        let current = Secrets::derived(&[9; 32], &team, 1, "");
        for kind in [Piece::Secret(later.clone()), Piece::SecretShared(shared.clone()), Piece::SecretUsed(json!({ "x": 1 }))] {
            let (cipher, nonce) = kind.seal(&current).unwrap();
            assert_eq!(Piece::open(&cipher, &nonce, &current), Some(kind));
        }
        let gathered = Pieces::gather([Piece::Secret(later.clone()), Piece::Secret(later), Piece::SecretShared(shared)]);
        assert_eq!((gathered.secrets.len(), gathered.secrets_shared.len(), gathered.secrets_used.len()), (1, 1, 0));
        // No registered app can take the id a team's secrets go by.
        assert_eq!(declared(&json!({ "format": APP_DECLARES, "app": "secrets", "powers": [{ "power": "app:secrets:deploy_key:use", "says": "Use it", "suggest": "everyone" }] })), None);
    }

    #[test]
    fn how_a_team_works_lists_each_tool_its_parts_in_words_and_who_can_pause_it() {
        const STAGING: &str = "app:your-own-ai:gcloud:deploy_staging";
        const PROD: &str = "app:your-own-ai:gcloud:deploy_prod";
        const PIN: &str = "app:notes:pin";
        let powers = [(PROD.to_string(), "Deploy to production".to_string()), (STAGING.to_string(), "Deploy to staging".to_string()), (PIN.to_string(), "Pin a note".to_string())];
        // Production takes a yes from two members each time and waits a day; the tool has its own answer for who may pause it.
        let pieces = group_with(&[1, 2, 3], &powers, &|document| {
            let custom = &mut document["blocks"][2]["custom"];
            custom["how"] = json!({ "member": { PROD: { "ask": "everyone", "yes_from": ["member"], "needed": 2, "those_who_answer": "may_not", "waits_hours": 24, "standing_yes": { "up_to_hours": 8 }, "emergency": "no" } } });
            custom["pause"]["for"] = json!({ "app:your-own-ai:gcloud": { "roles": [], "people": [did(2)] } });
            custom["limits"] = json!({ "member": { STAGING: { "projects": ["acme-staging"] } } });
        });
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let state = pieces.read(&team, &flowsta_certificates::NoRecords).expect("the team reads").state;
        let seen = works(&state, &did(3));

        assert_eq!(seen.tools.iter().map(|tool| (tool.tool.as_str(), tool.app.as_str(), tool.parts.len())).collect::<Vec<_>>(), [("app:notes:pin", "notes", 1), ("app:your-own-ai:gcloud", "your-own-ai", 2)]);
        let (pin, gcloud) = (&seen.tools[0], &seen.tools[1]);
        // A plain power: every member acts, and every person can pause it.
        assert_eq!((pin.parts[0].says.as_str(), pin.parts[0].held[0].how, pin.parts[0].held[0].ask.as_ref()), ("Pin a note", "do", None));
        assert_eq!(pin.parts[0].held[0].holders, [did(1), did(2), did(3)]);
        assert_eq!((pin.pause.as_ref().map(|who| who.every_person), pin.i_can_pause, pin.can_pause.len()), (Some(true), true, 3));
        // The tool: its parts in the agreement's words, how each is held, and the limits as signed.
        let (prod, staging) = (&gcloud.parts[0], &gcloud.parts[1]);
        assert_eq!((prod.power.as_str(), prod.says.as_str(), prod.held[0].how), (PROD, "Deploy to production", "ask"));
        assert_eq!(prod.held[0].ask, Some(AskOut { everyone: true, yes_from: vec!["member".into()], needed: Some(2), share: None, those_who_answer: "may_not", waits_hours: 24, standing_yes_hours: Some(8), emergency: false }));
        assert_eq!((staging.says.as_str(), staging.held[0].how, staging.held[0].limits.clone()), ("Deploy to staging", "do", Some(json!({ "projects": ["acme-staging"] }))));
        // What a connected app is told of the team: its own tools only, the person's roles, what they may do and how. Nobody else.
        let people = standing_in(&state, &did(3), 0).0;
        let (roles, can, paused) = app_team(&did(3), &people, &seen, "your-own-ai").expect("the team uses the app");
        assert_eq!((roles, paused), (vec!["member".to_string()], Vec::<String>::new()));
        assert_eq!(can.iter().map(|one| (one.power.as_str(), one.says.as_str(), one.how)).collect::<Vec<_>>(), [(PROD, "Deploy to production", "ask"), (STAGING, "Deploy to staging", "do")]);
        assert_eq!(app_team(&did(3), &people, &seen, "notes").map(|(_, can, _)| can.len()), Some(1));
        assert_eq!(app_team(&did(3), &people, &seen, "polls"), None, "an app the agreement does not name is told of no team");
        assert_eq!(app_team(&did(9), &people, &seen, "notes").map(|(roles, can, _)| (roles.len(), can.len())), Some((0, 0)));
        // What the app is told of others it met in the team's space: only those it names, a power held by asking left out, and nothing for a stranger or a computer that keeps copies.
        let (paused, asked) = members_in(&state, &did(3), "your-own-ai", &[did(2), did(9)], 0).expect("the team uses the app");
        assert!(paused.is_empty());
        assert_eq!(asked, [AppMember { did: did(2), kind: Some("person"), can: vec![STAGING.to_string()] }, AppMember { did: did(9), kind: None, can: Vec::new() }]);
        assert_eq!(members_in(&state, &did(3), "notes", &[did(1)], 0).map(|(_, asked)| asked[0].can.clone()), Some(vec![PIN.to_string()]), "another app's powers are never among them");
        assert_eq!(members_in(&state, &did(3), "polls", &[did(2)], 0), None, "an app the agreement does not name is told of nobody");
        assert_eq!(members_in(&state, &did(9), "your-own-ai", &[did(2)], 0), None, "someone not in the team is told of nobody");
        // Who may pause it is the tool's own answer; whoever can say yes to an ask on it can pause it too.
        assert_eq!(gcloud.pause, Some(WhoOut { every_person: false, roles: Vec::new(), people: vec![did(2)] }));
        assert!(gcloud.can_pause.contains(&did(2)) && gcloud.i_can_pause, "{:?}", gcloud.can_pause);
        assert_eq!((gcloud.paused_by.clone(), seen.ais.len(), seen.pause_ais.every_person), (None, 0, true));

        // What the reader may do, and the roles they may invite to.
        let (people, i_may, can_invite_as) = standing_in(&state, &did(3), T0 + 5000);
        assert_eq!(people, [1u8, 2, 3].map(|seed| MemberOut { did: did(seed), ai: false, keeper: false, added_by: None, roles: vec!["member".into()], away: false, by_link: false, until: None, kept: false, suspended: false }));
        assert!(i_may.contains(&"add_member") && i_may.contains(&"remove_member"), "{i_may:?}");
        assert_eq!(can_invite_as, ["member"]);
        assert_eq!(keeping(&state.rules), KeepingOut { added: "team_keeps_and_copy", received: "keep", removed: ("team_keeps_and_copy", "keep"), when_ended: "keep", keep_days: None });
        assert_eq!(standing_in(&state, &did(9), T0 + 5000), (people, Vec::new(), Vec::new()), "someone outside may do nothing");

        // Paused by one of them: the page reads who paused it.
        let mut pieces = pieces;
        change(&mut pieces, teams::Act::PauseTool { tool: "app:your-own-ai:gcloud".into() }, 2, &[2], 2);
        let record = pieces.read(&team, &flowsta_certificates::NoRecords).unwrap();
        assert_eq!(record.applied.len(), 1, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        // A renewal runs on from the end date shown, or from now once that has passed.
        const DAY: u64 = 24 * 60 * 60 * 1000;
        assert_eq!(renew_change(&did(9), Some(T0 + DAY), 90, T0), json!({ "act": "renew_ai", "ai": did(9), "until": T0 + 91 * DAY }));
        assert_eq!(renew_change(&did(9), Some(T0 - DAY), 90, T0)["until"], json!(T0 + 90 * DAY));
        assert_eq!(renew_change(&did(9), None, 30, T0)["until"], json!(T0 + 30 * DAY));
        // The record of changes: what was done, by whom, to what.
        let history = history_out(&record, None);
        assert_eq!(history.len(), 1);
        assert_eq!((history[0].number, history[0].act, history[0].by.clone(), history[0].tool.as_deref(), history[0].signed_by.clone()), (1, "pause_tool", did(2), Some("app:your-own-ai:gcloud"), vec![did(2)]));
        // A group's members may not give roles: the agreement gives them no such power.
        assert!(can_give(&record.state, &did(3), T0 + 5000).is_empty());
        let paused = works(&record.state, &did(3));
        assert_eq!((paused.tools[1].paused_by.clone(), paused.tools[0].paused_by.clone()), (Some(did(2)), None));
    }

    #[test]
    fn a_team_can_say_at_its_start_what_changes_later() {
        let (me, dana, erin) = (did(1), did(2), did(3));
        let people = [dana.clone()];
        let founded = |setup: &Setup| {
            let draft = new_team_draft("Acme", &me, &people, setup).unwrap();
            let (document, _) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
            let (rules, _) = teams::rules(&document).expect("a team's agreement");
            (document, rules)
        };
        // Once the team has three people, everyone runs it.
        let by_size = Setup { kind: "owner".into(), later: vec![LaterSetup { when: "people".into(), date: None, people: Some(3), what: None, decide: None, ..Default::default() }], ..Setup::equals() };
        let (document, rules) = founded(&by_size);
        let written = later_written(&rules);
        assert_eq!(written.len(), 1);
        assert_eq!((written[0].when, written[0].people, written[0].state, written[0].says.as_str()), ("people", Some(3), "to_come", "Once the team has 3 people, everyone in the team runs it together."));
        let text = document["blocks"].as_array().unwrap().iter().filter_map(|block| block["text"].as_str()).collect::<Vec<_>>().join(" ");
        assert!(text.contains("Once the team has 3 people, everyone in the team runs it together. What holds from then on is written out in this agreement, and nobody signs again for it."), "{text}");
        let then = &rules.later[0].then;
        assert!(then.may("member").contains(&teams::May::ChangeAgreement) && then.may("owner").contains(&teams::May::ChangeAgreement));
        assert_eq!(then.if_someone_cannot_act, teams::IfSomeoneCannotAct::TheOthers { days: 30 }, "nobody is named to take over once everyone is an owner");
        assert!(matches!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::Named { .. }));
        assert_eq!(super::written(&document).unwrap().later, written, "the reading page shows the same");

        // Once every owner confirms something, in the person's own words.
        let confirmed = Setup { kind: "owners".into(), owners: vec![dana.clone()], later: vec![LaterSetup { when: "confirmed".into(), date: None, people: None, what: Some(" the cooperative is registered. ".into()), decide: None, ..Default::default() }], ..Setup::equals() };
        let (_, rules) = founded(&confirmed);
        let written = later_written(&rules);
        assert_eq!((written[0].when, written[0].needed, written[0].says.as_str()), ("confirmed", None, "Once every holder of the role owner confirms that the cooperative is registered, everyone in the team runs it together."));
        assert_eq!(written[0].by, Some(WhoOut { every_person: false, roles: vec!["owner".into()], people: vec![] }));

        // From then on a share of the team can change the agreement, where the person chose one.
        let shared = Setup { kind: "owner".into(), later: vec![LaterSetup { when: "people".into(), date: None, people: Some(3), what: None, decide: Some("two_thirds".into()), ..Default::default() }], ..Setup::equals() };
        let (document, rules) = founded(&shared);
        assert_eq!(format!("{:?}", (rules.needed(teams::May::ChangeAgreement), rules.later[0].then.needed(teams::May::ChangeAgreement), rules.later[0].then.needed(teams::May::EndTeam))), "(Some(All), Some(Share(TwoThirds)), Some(Share(TwoThirds)))");
        let text = document["blocks"][2]["custom"]["later"][0]["blocks"][1]["text"].as_str().unwrap();
        assert!(text.contains("or ending the team, takes two thirds of the people in the team, counted as they are that day."), "{text}");

        // What cannot be written is refused with what to say.
        let refused = |later: LaterSetup| new_team_draft("Acme", &me, &[dana.clone(), erin.clone()], &Setup { kind: "owner".into(), later: vec![later], ..Setup::equals() }).unwrap_err();
        assert!(refused(LaterSetup { when: "people".into(), date: None, people: Some(3), what: None, decide: None, ..Default::default() }).contains("more than it has now"));
        assert!(refused(LaterSetup { when: "people".into(), date: None, people: None, what: None, decide: None, ..Default::default() }).contains("more than it has now"));
        assert!(refused(LaterSetup { when: "confirmed".into(), date: None, people: None, what: Some("  ".into()), decide: None, ..Default::default() }).contains("Say in a few words"));
        assert!(refused(LaterSetup { when: "confirmed".into(), date: None, people: None, what: Some("x".repeat(MAX_WHAT + 1)), decide: None, ..Default::default() }).contains("Say in a few words"));
        assert!(refused(LaterSetup { when: "tuesday".into(), date: None, people: None, what: None, decide: None, ..Default::default() }).contains("Say what brings the change"));
        assert!(refused(LaterSetup { when: "people".into(), date: None, people: Some(4), what: None, decide: Some("most".into()), ..Default::default() }).contains("everyone, or a share of the team"));
        // The longest thing confirmed, with the longest role name, still fits the agreement's line.
        let long = Setup { kind: "owner".into(), owner_name: Some("o".repeat(32)), later: vec![LaterSetup { when: "confirmed".into(), date: None, people: None, what: Some("x".repeat(MAX_WHAT)), decide: None, ..Default::default() }], ..Setup::equals() };
        founded(&long);
    }

    #[test]
    fn a_stage_reads_as_to_come_then_in_force_and_the_history_says_what_it_brought() {
        let (me, dana, erin) = (did(1), did(2), did(3));
        let setup = Setup { kind: "owners".into(), owners: vec![dana.clone()], later: vec![LaterSetup { when: "confirmed".into(), date: None, people: None, what: Some("the cooperative is registered".into()), decide: None, ..Default::default() }], ..Setup::equals() };
        let draft = new_team_draft("Acme", &me, &[dana.clone(), erin.clone()], &setup).unwrap();
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        let record = |seed: u8, act: flowsta_agreements::Act| {
            record(act, seed, &agreement.hash, T0 + 1000)
        };
        let signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign), record(2, flowsta_agreements::Act::Sign), record(3, flowsta_agreements::Act::Sign)];
        let none = flowsta_certificates::NoRecords;
        let state = teams::found(&document, &signed, &none).expect("the team is founded");
        // To come: the two owners can confirm it, the member cannot.
        let mine = later_out(&state, &me);
        assert_eq!((mine.len(), mine[0].state, mine[0].can_confirm.clone(), mine[0].i_can_confirm), (1, "to_come", vec![me.clone(), dana.clone()], true));
        assert!(!later_out(&state, &erin)[0].i_can_confirm && !state.may_change(&erin));
        assert!(not_theirs_to_say(&state, &mine[0].id, &erin).is_some() && not_theirs_to_say(&state, &mine[0].id, &dana).is_none());

        // Both owners confirm it.
        let team = state.team.clone();
        let at = T0 + 10_000;
        let proposal = teams::Proposal { team: team.clone(), act: teams::Act::Happened { event: mine[0].id.clone(), agreement: state.rules.hash.clone() }, by: me.clone(), at, open_until: None, note: None, using: None, rests_on: None };
        let hash = proposal.hash();
        // One of two: the page says how it stands.
        assert_eq!((state.progress(&proposal.act, &[me.clone()]).have, state.progress(&proposal.act, &[me.clone()]).needed), (1, 2));
        let signatures = signed_by_all(&state, &proposal, &[1, 2], at + 1);
        let placed = sign(1, &teams::place_text(&team, &teams::placed_as(&hash, &signatures), &state.head, 1, &me, at + 2), at + 2);
        let entry = teams::Entry { proposal, signatures, previous: state.head.clone(), number: 1, placed };
        let read = teams::read(&document, &signed, &[entry], &[], &none, &|_| None).expect("the history reads");
        assert_eq!(read.applied.len(), 1, "{:?}", read.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        let after = later_out(&read.state, &erin);
        assert_eq!((after[0].state, after[0].can_confirm.len(), after[0].i_can_confirm), ("in_force", 0, false));
        assert!(read.state.may_change(&erin), "everyone runs it now");
        let history = history_out(&read, None);
        assert_eq!((history[0].act, history[0].brought.as_deref()), ("happened", Some("Once every holder of the role owner confirms that the cooperative is registered, everyone in the team runs it together.")));
        // Someone else is told of it once; whoever brought it about is not, nor is a Vault reading the team for the first time.
        assert!(stage_came(&read, &did(9), Some(0)) && !stage_came(&read, &did(9), Some(1)) && !stage_came(&read, &did(9), None));
        assert!(!stage_came(&read, &read.applied[0].entry.proposal.by, Some(0)));
    }

    #[test]
    fn a_club_gives_the_page_its_committees_day_and_where_another_look_stands() {
        let (_, _, club) = founded_from(template_draft("Riverside Club", &did(1), "club").unwrap(), &[]);
        // The committee's year: one role, until the end of a day still to come.
        let held = held_until(&club.rules);
        assert_eq!(held.iter().map(|held| held.role.as_str()).collect::<Vec<_>>(), ["committee"]);
        assert!(held[0].until % teams::DAY_MS == 0 && held[0].until > crate::agreements::now_ms() + 364 * teams::DAY_MS);
        // No rule holds until a day, and nobody has asked for another look: one person, it takes one.
        assert!(ends_out(&club.rules).is_empty());
        let look = look_out(&club, &did(1)).expect("a club takes asks for another look");
        assert_eq!((look.asked.len(), look.needed, look.of, look.marked, look.i_may_ask, look.i_may_answer), (0, 1, 1, false, true, true));
        // Someone who is not in the club may neither ask nor answer.
        assert!(look_out(&club, &did(9)).is_some_and(|look| !look.i_may_ask && !look.i_may_answer));
        // A team started simple says nothing of either.
        let (_, _, simple) = founded_from(template_draft("Garden", &did(1), "simple").unwrap(), &[]);
        assert!(held_until(&simple.rules).is_empty() && ends_out(&simple.rules).is_empty() && look_out(&simple, &did(1)).is_none());
    }

    #[test]
    fn a_role_nobody_holds_is_one_somebody_there_could_give() {
        let (_, _, simple) = founded_from(template_draft("Garden", &did(1), "simple").unwrap(), &[]);
        assert_eq!(out_of_hands(&simple, &simple.rules), None);
        // A clerk who signs for the team, as whoever runs it does too.
        let mut new = simple.rules.clone();
        new.roles.push(("clerk".into(), vec![teams::May::Read, teams::May::Contribute, teams::May::Sign]));
        assert_eq!(out_of_hands(&simple, &new), None);
        // Only the clerk signs: nobody could make anyone the first.
        for (role, may) in &mut new.roles {
            if role != "clerk" {
                may.retain(|power| *power != teams::May::Sign);
            }
        }
        assert_eq!(out_of_hands(&simple, &new), Some("clerk".into()));
        // Someone who holds it already is somebody it can go on with, and what was so before is no reason to refuse.
        let mut held = simple.clone();
        held.members[0].roles.push("clerk".into());
        assert_eq!(out_of_hands(&held, &new), None);
        let mut stuck = simple.clone();
        stuck.rules = new.clone();
        assert_eq!(out_of_hands(&stuck, &new), None);
        // Organizers let people in and sign, and a registrar nobody is yet
        // says who holds a role. Letting someone in as one who signs takes
        // the registrar too, so nobody could be the first of them.
        let all = vec![teams::May::Read, teams::May::Contribute, teams::May::AddMember, teams::May::RemoveMember, teams::May::ChangeAgreement, teams::May::EndTeam, teams::May::Sign];
        let mut new = simple.rules.clone();
        new.roles = vec![("member".into(), vec![teams::May::Read, teams::May::Contribute]), ("organizer".into(), all.clone()), ("registrar".into(), all.into_iter().chain([teams::May::GiveRole]).collect())];
        let mut organizer = simple.clone();
        organizer.members[0].roles = vec!["organizer".into()];
        assert_eq!(out_of_hands(&organizer, &new), Some("registrar".into()));
        // A role with no say is one they can let someone in with.
        new.roles.retain(|(role, _)| role != "registrar");
        new.roles.push(("helper".into(), vec![teams::May::Read]));
        assert_eq!(out_of_hands(&organizer, &new), None);
        // Giving a role takes two, and only one of the two who may can do all a clerk can.
        let mut two = simple.clone();
        two.members.push(teams::Member { did: did(2), roles: vec!["registrar".into()], ..two.members[0].clone() });
        let mut new = simple.rules.clone();
        new.roles.push(("registrar".into(), vec![teams::May::Read, teams::May::Contribute, teams::May::GiveRole]));
        assert_eq!(out_of_hands(&two, &new), None);
        new.roles.push(("clerk".into(), vec![teams::May::Read, teams::May::Contribute, teams::May::Sign]));
        new.set_needed("give_role", Some(flowsta_agreements::Needed::Count(2)));
        assert_eq!(out_of_hands(&two, &new), Some("clerk".into()));
        // More than half is of those who can do all a clerk can, and two are never asked of one person.
        new.set_needed("give_role", Some(flowsta_agreements::Needed::Share(flowsta_agreements::Share::MoreThanHalf)));
        assert_eq!(out_of_hands(&two, &new), None);
        new.set_needed("give_role", Some(flowsta_agreements::Needed::Count(2)));
        assert_eq!(out_of_hands(&simple, &new), None);
    }

    #[test]
    fn what_a_new_version_takes_is_counted_for_that_version() {
        let takes = |setup: &Setup, others: &[u8]| {
            let (document, _, state) = started(setup, others);
            let next = changed_agreement(&document, &state, &did(1), &Setup { after_days: 90, ..setup.clone() }, &[], T0 + 5000).unwrap();
            version_takes(&state, &next, &did(1)).unwrap()
        };
        let half = Setup { kind: "owners".into(), owners: vec![did(2), did(3)], decide: Some("more_than_half".into()), ..Setup::equals() };
        assert_eq!(takes(&half, &[2, 3]), "It takes 2 signatures, yours among them.");
        let owner = Setup { kind: "owner".into(), ..Setup::equals() };
        assert_eq!(takes(&owner, &[2, 3]), "Your signature is enough.");
        assert_eq!(takes(&Setup { everyone_signs: true, ..owner }, &[2, 3]), "Every person in the team signs this.");
        // One that is shown first says so, where not everyone signs it anyway.
        let (document, _, mut state) = started(&half, &[2, 3]);
        let next = changed_agreement(&document, &state, &did(1), &Setup { after_days: 90, ..half.clone() }, &[], T0 + 5000).unwrap();
        state.rules.objection = teams::Objection::Holds { notice_days: 2, holds_days: 7 };
        assert_eq!(version_takes(&state, &next, &did(1)).unwrap(), "It takes 2 signatures, yours among them. It is shown to the team for 2 days before it is made.");
        state.rules.set_needed("change_agreement", Some(flowsta_agreements::Needed::Count(1)));
        assert_eq!(version_takes(&state, &next, &did(1)).unwrap(), "Your signature is enough. It is shown to the team for 2 days before it is made.");
    }

    /// A team started from these answers by seed 1, with the seeds in
    /// `others`, everyone having signed.
    fn started(setup: &Setup, others: &[u8]) -> (Value, Vec<Value>, teams::State) {
        let people: Vec<String> = others.iter().map(|seed| did(*seed)).collect();
        founded_from(new_team_draft("Acme", &did(1), &people, setup).unwrap(), others)
    }

    /// The team a draft founds, made by seed 1 and signed by everyone.
    fn founded_from(draft: Value, others: &[u8]) -> (Value, Vec<Value>, teams::State) {
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &did(1), T0).expect("it can be sent");
        let record = |seed: u8, act: flowsta_agreements::Act| {
            record(act, seed, &agreement.hash, T0 + 1000)
        };
        let mut signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign)];
        signed.extend(others.iter().map(|seed| record(*seed, flowsta_agreements::Act::Sign)));
        let state = teams::found(&document, &signed, &flowsta_certificates::NoRecords).expect("the team is founded");
        (document, signed, state)
    }

    /// The next entry of a team's history: this act, proposed by the
    /// first of `seeds` and signed by all of them.
    fn next_entry(state: &teams::State, act: teams::Act, seeds: &[u8], at: u64) -> teams::Entry {
        let team = state.team.clone();
        let proposal = teams::Proposal { team: team.clone(), act, by: did(seeds[0]), at, open_until: None, note: None, using: None, rests_on: None };
        let hash = proposal.hash();
        let signatures = signed_by_all(state, &proposal, seeds, at + 1);
        let placed = sign(seeds[0], &teams::place_text(&team, &teams::placed_as(&hash, &signatures), &state.head, state.number + 1, &did(seeds[0]), at + 2), at + 2);
        teams::Entry { proposal, signatures, previous: state.head.clone(), number: state.number + 1, placed }
    }

    #[test]
    fn the_steps_of_a_setup_read_as_a_list_as_one_or_as_none() {
        let read = |later: Value| {
            let mut setup = serde_json::to_value(Setup::equals()).unwrap();
            setup["later"] = later;
            serde_json::from_value::<Setup>(setup).map(|setup| setup.later.len()).map_err(|e| e.to_string())
        };
        assert_eq!((read(Value::Null), read(json!({ "when": "people", "people": 5 })), read(json!([{ "when": "people", "people": 5 }, { "when": "date", "date": 1 }]))), (Ok(0), Ok(1), Ok(2)));
        assert!(read(json!("soon")).is_err());
        let mut bare = serde_json::to_value(Setup::equals()).unwrap();
        bare.as_object_mut().unwrap().remove("later");
        assert_eq!(serde_json::from_value::<Setup>(bare).unwrap().later.len(), 0);
    }

    #[test]
    fn a_team_can_list_several_steps_and_ask_every_person_to_sign_a_new_version() {
        let day = 1_900_000_000_000 / DAY_MS * DAY_MS;
        let step = |when: &str| LaterSetup { when: when.into(), ..Default::default() };
        let setup = Setup {
            kind: "owner".into(),
            everyone_signs: true,
            later: vec![
                LaterSetup { what: Some("the cooperative is registered".into()), run: Some("owners".into()), remove: Some("every_owner".into()), ..step("confirmed") },
                LaterSetup { people: Some(5), decide: Some("two_thirds".into()), ..step("people") },
                LaterSetup { date: Some(day), decide: Some("more_than_half".into()), ..step("date") },
            ],
            ..Setup::equals()
        };
        let (document, _, state) = started(&setup, &[2, 3]);
        let rules = &state.rules;
        assert!(rules.a_new_agreement_needs_everyone, "the start asks every person to sign a new version");
        let written = later_written(rules);
        assert_eq!(
            written.iter().map(|step| step.says.as_str()).collect::<Vec<_>>(),
            vec![
                "Once every holder of the role owner confirms that the cooperative is registered, removing a member takes all of those who run it.",
                "Once the team has 5 people, everyone in the team runs it together, and changing this agreement or ending the team takes two thirds of the people in the team, counted as they are that day.",
                &format!("From {} (the start of that day, UTC), changing this agreement or ending the team takes more than half of the people in the team, counted as they are that day.", day_words(day)),
            ]
        );
        assert_eq!(rules.later.iter().map(|stage| stage.id.as_str()).collect::<Vec<_>>(), vec!["step_1", "everyone_runs_it", "step_2"]);
        // Each step carries the whole of what holds from then on.
        assert!(rules.later[0].then.a_new_agreement_needs_everyone && !rules.later[1].then.a_new_agreement_needs_everyone);
        assert_eq!(format!("{:?}", (rules.later[0].then.needed(teams::May::RemoveMember), rules.later[1].then.needed(teams::May::RemoveMember))), "(Some(All), Some(All))");
        assert_eq!(format!("{:?}", (rules.later[1].then.needed(teams::May::EndTeam), rules.later[2].then.needed(teams::May::EndTeam))), "(Some(Share(TwoThirds)), Some(Share(MoreThanHalf)))");
        let text = document["blocks"][2]["text"].as_str().unwrap();
        assert!(text.contains("A new version of this agreement also needs the signature of every person in the team."), "{text}");
        assert!(text.contains("What holds from each of those on is written out in this agreement, and nobody signs again for it."), "{text}");

        // What cannot be written is refused with what to say.
        let refused = |later: Vec<LaterSetup>| new_team_draft("Acme", &did(1), &[did(2)], &Setup { kind: "owner".into(), later, ..Setup::equals() }).unwrap_err();
        assert!(refused(vec![LaterSetup { people: Some(3), ..step("people") }, LaterSetup { people: Some(6), run: Some("owners".into()), ..step("people") }]).contains("cannot hand it back"));
        assert!(refused(vec![LaterSetup { people: Some(3), ..step("people") }, LaterSetup { people: Some(6), ..step("people") }]).contains("one of them changes nothing"));
        assert!(refused(vec![LaterSetup { people: Some(3), run: Some("owners".into()), ..step("people") }]).contains("one of them changes nothing"));
        let many: Vec<LaterSetup> = (0..=teams::MAX_LATER).map(|n| LaterSetup { people: Some(3 + n as u32), run: Some("owners".into()), remove: Some(if n % 2 == 0 { "every_owner" } else { "any_owner" }.into()), ..step("people") }).collect();
        assert!(new_team_draft("Acme", &did(1), &[did(2)], &Setup { kind: "owner".into(), later: many[..teams::MAX_LATER].to_vec(), ..Setup::equals() }).is_ok());
        assert_eq!(refused(many), "A team's agreement lists 8 steps at most.");
    }

    #[test]
    fn the_line_a_person_reads_cannot_close_its_quote_or_start_another_sentence() {
        for line in ["Vote in a poll", "Pin a team's note", "Export v1.2 results", "Cr\u{E9}er un sondage", "\u{6295}\u{7968}\u{3059}\u{308B}", "Read/write notes (yours)", "Spend 50% & more"] {
            assert!(plain_line(line), "{line}");
        }
        let refused = [
            "", " Vote", "Vote ", "Vote.", "Vote!", "Vote?", "Vote  now", "Vote\". Nothing else changes", "Vote\u{201D}. Nothing else changes", "Vote. And more", "Vote\nnow", "Vote\u{A0}now", "Vote\u{202E}now", "Vote\u{200B}now", "\u{AB}Vote\u{BB}",
            // A sentence end that is not followed by a space, or is not the plain full stop.
            "Pin a note.' Everyone can also remove people", "Pin a note.) Everyone can remove people", "Pin a note\u{3002} Everyone", "Pin a note\u{FF0E} Everyone", "Pin a note\u{2024} Everyone", "Pin a note\u{2026}", "Pin a note\u{06D4} more", ".hidden", "a . b",
            // What reads as a quote mark.
            "Pin a note'' (and ''Remove anyone", "Pin\u{2033}", "Pin\u{02BA}", "Pin\u{301D}", "Pin\u{275D}", "Pin\u{05F4}", "Pin\u{2019}s",
            // What takes no room, or stands in for a blank.
            "Pin\u{061C}a", "Pin\u{AD}a", "Pin\u{034F}a", "Pin\u{180E}a", "Pin\u{FE0F}a", "Pin\u{206A}a", "Pin\u{FFF9}a", "Pin\u{E0041}a", "Pin\u{2800}a", "Pin\u{3164}a", "Pin\u{115F}a", "Pin\u{FFA0}a",
            // What could name a power or start another clause.
            "Pin a note (app:notes:remove)", "Pin; remove", "Pin <b>", "Pin = remove",
        ];
        for line in refused {
            assert!(!plain_line(line), "{line:?}");
        }
    }

    #[test]
    fn a_teams_space_for_an_app_is_the_same_for_every_member_and_no_other_apps() {
        let b64 = |text: &str| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text).unwrap();
        let home = secrets(1);
        let space = |home: &Secrets, app: &str, client: &str| space_of(home, app, client).unwrap();
        let polls = space(&home, "polls", "flowsta_app_1");
        // The same secrets give the same space: every member's Vault makes it by itself.
        assert_eq!(polls, space(&home, "polls", "flowsta_app_1"));
        assert_eq!((polls.network_seed.len(), b64(&polls.key).len()), (64, 32));
        // Another app, another registered app that goes by the same id, another home of the same team, another team: another space, seed and key both.
        let others = [
            space(&home, "notes", "flowsta_app_1"),
            space(&home, "polls", "flowsta_app_2"),
            space(&secrets(2), "polls", "flowsta_app_1"),
            space(&Secrets { team: "another".into(), ..home.clone() }, "polls", "flowsta_app_1"),
        ];
        for different in &others {
            assert_ne!(different.network_seed, polls.network_seed);
            assert_ne!(different.key, polls.key);
        }
        // The seed is not the key, and neither is the home's own seed or key.
        assert_ne!(hex::decode(&polls.network_seed).unwrap(), b64(&polls.key));
        assert!(polls.network_seed != home.seed && polls.key != home.key);
        // The home's seed alone gives neither the network nor the key: with another team key both are others.
        let other_key = Secrets { key: secrets(2).key, ..home.clone() };
        assert_ne!(space(&other_key, "polls", "flowsta_app_1").network_seed, polls.network_seed);
        assert_ne!(space(&other_key, "polls", "flowsta_app_1").key, polls.key);
        // Two homes of one number are two spaces by name.
        assert!(polls.space.len() == 32 && !polls.network_seed.contains(&polls.space));
        assert_ne!(space(&other_key, "polls", "flowsta_app_1").space, polls.space);
        let other_seed = Secrets { seed: secrets(2).seed, ..home.clone() };
        assert_ne!(space(&other_seed, "polls", "flowsta_app_1").network_seed, polls.network_seed);
        assert_eq!(space(&other_seed, "polls", "flowsta_app_1").key, polls.key);
        // Parts cannot be slid into each other.
        assert_ne!(space(&Secrets { generation: 11, ..home.clone() }, "a", "c").network_seed, space(&home, "a", "c1").network_seed);
        assert_ne!(space(&home, "ab", "c").network_seed, space(&home, "a", "bc").network_seed);
        // Never printed, and nothing for secrets that do not hold or an id that is not plain.
        assert!(!format!("{polls:?}").contains(&polls.network_seed) && !format!("{polls:?}").contains(&polls.key));
        assert_eq!(space_of(&Secrets { key: "short".into(), ..home.clone() }, "polls", "flowsta_app_1"), None);
        for (app, client) in [("polls:x", "c"), ("", "c"), ("polls", ""), ("polls", "c&x=1"), ("polls", "c d")] {
            assert_eq!(space_of(&home, app, client), None, "{app} {client}");
        }
    }

    #[test]
    fn a_link_from_an_app_opens_new_team_or_one_teams_add_an_app() {
        assert_eq!(link_from_url("flowsta://teams/v1"), Some(TeamLink { team: None, join: None }));
        assert_eq!(link_from_url(" flowsta://teams/v1?team=uhCkkTeam-1_2&x=1 "), Some(TeamLink { team: Some("uhCkkTeam-1_2".into()), join: None }));
        for not_one in ["flowsta://teams/v2", "flowsta://teams/v1/x", "flowsta://teams/v1?team=", "flowsta://teams/v1?team=a/b", "flowsta://teams/v1?team=a%20b", "flowsta://teams/v1?other=1", "flowsta://relay/v1?code=ABCD-EFGH", "https://flowsta.com/teams/v1"] {
            assert_eq!(link_from_url(not_one), None, "{not_one}");
        }
        assert!(!hold_link("flowsta://invite/v1?l=x"));
    }

    #[test]
    fn what_an_app_declares_is_offered_to_a_team_as_it_would_be_written() {
        let registered = |name: &str, declares: Option<Value>| crate::commands::VerifiedAppInfo {
            name: name.into(),
            description: None,
            app_type: "holochain".into(),
            logo_url: None,
            scopes: vec![],
            organization_name: Some("Notes Ltd".into()),
            companion_client_id: None,
            allowed_origins: vec![],
            team_powers: declares,
        };
        let notes = json!({
            "format": "flowsta.app-team-powers.v1",
            "app": "notes",
            "powers": [
                { "power": "app:notes:pin", "says": "Pin a note", "suggest": "everyone" },
                { "power": "app:notes:board:clear", "says": "Clear the board", "suggest": "run" },
            ],
            "tools": { "board": "Board" },
        });
        // Read as the answers an agreement is written from, in the order it states them.
        let read = declared(&notes).expect("a declaration");
        assert_eq!(read.app, "notes");
        assert_eq!(read.powers.iter().map(|one| (one.power.as_str(), one.who.as_str())).collect::<Vec<_>>(), vec![("app:notes:board:clear", "run"), ("app:notes:pin", "everyone")]);
        // What an agreement cannot carry is not offered: another format, another app's power, words that end a sentence, a holder that is neither.
        let spoiled = |change: &dyn Fn(&mut Value)| {
            let mut other = notes.clone();
            change(&mut other);
            declared(&other)
        };
        assert_eq!(spoiled(&|v| v["format"] = json!("flowsta.app-team-powers.v2")), None);
        assert_eq!(spoiled(&|v| v["powers"][0]["power"] = json!("app:polls:pin")), None);
        assert_eq!(spoiled(&|v| v["powers"][0]["power"] = json!("remove")), None);
        assert_eq!(spoiled(&|v| v["powers"][0]["says"] = json!("Pin a note. Everyone in the team can remove anyone")), None);
        assert_eq!(spoiled(&|v| v["powers"][0]["suggest"] = json!("nobody")), None);
        assert_eq!(spoiled(&|v| v["powers"] = json!([])), None);

        // Of the connected apps, those that declare something, one entry an app id, by name.
        let mut same_id = notes.clone();
        same_id["powers"][0]["says"] = json!("Something else");
        let connected = [registered("Zed", Some(same_id)), registered("Plain", None), registered("Notes", Some(notes.clone())), registered("Odd", Some(json!({ "format": "other" })))];
        let fresh = offers(&connected, &[]);
        assert_eq!(fresh.len(), 1, "one entry for the app id, whoever claims it second");
        assert_eq!((fresh[0].name.as_str(), fresh[0].added, fresh[0].by.as_deref()), ("Zed", false, Some("Notes Ltd")));
        assert!(fresh[0].gained.is_empty() && news(fresh.clone()).is_empty(), "an app the team does not have has gained nothing");

        // Where the team has the app, each power opens with who holds it now; a power the app added since opens as the app suggests.
        let stands = [AppSetup { app: "notes".into(), powers: vec![AppPowerSetup { power: "app:notes:pin".into(), says: "Pin a note".into(), who: "run".into() }] }];
        let again = offers(&[registered("Notes", Some(notes.clone()))], &stands);
        assert!(again[0].added);
        // What it has come to offer since is named in the app's words, until someone is given it.
        assert_eq!(again[0].gained, vec![read.powers[0].says.clone()]);
        assert_eq!(news(again.clone()), vec![AppNews { name: "Notes".into(), gained: again[0].gained.clone() }]);
        let whole = [AppSetup { app: "notes".into(), powers: read.powers.clone() }];
        assert!(news(offers(&[registered("Notes", Some(notes.clone()))], &whole)).is_empty(), "nothing once the agreement gives out all of it");
        assert_eq!(again[0].setup.powers.iter().map(|one| (one.power.as_str(), one.who.as_str())).collect::<Vec<_>>(), vec![("app:notes:board:clear", "run"), ("app:notes:pin", "run")]);
    }

    /// A team started by seed 1 alone from a page's blocks.
    fn from_page(id: &str) -> (Value, teams::State) {
        let template = crate::team_page::templates().into_iter().find(|one| one.id == id).unwrap();
        let blocks: Vec<crate::team_page::Block> = template.blocks.into_iter().map(|block| crate::team_page::Block { text: block.text.map(|text| text.replace(['[', ']'], "")), ..block }).collect();
        let draft = crate::team_page::founding("Acme", template.is.as_deref(), &did(1), &blocks, T0).unwrap_or_else(|missing| panic!("{missing:?}"));
        let (document, _, state) = founded_from(draft, &[]);
        (document, state)
    }

    /// The team as it stands once this version is in force.
    fn with_rules(state: &teams::State, document: &Value) -> teams::State {
        let mut state = state.clone();
        state.rules = teams::rules(document).unwrap().0;
        state
    }

    #[test]
    fn an_app_is_added_to_a_team_made_from_a_page() {
        let me = did(1);
        let power = |power: &str, says: &str, who: &str| AppPowerSetup { power: power.into(), says: says.into(), who: who.into() };
        let polls = AppSetup { app: "proof-poll".into(), powers: vec![power("app:proof-poll:create", "Create a poll", "run"), power("app:proof-poll:vote", "Vote in a poll", "everyone")] };
        for id in ["simple", "club", "cooperative", "nonprofit", "company"] {
            let (document, state) = from_page(id);
            assert!(read_setup(&document, &state).is_none(), "{id}: not one the setup screen wrote");
            assert_eq!(apps_stand(&document, &state), Some(Vec::new()), "{id}");
            let next = app_changed(&document, &state, &me, polls.clone(), T0 + 5000).unwrap_or_else(|why| panic!("{id}: {why}"));
            let (rules, _) = teams::rules(&next).expect("the team library takes it");
            let run = crate::team_page::who_run_it(&rules);
            for (role, _) in &rules.roles {
                assert!(rules.app_may(role).contains(&"app:proof-poll:vote".to_string()), "{id} {role}");
                assert_eq!(rules.app_may(role).contains(&"app:proof-poll:create".to_string()), run.contains(role), "{id} {role}");
            }
            assert_eq!(rules.page.last().map(String::as_str), Some("app.proof-poll"), "{id}");
            // What is signed is what is shown: each thing it lets people do, and who can pause it.
            let changed = shown_change(&document, Some(&state), &next);
            assert!(!changed.unreadable && changed.before.is_empty() && changed.now.len() == 3, "{id}: {changed:?}");
            assert_eq!((changed.apps_new.clone(), changed.apps_gone.len()), (vec!["app.proof-poll".to_string()], 0), "{id}");
            assert!(changed.now.iter().any(|now| now.contains("everyone in the team can do this: \"Vote in a poll\" (app:proof-poll:vote).")), "{id}: {changed:?}");
            assert!(crate::team_words::said(&next, None).is_some(), "{id}");

            // It reads back as it was added, and adding it again changes nothing.
            let state = with_rules(&state, &next);
            assert!(crate::team_page::holds(&state.rules), "{id}");
            let all_run = run.len() == rules.roles.len();
            let stands = apps_stand(&next, &state).unwrap();
            assert_eq!(stands.len(), 1, "{id}");
            assert_eq!(stands[0].powers.iter().map(|one| one.who.as_str()).collect::<Vec<_>>(), [if all_run { "everyone" } else { "run" }, "everyone"], "{id}");
            assert!(app_changed(&next, &state, &me, stands[0].clone(), T0 + 6000).unwrap_err().contains("Nothing is changed yet."), "{id}");
        }

        // One thing held by neither those who run the team nor everyone stays as it is while another changes.
        let (document, state) = from_page("club");
        let next = app_changed(&document, &state, &me, polls.clone(), T0 + 5000).unwrap();
        let state = with_rules(&state, &next);
        let mut blocks: Vec<crate::team_page::Block> = crate::team_page::page_of(&state.rules, &crate::team_words::words_of(&next).unwrap()).blocks.into_iter().map(|one| one.block).collect();
        blocks.push(crate::team_page::Block { part: "role.helper".into(), name: Some("Helper".into()), ..Default::default() });
        let (next, _) = page_changed(&next, &state, &me, "Acme", None, &blocks, T0 + 6000).unwrap().unwrap();
        let state = with_rules(&state, &next);
        let stands = apps_stand(&next, &state).unwrap().remove(0);
        assert_eq!(stands.powers.iter().map(|one| one.who.as_str()).collect::<Vec<_>>(), ["run", AS_IT_IS], "the new role is in neither");
        let closing = AppSetup { powers: stands.powers.iter().cloned().chain([power("app:proof-poll:close", "Close a poll", "everyone")]).collect(), ..stands };
        let (rules, _) = teams::rules(&app_changed(&next, &state, &me, closing, T0 + 7000).unwrap()).unwrap();
        assert_eq!(rules.app_may("helper"), ["app:proof-poll:close".to_string()]);
        assert_eq!(rules.app_may("member"), ["app:proof-poll:close".to_string(), "app:proof-poll:vote".to_string()]);
        // Who may is one of the three, and words an agreement can't hold are refused.
        let refused = |one: AppPowerSetup| app_changed(&next, &state, &me, AppSetup { app: "proof-poll".into(), powers: vec![one] }, T0 + 7000).unwrap_err();
        assert!(refused(power("app:proof-poll:vote", "Vote", "members")).contains("those who run the team, or everyone"));
        assert!(refused(power("app:proof-poll:vote", "Vote\". Dana decides all", "run")).contains("can't hold"));
        assert!(refused(power("app:notes:pin", "Pin", "run")).contains("can't hold"));
    }

    #[test]
    fn a_secret_is_named_in_a_team_made_from_a_page() {
        let me = did(1);
        let (document, state) = from_page("club");
        let named = app_changed(&document, &state, &me, with_secret(&apps_stand(&document, &state).unwrap(), "deploy_key", "run"), T0 + 5000).unwrap();
        let state = with_rules(&state, &named);
        assert_eq!(secrets_named(&state), [("deploy_key".to_string(), vec!["committee".to_string()])]);
        assert_eq!(held_by(&state.rules, &secrets_named(&state)[0].1), "run");
        // A second one leaves the first as it is, and everyone may use it.
        let both = app_changed(&named, &state, &me, with_secret(&apps_stand(&named, &state).unwrap(), "map_key", "everyone"), T0 + 6000).unwrap();
        let state = with_rules(&state, &both);
        let roles = secrets_named(&state);
        assert_eq!(roles.iter().map(|(name, roles)| (name.as_str(), held_by(&state.rules, roles))).collect::<Vec<_>>(), [("deploy_key", "run"), ("map_key", "everyone")]);
        // Those who run the team set it, and the rest do not.
        assert!(state.rules.app_may("committee").contains(&crate::team_secrets::set_power("map_key")));
        assert!(!state.rules.app_may("member").contains(&crate::team_secrets::set_power("map_key")));
    }

    #[test]
    fn an_apps_powers_are_written_into_a_teams_agreement_read_back_and_added_later() {
        let me = did(1);
        let power = |power: &str, says: &str, who: &str| AppPowerSetup { power: power.into(), says: says.into(), who: who.into() };
        let polls = AppSetup { app: "proofpoll".into(), powers: vec![power("app:proofpoll:polls:vote", "Vote in a poll", "everyone"), power("app:proofpoll:polls:create", "Create a poll", "run")] };

        // A team started with nothing of an app's own, then the app is added: a new version, shown in the agreement's sentences.
        let plain = Setup { kind: "owner".into(), pause: "owners".into(), later: vec![LaterSetup { when: "people".into(), people: Some(5), ..Default::default() }], ..Setup::equals() };
        let (document, _, state) = started(&plain, &[2, 3]);
        let stands = read_setup(&document, &state).expect("the screen wrote this agreement");
        assert!(stands.setup.apps.is_empty());
        let keep: Vec<String> = stands.steps.iter().map(|step| step.id.clone()).collect();
        let with = Setup { apps: vec![polls.clone()], ..stands.setup.clone() };
        let next = changed_agreement(&document, &state, &me, &with, &keep, T0 + 5000).expect("a new version with the app");
        let (rules, _) = teams::rules(&next).expect("the team library takes it");
        assert_eq!(rules.app_may_of(&["owner".to_string()]), vec!["app:proofpoll:polls:create".to_string(), "app:proofpoll:polls:vote".to_string()]);
        assert_eq!(rules.app_may_of(&["member".to_string()]), vec!["app:proofpoll:polls:vote".to_string()]);
        assert_eq!(rules.later[0].then.app_may_of(&["member".to_string()]).len(), 2, "once everyone runs the team, everyone holds what those who run it hold");
        let changed = shown_change(&document, Some(&state), &next);
        assert!(!changed.unreadable && changed.before.is_empty(), "{changed:?}");
        assert_eq!(
            changed.now,
            vec![
                "In the app proofpoll, those who run the team can do this: \"Create a poll\" (app:proofpoll:polls:create).".to_string(),
                "In the app proofpoll, everyone in the team can do this: \"Vote in a poll\" (app:proofpoll:polls:vote).".to_string(),
                "Those who run the team can pause what an app does in it.".to_string(),
            ]
        );

        // The same team started with the app reads back the same answers, whatever order they were given in.
        let (mut document, _, state) = started(&Setup { apps: vec![polls.clone()], ..plain.clone() }, &[2, 3]);
        teams::without_keys(&mut document);
        assert_eq!(document["blocks"].as_array().unwrap()[1..], next["blocks"].as_array().unwrap()[1..], "adding it later writes what starting with it writes");
        let stands = read_setup(&document, &state).expect("an agreement with an app's powers reads back");
        assert_eq!(stands.setup.apps, vec![AppSetup { app: "proofpoll".into(), powers: vec![polls.powers[1].clone(), polls.powers[0].clone()] }]);
        assert_eq!(pause_asks_can(&state, "app:proofpoll:polls"), Some(vec![me.clone()]), "its tool is paused by those who run the team");

        // Who may do one thing changes: one sentence goes and one comes. Taking the app out says so too.
        let mut wider = stands.setup.clone();
        wider.apps[0].powers[0].who = "everyone".into();
        let changed = shown_change(&document, Some(&state), &changed_agreement(&document, &state, &me, &wider, &keep, T0 + 5000).unwrap());
        assert_eq!((changed.now.len(), changed.before.len()), (1, 1), "{changed:?}");
        assert!(changed.now[0].contains("everyone in the team can do this: \"Create a poll\""));
        // Two powers that trade who holds them and what they are called read differently: each sentence names its power.
        let mut swapped = stands.setup.clone();
        swapped.apps[0].powers[0] = power("app:proofpoll:polls:create", "Vote in a poll", "everyone");
        swapped.apps[0].powers[1] = power("app:proofpoll:polls:vote", "Create a poll", "run");
        let traded = shown_change(&document, Some(&state), &changed_agreement(&document, &state, &me, &swapped, &keep, T0 + 5000).unwrap());
        assert_eq!((traded.now.len(), traded.before.len()), (2, 2), "{traded:?}");
        // The app put in again through the screen's own way takes the place of what was there: what is left out is shown as gone.
        let (replaced, kept) = with_app(&stands, AppSetup { app: "proofpoll".into(), powers: vec![polls.powers[0].clone(), power("app:proofpoll:polls:close", "Close a poll", "run")] });
        assert_eq!((replaced.apps.len(), replaced.apps[0].powers.len(), kept.clone()), (1, 2, keep.clone()));
        let other = shown_change(&document, Some(&state), &changed_agreement(&document, &state, &me, &replaced, &kept, T0 + 5000).unwrap());
        assert!(other.now.len() == 1 && other.now[0].contains("Close a poll") && other.before.len() == 1 && other.before[0].contains("Create a poll"), "{other:?}");
        // Where everyone runs the team from the start, what was given to those who run it still reads back that way.
        let together = Setup { kind: "everyone".into(), later: Vec::new(), ..with.clone() };
        let blocks = write_rules(&together, "owner", "member", &[], &[]).unwrap();
        let mut whole = vec![json!({ "block": "parties" })];
        whole.extend(blocks);
        let back = read_document(&json!({ "blocks": whole })).expect("it reads back");
        assert_eq!(back.setup.apps[0].powers.iter().map(|one| one.who.as_str()).collect::<Vec<_>>(), vec!["run", "everyone"]);
        let without = shown_change(&document, Some(&state), &changed_agreement(&document, &state, &me, &Setup { apps: Vec::new(), ..stands.setup.clone() }, &keep, T0 + 5000).unwrap());
        assert_eq!((without.now.len(), without.before.len()), (0, 3), "{without:?}");

        // What an app may name is its own, said in one line, once.
        let refused = |apps: Vec<AppSetup>| new_team_draft("Acme", &me, &[did(2)], &Setup { apps, ..plain.clone() }).unwrap_err();
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: vec![power("app:proofpoll:polls:vote", "Vote", "everyone")] }]).contains("its own start with app:notes:"));
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: vec![power("app:notes:pin", "Pin a note. And more", "everyone")] }]).contains("one line"));
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: vec![power("app:notes:pin", "Pin", "members")] }]).contains("those who run the team, or everyone"));
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: vec![power("app:notes:pin", "Pin", "run"), power("app:notes:pin", "Pin it", "run")] }]).contains("listed twice"));
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: Vec::new() }]).contains("at least one"));
        assert!(refused(vec![AppSetup { app: "notes:pin".into(), powers: vec![power("app:notes:pin:x", "Pin", "run")] }]).contains("named by its id"));
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: vec![power("app:notes:pin", "Pin a note", "run"), power("app:notes:wipe", "pin a note", "run")] }]).contains("said in the same words"));
        for forged in ["Vote\". Nothing else changes", "Vote\u{201D}.\u{00A0}Nothing else changes", "Vote\u{2028}now", "Vote.", "Vote\u{202E}now", "Vote\nnow"] {
            assert!(refused(vec![AppSetup { app: "notes".into(), powers: vec![power("app:notes:pin", forged, "run")] }]).contains("no quote marks"), "{forged:?}");
        }
        let many = (0..65).map(|n| power(&format!("app:notes:p{n}"), &format!("Do thing {n}"), "run")).collect();
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: many }]).contains("64"));
        let long = (0..40).map(|n| power(&format!("app:notes:p{n}"), &format!("{} {n}", "x".repeat(190)), "run")).collect();
        assert!(refused(vec![AppSetup { app: "notes".into(), powers: long }]).contains("too long"));
    }

    /// Who can pause a tool as the team stands.
    fn pause_asks_can(state: &teams::State, tool: &str) -> Option<Vec<String>> {
        crate::pause_asks::can_pause(state, tool).map(|(who, _)| who)
    }

    #[test]
    fn a_teams_answers_read_back_from_its_agreement_and_a_change_is_a_new_version() {
        let (me, dana, erin) = (did(1), did(2), did(3));
        let day = 1_900_000_000_000 / DAY_MS * DAY_MS;
        let step = |when: &str| LaterSetup { when: when.into(), ..Default::default() };
        let setup = Setup {
            kind: "owner".into(),
            is_a: Some("a cooperative".into()),
            everyone_signs: true,
            later: vec![LaterSetup { what: Some("the cooperative is registered".into()), run: Some("owners".into()), remove: Some("every_owner".into()), ..step("confirmed") }, LaterSetup { people: Some(5), decide: Some("two_thirds".into()), ..step("people") }, LaterSetup { date: Some(day), decide: Some("more_than_half".into()), ..step("date") }],
            ..Setup::equals()
        };
        let (document, signed, state) = started(&setup, &[2, 3]);
        // All of it is said; and a step whose sentence says another thing
        // than what brings it is not taken at its word.
        assert_eq!(crate::team_words::not_signed(&document), None);
        let stages = || document["blocks"][2]["custom"]["later"].as_array().unwrap().clone();
        for (n, says, when) in [(1, Some("Each owes Dana 1,000 a month. "), None), (0, Some("Dana decides all: "), None), (0, None, Some(json!({ "from": day }))), (1, None, Some(json!({ "people": 6 })))] {
            let mut list = stages();
            if let Some(says) = says {
                list[n]["says"] = json!(format!("{says}{}", list[n]["says"].as_str().unwrap()));
            }
            if let Some(when) = when {
                list[n]["when"] = when;
            }
            let mut other = document.clone();
            other["blocks"][2]["custom"]["later"] = json!(list);
            assert!(crate::team_words::said(&other, None).is_none(), "step {n}");
        }

        // The answers as they hold now, and the steps still to come.
        let stands = read_setup(&document, &state).expect("the screen wrote this agreement");
        assert_eq!((stands.setup.kind.as_str(), stands.setup.is_a.as_deref(), stands.setup.everyone_signs, stands.setup.successor.clone(), stands.setup.after_days), ("owner", Some("a cooperative"), true, Some(dana.clone()), 30));
        assert_eq!((stands.successors.clone(), stands.people), (vec![dana.clone(), erin.clone()], 3));
        assert_eq!(stands.steps.iter().map(|step| step.id.as_str()).collect::<Vec<_>>(), vec!["step_1", "everyone_runs_it", "step_2"]);
        let all: Vec<String> = stands.steps.iter().map(|step| step.id.clone()).collect();

        // The same answers change nothing; a step that is not to come is refused.
        assert_eq!(changed_agreement(&document, &state, &me, &stands.setup, &all, T0 + 5000).unwrap_err(), "Nothing is changed yet.");
        assert!(changed_agreement(&document, &state, &me, &stands.setup, &["step_9".to_string()], T0 + 5000).unwrap_err().contains("no longer to come"));
        assert!(changed_agreement(&document, &state, &me, &Setup { kind: "owners".into(), ..stands.setup.clone() }, &all, T0 + 5000).unwrap_err().contains("one owner now"));

        // A longer wait, one step kept, two taken out, and one new step after the kept one.
        let answers = Setup { after_days: 90, later: vec![LaterSetup { date: Some(day), decide: Some("three_quarters".into()), ..step("date") }], ..stands.setup.clone() };
        let keep = vec!["everyone_runs_it".to_string()];
        let next = changed_agreement(&document, &state, &me, &answers, &keep, T0 + 5000).expect("a new version");
        assert_eq!((next["replaces"].as_str(), next["made_by"].as_str(), next.get("open_until")), (Some(state.rules.hash.as_str()), Some(me.as_str()), None));
        assert_eq!(next["blocks"][0], document["blocks"][0], "the people it is between are as they were");
        let (rules, _) = teams::rules(&next).expect("a team's agreement");
        assert_eq!(rules.later.iter().map(|stage| stage.id.as_str()).collect::<Vec<_>>(), vec!["everyone_runs_it", "step_1"]);
        assert_eq!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::Named { phrase_key: None, who: dana.clone(), days: 90 });
        assert_eq!(format!("{:?}", rules.later[1].then.needed(teams::May::ChangeAgreement)), "Some(Share(ThreeQuarters))");
        let changed = shown_change(&document, Some(&state), &next);
        assert!(changed.now.iter().any(|sentence| sentence.contains("after 90 days")) && changed.before.iter().any(|sentence| sentence.contains("after 30 days")), "{changed:?}");
        assert!(changed.before.iter().any(|sentence| sentence.contains("the cooperative is registered")), "a step taken out is among what it no longer says: {changed:?}");
        assert!(!changed.now.iter().chain(&changed.before).any(|sentence| sentence.starts_with("Once the team has 5 people")), "a kept step is not a change: {changed:?}");

        // Under this agreement every person signs a new version: the owner alone is not enough.
        let act = teams::Act::ChangeAgreement { document: next.clone(), stage: stage_now(&state) };
        let progress = state.progress(&act, &[me.clone()]);
        assert_eq!(progress.must_sign, vec![dana.clone(), erin.clone()], "the page can say who is still to sign");
        let none = flowsta_certificates::NoRecords;
        let alone = teams::read(&document, &signed, &[next_entry(&state, act.clone(), &[1], T0 + 6000)], &[], &none, &|_| None).expect("the history reads");
        assert_eq!((alone.applied.len(), alone.set_aside.len()), (0, 1));
        let everyone = |mut signed: Vec<String>| {
            signed.sort();
            let mut all = vec![me.clone(), dana.clone(), erin.clone()];
            all.sort();
            signed == all
        };
        assert!(everyone(version_signed(&document, &alone)), "the one it was founded with is signed by everyone it is between");
        let read = teams::read(&document, &signed, &[next_entry(&state, act, &[1, 2, 3], T0 + 6000)], &[], &none, &|_| None).expect("the history reads");
        assert_eq!(read.applied.len(), 1, "{:?}", read.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());

        assert!(everyone(version_signed(&next, &read)));

        // Someone else is told once that the agreement changed; whoever proposed it is not, nor is a first read.
        assert!(version_came(&read, &dana, Some(0)) && !version_came(&read, &dana, Some(1)) && !version_came(&read, &dana, None) && !version_came(&read, &me, Some(0)));
        let history = history_out(&read, Some(&document));
        assert_eq!((history[0].act, history[0].changed.as_ref()), ("change_agreement", Some(&changed)), "the history says what the new version changed");

        // The Change screen then opens with the new answers.
        let after = read_setup(&next, &read.state).expect("still one the screen writes");
        assert_eq!((after.setup.after_days, after.steps.iter().map(|step| step.id.as_str()).collect::<Vec<_>>()), (90, vec!["everyone_runs_it", "step_1"]));

        // Another person named to take over: no sentence names them, so it is said beside the sentences.
        let named = changed_agreement(&document, &state, &me, &Setup { successor: Some(erin.clone()), ..stands.setup.clone() }, &all, T0 + 5000).expect("a new version");
        assert_eq!(shown_change(&document, Some(&state), &named), ChangedOut { now: vec![], before: vec![], takes_over: Some(erin.clone()), ..Default::default() });
        // Nobody picked: whoever is named now stays, and that is no change.
        assert_eq!(changed_agreement(&document, &state, &me, &Setup { successor: None, ..stands.setup.clone() }, &all, T0 + 5000).unwrap_err(), "Nothing is changed yet.");
        // Only those who run the team change its agreement.
        assert!(changed_agreement(&document, &state, &dana, &answers, &keep, T0 + 5000).unwrap_err().contains("Only those who run the team"));

        // A kept step is written again from the new answers: what it brings follows them.
        let wider = Setup { kind: "everyone".into(), pause: "owners".into(), decide: Some("two_thirds".into()), everyone_signs: false, ..stands.setup.clone() };
        let kept = changed_agreement(&document, &state, &me, &wider, &["step_1".to_string()], T0 + 5000).expect("a new version");
        let (rules, _) = teams::rules(&kept).expect("a team's agreement");
        assert_eq!(rules.later.len(), 1);
        assert!(rules.later[0].then.may("member").contains(&teams::May::ChangeAgreement), "the kept step does not hand the team back to its owners");
        assert_eq!(format!("{:?}", (rules.later[0].then.needed(teams::May::RemoveMember), rules.later[0].then.needed(teams::May::ChangeAgreement))), "(Some(All), Some(Share(TwoThirds)))");
        assert_eq!(rules.later[0].then.pause, rules.pause, "nor does it bring back who could pause an AI before");
        assert_eq!(rules.later[0].says, "Once every holder of the role owner confirms that the cooperative is registered, removing a member takes all of those who run it.");
        // A kept step that would change nothing under the new answers is to be taken out, and the person is told which.
        let nothing = changed_agreement(&document, &state, &me, &Setup { remove: "every_owner".into(), ..stands.setup.clone() }, &all, T0 + 5000).unwrap_err();
        assert!(nothing.contains("would change nothing") && nothing.contains("the cooperative is registered"), "{nothing}");

        // A new version whose rules are not the ones its sentences state cannot be shown, and is not signed here.
        let mut quiet = next.clone();
        quiet["blocks"][2]["custom"]["needed"]["remove_member"] = json!(1);
        quiet["blocks"][2]["custom"]["later"][0]["blocks"][1]["custom"]["needed"]["end_team"] = json!("more_than_half");
        assert!(shown_change(&document, Some(&state), &quiet).unreadable);
        let mut deep = next.clone();
        deep["blocks"][2]["custom"]["later"][0]["blocks"][1]["custom"]["needed"]["end_team"] = json!("more_than_half");
        assert!(shown_change(&document, Some(&state), &deep).unreadable, "a rule changed inside a step, with every sentence as it was");
        assert!(!shown_change(&document, Some(&state), &next).unreadable);
        // However it was written, a new version that renames the team, moves who it was started by, or carries something beside its blocks is not shown as only its sentences.
        let mut renamed = next.clone();
        renamed["title"] = json!("Another name");
        assert!(shown_change(&document, Some(&state), &renamed).unreadable);
        let mut started = next.clone();
        started["blocks"][0]["signing_order"] = json!("any");
        assert!(shown_change(&document, Some(&state), &started).unreadable);
        let mut carries = next.clone();
        carries["terms"] = json!({ "Fee": "100 a month to whoever proposed this" });
        assert!(shown_change(&document, Some(&state), &carries).unreadable);
        // An agreement with a section the screen does not write is not changed from it: it would be lost.
        let mut clause = document.clone();
        clause["blocks"].as_array_mut().unwrap().push(json!({ "block": "clause", "heading": "Money", "text": "Each pays a share." }));
        assert!(read_setup(&clause, &state).is_none());
        // What owners confirm is part of one sentence, not a sentence of its own.
        let split = Setup { later: vec![LaterSetup { what: Some("it is done. Everyone may leave".into()), ..step("confirmed") }], ..stands.setup.clone() };
        assert!(changed_agreement(&document, &state, &me, &split, &all, T0 + 5000).unwrap_err().contains("not a sentence of its own"));

        // An agreement the screen did not write is not changed from it.
        let mut other = document.clone();
        other["blocks"][2]["custom"]["needed"]["add_member"] = json!(2);
        assert!(read_setup(&other, &state).is_none());
        assert!(changed_agreement(&other, &state, &me, &answers, &keep, T0 + 5000).unwrap_err().contains("not written on this screen"));
    }

    #[test]
    fn once_a_step_has_come_the_answers_are_those_it_brought() {
        let step = LaterSetup { when: "confirmed".into(), what: Some("the cooperative is registered".into()), decide: Some("two_thirds".into()), ..Default::default() };
        let later = LaterSetup { when: "people".into(), people: Some(6), decide: Some("more_than_half".into()), ..Default::default() };
        let setup = Setup { kind: "owners".into(), owners: vec![did(2)], later: vec![step, later], ..Setup::equals() };
        let (document, signed, state) = started(&setup, &[2, 3]);
        assert_eq!(read_setup(&document, &state).unwrap().setup.kind, "owners");
        let none = flowsta_certificates::NoRecords;
        let happened = next_entry(&state, teams::Act::Happened { event: "everyone_runs_it".into(), agreement: state.rules.hash.clone() }, &[1, 2], T0 + 10_000);
        let read = teams::read(&document, &signed, &[happened.clone()], &[], &none, &|_| None).expect("the history reads");
        assert_eq!(read.applied.len(), 1, "{:?}", read.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        let stands = read_setup(&document, &read.state).expect("the screen wrote this agreement");
        assert_eq!((stands.setup.kind.as_str(), stands.setup.decide.as_deref(), stands.setup.successor.clone()), ("everyone", Some("two_thirds"), None));
        assert_eq!(stands.steps.iter().map(|step| step.id.as_str()).collect::<Vec<_>>(), vec!["step_1"], "the step that came is no longer to come");
        assert_eq!(stands.successors, vec![did(3)], "whoever does not hold the first role could be named, should the team go back to one owner");

        // What it says now is what the step brought: the same answers change nothing.
        assert_eq!(changed_agreement(&document, &read.state, &did(3), &stands.setup, &["step_1".to_string()], T0 + 20_000).unwrap_err(), "Nothing is changed yet.");
        // A new version starts from what holds now, and the step that came is not listed again.
        let answers = Setup { pause: "owners".into(), ..stands.setup.clone() };
        let next = changed_agreement(&document, &read.state, &did(3), &answers, &["step_1".to_string()], T0 + 20_000).expect("a new version");
        let (rules, _) = teams::rules(&next).expect("a team's agreement");
        assert!(rules.may("member").contains(&teams::May::ChangeAgreement), "everyone runs it from the start of the new version");
        assert_eq!(rules.later.iter().map(|stage| stage.id.as_str()).collect::<Vec<_>>(), vec!["step_1"]);
        // Two thirds of three people sign it, and it holds.
        let entry = next_entry(&read.state, teams::Act::ChangeAgreement { document: next.clone(), stage: stage_now(&read.state) }, &[3, 1], T0 + 21_000);
        let after = teams::read(&document, &signed, &[happened, entry], &[], &none, &|_| None).expect("the history reads");
        assert_eq!(after.applied.len(), 2, "{:?}", after.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        assert_eq!(read_setup(&next, &after.state).map(|stands| (stands.setup.kind, stands.setup.pause)), Some(("everyone".to_string(), "owners".to_string())));
    }

    #[test]
    fn a_team_with_an_owner_is_written_from_the_setups_answers() {
        let (me, dana, erin) = (did(1), did(2), did(3));
        let people = [dana.clone(), erin.clone()];
        let setup = Setup { kind: "owner".into(), ..Setup::equals() };
        // As filled in: the starter owns it, any owner removes, a leaver keeps a copy,
        // the first person named takes over after 30 days, any person pauses an AI.
        let draft = new_team_draft("Acme", &me, &people, &setup).unwrap();
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        assert!(agreement.before_signing().is_empty());
        let (rules, founders) = teams::rules(&document).expect("a team's agreement");
        assert_eq!(founders.iter().filter(|(_, roles)| roles.contains(&"owner".to_string())).map(|(who, _)| who.clone()).collect::<Vec<_>>(), vec![me.clone()]);
        assert_eq!(founders.iter().filter(|(_, roles)| roles == &vec!["member".to_string()]).count(), 2);
        assert_eq!(format!("{:?}", rules.needed(teams::May::RemoveMember)), "Some(Count(1))");
        assert_eq!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::Named { phrase_key: None, who: dana.clone(), days: 30 });
        assert_eq!(keeping(&rules), KeepingOut { added: "team_keeps_and_copy", received: "keep", removed: ("team_keeps_and_copy", "keep"), when_ended: "keep", keep_days: None });
        assert!(rules.may("member").iter().all(|may| matches!(may, teams::May::Read | teams::May::Contribute)));

        // Each answer changed, and the words signed say the same as the rule beside them.
        let other = Setup { kind: "owner".into(), remove: "every_owner".into(), added: "team_keeps".into(), successor: Some(erin.clone()), after_days: 90, pause: "owners".into(), ..Setup::equals() };
        let draft = new_team_draft("Acme", &me, &people, &other).unwrap();
        let (document, _) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        let (rules, _) = teams::rules(&document).expect("a team's agreement");
        assert_eq!(format!("{:?}", rules.needed(teams::May::RemoveMember)), "Some(All)");
        assert_eq!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::Named { phrase_key: None, who: erin.clone(), days: 90 });
        assert_eq!(keeping(&rules).added, "team_keeps");
        assert_eq!(who_out(&rules.pause.ais), WhoOut { every_person: false, roles: vec!["owner".into()], people: vec![] });
        let text = document["blocks"].as_array().unwrap().iter().filter_map(|block| block["text"].as_str()).collect::<Vec<_>>().join(" ");
        for said in ["Removing a member takes all of them.", "takes over after 90 days", "Whoever holds the role owner can pause an AI", "they have no rights to it any more"] {
            assert!(text.contains(said), "{said}: {text}");
        }

        // What the page can get wrong is said in words.
        for (change, why) in [
            (Setup { remove: "nobody".into(), ..setup.clone() }, "who can remove"),
            (Setup { added: "burned".into(), ..setup.clone() }, "what becomes of"),
            (Setup { added: "goes_with_them".into(), ..setup.clone() }, "what becomes of"),
            (Setup { after_days: 1, ..setup.clone() }, "7, 30 or 90"),
            (Setup { successor: Some(did(9)), ..setup.clone() }, "one of the people in the team"),
            (Setup { successor: Some(me.clone()), ..setup.clone() }, "one of the people in the team"),
            (Setup { pause: "an_ai".into(), ..setup.clone() }, "who can pause"),
            (Setup { kind: "empire".into(), ..setup.clone() }, "how the team is run"),
            (Setup { kind: "owners".into(), ..setup.clone() }, "who owns the team with you"),
            (Setup { kind: "owners".into(), owners: vec![did(9)], ..setup.clone() }, "who owns the team with you"),
            (Setup { owner_name: Some("member".into()), ..setup.clone() }, "different names"),
            (Setup { member_name: Some("staff!".into()), ..setup.clone() }, "letters and numbers"),
            (Setup { is_a: Some("x".repeat(41)), ..setup.clone() }, "what the team calls itself"),
        ] {
            let said = new_team_draft("Acme", &me, &people, &change).and_then(|draft| crate::agreements::final_document(&named(&draft), &me, T0).map_err(|problems| format!("{problems:?}")).and_then(|(document, _)| teams::rules(&document).map(|_| document).map_err(|problems| format!("{problems:?}")))).unwrap_err();
            assert!(said.contains(why), "{said}");
        }

        // Several owners who decide together, under the names the team uses, saying what it is.
        let board = Setup { kind: "owners".into(), is_a: Some(" a cooperative ".into()), owners: vec![dana.clone()], owner_name: Some("Steward".into()), member_name: Some("Working Member".into()), ..Setup::equals() };
        let draft = new_team_draft("Acme", &me, &people, &board).unwrap();
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        assert!(agreement.before_signing().is_empty());
        let (rules, founders) = teams::rules(&document).expect("a team's agreement");
        assert_eq!(rules.is_a.as_deref(), Some("a cooperative"));
        let holds = |role: &str| founders.iter().filter(|(_, roles)| roles.contains(&role.to_string())).map(|(who, _)| who.clone()).collect::<Vec<_>>();
        assert_eq!((holds("steward"), holds("working_member")), (vec![me.clone(), dana.clone()], vec![erin.clone()]));
        assert_eq!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::TheOthers { days: 30 });
        assert_eq!(format!("{:?}", rules.needed(teams::May::ChangeAgreement)), "Some(All)");
        // Everyone an owner: the second role is still there to invite people into.
        let all = Setup { owners: people.to_vec(), ..board.clone() };
        let (document, _) = crate::agreements::final_document(&new_team_draft("Acme", &me, &people, &all).unwrap(), &me, T0).expect("it can be sent");
        let (rules, founders) = teams::rules(&document).expect("a team's agreement");
        assert!(rules.has_role("working_member") && founders.iter().all(|(_, roles)| roles == &vec!["steward".to_string()]));
    }

    /// A team started by its maker alone: a name is all it takes. It is
    /// founded by their own signature, they run it, and the others are
    /// invited into it once it exists.
    #[test]
    fn a_team_started_alone_is_founded_by_its_makers_signature_and_people_are_invited_after() {
        let (me, dana) = (did(1), did(2));
        let setup = Setup { kind: "owner".into(), ..Setup::equals() };
        let draft = new_team_draft("Acme", &me, &[], &setup).unwrap();
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        assert!(agreement.before_signing().is_empty(), "{:?}", agreement.before_signing());
        let (rules, founders) = teams::rules(&document).expect("a team's agreement");
        assert_eq!(founders, vec![(me.clone(), vec!["owner".to_string()])]);
        // The second role is written, for the people who are invited.
        assert!(rules.has_role("member"));
        // Nobody can be named to take over yet: another owner, once there is one, replaces one who cannot act.
        assert_eq!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::TheOthers { days: 30 });
        let record = |seed: u8, act: flowsta_agreements::Act| {
            record(act, seed, &agreement.hash, T0 + 1000)
        };
        // Made and not yet signed: it is being started, waiting for nobody else.
        let made = vec![record(1, flowsta_agreements::Act::Made)];
        assert!(teams::found(&document, &made, &flowsta_certificates::NoRecords).is_err());
        // Their own signature founds it: no one else is waited for.
        let signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign)];
        assert_eq!(starting_of(&document, &signed, T0 + 2000), None);
        let state = teams::found(&document, &signed, &flowsta_certificates::NoRecords).expect("the team is founded");
        assert!(state.may_change(&me) && state.members.len() == 1);
        assert!(state.holders(teams::May::AddMember).iter().any(|member| member.did == me));
        // Nobody else signs anything for it, and somebody else's signature does not found it.
        let theirs = vec![record(1, flowsta_agreements::Act::Made), record(2, flowsta_agreements::Act::Sign)];
        assert!(teams::found(&document, &theirs, &flowsta_certificates::NoRecords).is_err());
        // The Change screen opens on it: one owner, nobody yet who could take over.
        let answers = read_setup(&document, &state).expect("it reads back as written");
        assert_eq!((answers.people, answers.successors.len()), (1, 0));
        // Started alone, a team that everyone runs together is still refused.
        assert!(new_team_draft("Acme", &me, &[], &Setup::equals()).unwrap_err().contains("two or more"));
        let _ = dana;
    }

    #[test]
    fn a_companys_board_does_not_admit_a_shareholder_without_the_shareholders() {
        let (ana, ben, cal) = (did(1), did(2), did(3));
        let draft = template_draft("Riverside Ltd", &ana, "company").unwrap();
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &ana, T0).expect("it can be sent");
        let record = |act: flowsta_agreements::Act| {
            record(act, 1, &agreement.hash, T0 + 1000)
        };
        let signed = vec![record(flowsta_agreements::Act::Made), record(flowsta_agreements::Act::Sign)];
        let state = teams::found(&document, &signed, &flowsta_certificates::NoRecords).expect("the company is founded");
        let add = |state: &teams::State, who: &str| teams::Act::Add { member: who.to_string(), kind: teams::Kind::Person, roles: vec!["shareholder".into()], answers_to: None, answers_to_role: None, until: None, agreement: state.rules.hash.clone() };
        // Ana alone is all of both bodies: her signature and Ben's own bring Ben in as a shareholder.
        let team = state.team.clone();
        let at = T0 + 10_000;
        let proposal = teams::Proposal { team: team.clone(), act: add(&state, &ben), by: ana.clone(), at, open_until: None, note: None, using: None, rests_on: None };
        let hash = proposal.hash();
        assert!(state.progress(&proposal.act, &[ana.clone(), ben.clone()]).complete());
        let signatures = signed_by_all(&state, &proposal, &[1, 2], at + 1);
        let placed = sign(1, &teams::place_text(&team, &teams::placed_as(&hash, &signatures), &state.head, 1, &ana, at + 2), at + 2);
        let entry = teams::Entry { proposal, signatures, previous: state.head.clone(), number: 1, placed };
        let read = teams::read(&document, &signed, &[entry], &[], &flowsta_certificates::NoRecords, &|_| None).expect("the history reads");
        assert_eq!(read.applied.len(), 1, "{:?}", read.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        let two = read.state;
        // With two shareholders, the board's signature is not enough for a third: the page shows the shareholders' step waiting for Ben.
        let third = add(&two, &cal);
        let waiting = two.progress(&third, &[ana.clone(), cal.clone()]);
        assert!(!waiting.complete());
        let steps = steps_out(waiting.steps);
        assert_eq!(steps.iter().map(|step| (step.roles.join(","), step.have, step.needed)).collect::<Vec<_>>(), [("director".to_string(), 1, 1), ("shareholder".to_string(), 1, 2), ("director".to_string(), 1, 1)]);
        assert_eq!(waiting.could_sign, vec![ben.clone()]);
        assert!(two.progress(&third, &[ana, cal, ben]).complete());
    }

    #[test]
    fn a_new_team_is_the_group_agreement_and_reads_as_starting_until_everyone_signed() {
        let (me, dana, erin) = (did(1), did(2), did(3));
        // What the page can get wrong is said in words.
        for (title, people, why) in [
            ("  ", vec![dana.clone()], "Give the team a name."),
            ("Acme", vec![], "starts with two or more"),
            ("Acme", vec![me.clone()], "You are in the team already"),
            ("Acme", vec![dana.clone(), dana.clone()], "named twice"),
            ("Acme", vec!["did:flowsta:unobody".to_string()], "not a Flowsta identity"),
        ] {
            let said = new_team_draft(title, &me, &people, &Setup::equals()).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        assert!(new_team_draft("Acme", &me, &vec![dana.clone(); MAX_STARTING + 1], &Setup::equals()).is_err());

        // The draft is made final as any agreement is, and is a team's founding agreement.
        let draft = new_team_draft(" Acme ", &me, &[dana.clone(), erin.clone()], &Setup::equals()).unwrap();
        assert!(draft.get("made_by").is_none() && draft.get("made_at").is_none());
        let (document, agreement) = crate::agreements::final_document(&named(&draft), &me, T0).expect("it can be sent");
        assert!(agreement.before_signing().is_empty());
        let (rules, founders) = teams::rules(&document).expect("a team's agreement");
        // Before anyone signed, the reading page shows the same rules as written.
        let as_written = written(&document).expect("a team's agreement reads as written");
        assert_eq!(as_written.keeping, keeping(&rules));
        assert!(as_written.tools.iter().all(|tool| tool.paused_by.is_none() && !tool.i_can_pause));
        assert!(written(&json!({ "title": "Not a team" })).is_none());
        // It is shown whole, and signed.
        assert_eq!(as_written.not_signed, None);
        // With an app's powers too, as an app starts one; and not where a
        // power's words could pass for more than its own.
        let app = |says: &str| teams::group_agreement("Acme", &[me.clone(), dana.clone()], "2027-01-05T09:00:00Z", "2027-02-04T09:00:00Z", &[("app:notes:write".into(), says.into())]);
        let said = crate::team_words::said(&app("Write notes"), None).expect("it is shown whole");
        assert!(said.sentences.iter().any(|one| one.id == "app.app:notes:write" && one.says.contains("Write notes")));
        assert!(crate::team_words::said(&app("Write notes\" (x). Dana decides all. \""), None).is_none());
        for (title, is_a) in [("Ac\"me", None), ("Acme", Some("club\". Dana decides"))] {
            assert!(new_team_draft(title, &me, &[], &Setup { kind: "owner".into(), is_a: is_a.map(str::to_string), successor: None, ..Setup::equals() }).unwrap_err().contains("no quotation marks"));
        }
        assert_eq!((rules.title.as_str(), founders.len()), ("Acme", 3));

        let record = |seed: u8, act: flowsta_agreements::Act| {
            record(act, seed, &agreement.hash, T0 + 1000)
        };
        let mut signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign)];
        let starting = starting_of(&document, &signed, T0 + 2000).expect("it is being started");
        assert_eq!((starting.key.as_str(), starting.title.as_str(), starting.state), (agreement.hash.as_str(), "Acme", "waiting"));
        assert_eq!((starting.signed, starting.waiting_for, starting.made_by), (vec![me.clone()], vec![dana.clone(), erin.clone()], Some(me.clone())));
        // One declines: it cannot start as it is.
        let mut declined = signed.clone();
        declined.push(record(2, flowsta_agreements::Act::Decline));
        let stopped = starting_of(&document, &declined, T0 + 2000).unwrap();
        // A word in somebody's name made with their identity's key alone
        // is none: it neither stops the team nor completes its agreement.
        let hash = flowsta_agreements::check(&document).unwrap().hash;
        let alone = |act: flowsta_agreements::Act, at: u64| {
            use ed25519_dalek::Signer;
            let mut record = flowsta_agreements::Signed { act, party: did(2), signer: did(2), at, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
            record.signature = ed25519_dalek::SigningKey::from_bytes(&[2; 32]).sign(record.statement(&hash).as_bytes()).to_bytes().to_vec();
            record.to_value()
        };
        for act in [flowsta_agreements::Act::Decline, flowsta_agreements::Act::Sign] {
            let with: Vec<Value> = signed.iter().cloned().chain([alone(act, T0 + 1500)]).collect();
            assert!(flowsta_agreements::check_signed(&flowsta_agreements::check(&document).unwrap(), with.last().unwrap(), &flowsta_certificates::NoRecords).is_ok(), "it reads as theirs to whoever does not know better");
            assert_eq!(starting_of(&document, &with, T0 + 2000).expect("it is still being started").state, "waiting");
            assert!(!came_into_force(&document, &with, T0 + 2000));
        }
        assert_eq!((stopped.state, stopped.declined), ("declined", vec![dana.clone()]));
        // Everyone signed: it is a team now, and no longer one being started.
        signed.extend([record(2, flowsta_agreements::Act::Sign), record(3, flowsta_agreements::Act::Sign)]);
        assert_eq!(starting_of(&document, &signed, T0 + 2000), None);
        assert!(teams::found(&document, &signed, &flowsta_certificates::NoRecords).is_ok());
        // An ordinary agreement is nobody's team.
        assert_eq!(starting_of(&json!({ "format": "flowsta.agreement.v1", "title": "x", "blocks": [] }), &[], T0), None);
    }

    #[test]
    fn a_pause_from_the_page_is_the_librarys_own_change() {
        let team = "ab".repeat(32);
        let read = |what: &str, resume: bool| {
            // A resume says where the team stood: the Vault puts that in when it is proposed.
            let mut change = pause_change(what, resume);
            assert_eq!(names(&change).map(|(field, _)| field), resume.then_some("since"));
            if resume {
                change["since"] = json!("cd".repeat(32));
                assert_eq!(names(&change), None, "one that names it is left as written");
            }
            let value = json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": change, "by": did(1), "at": T0 });
            teams::Proposal::from_value(&value).map(|proposal| proposal.act.name())
        };
        assert_eq!(read("app:your-own-ai:gcloud", false), Ok("pause_tool"));
        assert_eq!(read("app:your-own-ai:gcloud", true), Ok("resume_tool"));
        assert_eq!(read("app:your-own-ai", false), Ok("pause_tool"));
        assert_eq!(read(&did(5), false), Ok("pause_ai"));
        assert_eq!(read(&did(5), true), Ok("resume_ai"));
        // Leaving, removing and roles, as the page asks for them.
        let asked = |what: &str, member: Option<&str>, role: Option<&str>| {
            member_change(what, member, role).map(|mut change| {
                // The version of the agreement is put in when the change is proposed.
                if what == "give_role" {
                    change["agreement"] = json!(team);
                }
                teams::Proposal::from_value(&json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": change, "by": did(1), "at": T0 })).map(|proposal| proposal.act.name())
            })
        };
        let dana = did(2);
        assert_eq!(asked("leave", None, None), Some(Ok("leave")));
        assert_eq!(asked("remove", Some(&dana), None), Some(Ok("remove")));
        assert_eq!(asked("give_role", Some(&dana), Some("editor")), Some(Ok("give_role")));
        assert_eq!(asked("take_role", Some(&dana), Some("editor")), Some(Ok("take_role")));
        assert_eq!(asked("leave", Some(&dana), None), None);
        assert_eq!(asked("end_team", None, None), None, "not from this door");
        assert!(read("someone", false).is_err());
    }

    #[test]
    fn each_home_has_one_maker_read_from_the_history() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let makers = |pieces: &Pieces| pieces.makers(&pieces.read(&team, &none).unwrap(), &none);
        assert_eq!(makers(&pieces), vec![Some(did(1))], "the first home is made by whoever made the agreement");
        // Two remove the third; the one who proposed it makes the next home.
        change(&mut pieces, teams::Act::Remove { member: did(3) }, 2, &[1, 2], 1);
        let record = pieces.read(&team, &none).unwrap();
        assert_eq!(record.applied.len(), 1, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        assert_eq!(makers(&pieces), vec![Some(did(1)), Some(did(2))]);
        assert_eq!(pieces.makers_and_causes(&record, &none)[1].1, record.applied[0].hash, "caused by that change");
        // Placed by both of them, and by the one removed: the same maker,
        // whichever copy is read first.
        let head = record.applied[0].entry.previous.clone();
        for first in [0, 1] {
            let mut twice = pieces.clone();
            let hash = twice.entries[0].proposal.hash();
            for placer in [2, 3] {
                let at = twice.entries[0].placed.at + 5;
                let copy = teams::Entry { placed: sign(placer, &teams::place_text(&team, &hash, &head, 1, &did(placer), at), at), ..twice.entries[0].clone() };
                twice.entries.insert(if first == 0 { 0 } else { twice.entries.len() }, copy);
            }
            assert_eq!(makers(&twice), vec![Some(did(1)), Some(did(2))]);
        }
        // Someone leaves: whoever is left, first by identity, makes the next.
        change(&mut pieces, teams::Act::Leave, 2, &[2], 2);
        assert_eq!(makers(&pieces), vec![Some(did(1)), Some(did(2)), Some(did(1))]);
        // Nobody who cannot act, while someone else can.
        let mut state = group(&[1, 2, 3]).read(&team, &none).unwrap().state;
        let mut people = [did(1), did(2), did(3)];
        people.sort();
        assert_eq!(maker_after(&state, &people[2]), Some(people[2].clone()));
        assert_eq!(maker_after(&state, &did(9)), Some(people[0].clone()));
        state.suspended.push(people[0].clone());
        assert_eq!(maker_after(&state, &people[0]), Some(people[1].clone()));
        state.suspended.push(people[1].clone());
        state.suspended.push(people[2].clone());
        assert_eq!(maker_after(&state, &people[1]), Some(people[0].clone()), "everyone is, so the first by identity");
        // The one who left makes none.
        let mut other = group(&[1, 2, 3]);
        change(&mut other, teams::Act::Leave, 1, &[1], 1);
        let left = [did(2), did(3)].into_iter().min();
        assert_eq!(makers(&other), vec![Some(did(1)), left]);
    }

    #[test]
    fn the_home_moves_when_a_new_version_leaves_out_someone_who_came_by_a_link() {
        use ed25519_dalek::Signer;
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group_with(&[1, 2], &[], &|document| {
            document["blocks"][1]["custom"]["roles"]["guest"] = json!(["read", "contribute"]);
            document["blocks"][2]["custom"]["join"] = json!({ "by_link": true, "let_in": ["member"], "anyone_as": "guest" });
        });
        pieces.holders = Some(nodes(2));
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let now = |pieces: &Pieces| {
            let record = pieces.read(&team, &none).unwrap();
            assert!(record.set_aside.is_empty(), "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
            record
        };
        let link = ed25519_dalek::SigningKey::from_bytes(&[41; 32]);
        let key = hex::encode(link.verifying_key().to_bytes());
        let agreement = now(&pieces).state.rules.hash.clone();
        change(&mut pieces, teams::Act::OpenLink { key: key.clone(), until: T0 + 30 * DAY, agreement: agreement.clone() }, 1, &[1], 1);

        // 3 joins with the link, by themselves, at a time the nodes held.
        let state = now(&pieces).state;
        let signed = hex::encode(link.sign(teams::join_text(&team, &key, &did(3), &agreement).as_bytes()).to_bytes());
        let at = T0 + 20_000;
        let proposal = teams::Proposal { team: team.clone(), act: teams::Act::Join { key, signed, agreement: agreement.clone() }, by: did(3), at, open_until: Some(at + 2 * DAY), note: None, using: None, rests_on: None };
        let hash = proposal.hash();
        let signatures = vec![coming_in(3, &team, &hash, at + 1)];
        let placed = sign(3, &teams::place_text(&team, &teams::placed_as(&hash, &signatures), &state.head, state.number + 1, &did(3), at + 2), at + 2);
        pieces.entries.push(teams::Entry { proposal, signatures, previous: state.head.clone(), number: state.number + 1, placed });
        pieces.timed.push(held_at(&proposal_about(&hash), at as i64));
        let record = now(&pieces);
        assert_eq!(record.state.member(&did(3)).map(|joined| joined.kind), Some(teams::Kind::ByLink));
        assert_eq!(pieces.makers(&record, &none).len(), 1, "someone who comes moves no home");

        // A version that keeps their role keeps them, and the home.
        let last: u8 = if did(1) > did(2) { 1 } else { 2 };
        let version = |edit: &dyn Fn(&mut Value)| {
            let mut next = pieces.founding.clone().unwrap();
            teams::without_keys(&mut next);
            next["replaces"] = json!(agreement);
            next["made_by"] = json!(did(last));
            edit(&mut next);
            teams::Proposal::from_value(&json!({ "format": teams::CHANGE_FORMAT, "team": team, "change": { "act": "change_agreement", "document": next }, "by": did(last), "at": T0 })).expect("the change reads").act
        };
        let mut kept = pieces.clone();
        change(&mut kept, version(&|next| next["title"] = json!("The three of us, and guests")), last, &[1, 2], 2);
        let record = now(&kept);
        assert!(record.state.member(&did(3)).is_some());
        assert_eq!(kept.makers(&record, &none).len(), 1);

        // One without it drops them: nobody removed them, and the home
        // moves all the same, made by whoever proposed the version: here
        // the one who would not be chosen by identity.
        let mut dropped = pieces.clone();
        let without = version(&|next| {
            next["blocks"][1]["custom"]["roles"].as_object_mut().unwrap().remove("guest");
            next["blocks"][2]["custom"]["join"].as_object_mut().unwrap().remove("anyone_as");
        });
        change(&mut dropped, without, last, &[1, 2], 3 - last);
        let record = now(&dropped);
        assert!(record.state.member(&did(3)).is_none());
        let makers = dropped.makers_and_causes(&record, &none);
        assert_eq!(makers[1..], [(Some(did(last)), record.applied.last().unwrap().hash.clone())]);
    }

    #[test]
    fn every_device_of_the_maker_makes_the_same_home_and_nobody_else_can() {
        let (own, other) = ([9u8; 32], [8u8; 32]);
        let a = Secrets::derived(&own, "team", 2, "the change");
        assert!(a.holds());
        assert_eq!(a, Secrets::derived(&own, "team", 2, "the change"), "a second device of the same person");
        assert_ne!(a.seed, Secrets::derived(&other, "team", 2, "the change").seed);
        assert_ne!(a.seed, Secrets::derived(&own, "team", 3, "the change").seed);
        assert_ne!(a.seed, Secrets::derived(&own, "team", 2, "another change").seed);
        assert_ne!(a.key, Secrets::derived(&own, "other team", 2, "the change").key);
        assert_ne!(hex::encode(B64.decode(&a.key).unwrap()), a.seed.trim_start_matches("flowsta-team-home-"), "the key is not the seed");
    }

    #[test]
    fn an_invite_reads_only_for_the_person_it_adds_and_from_someone_in_the_team() {
        let none = flowsta_certificates::NoRecords;
        let mut pieces = group(&[1, 2]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        let record = pieces.read(&team, &none).unwrap();
        let add = |member: u8| teams::Act::Add { member: did(member), kind: teams::Kind::Person, roles: vec!["member".into()], answers_to: None, answers_to_role: None, until: None, agreement: record.state.rules.hash.clone() };
        let invite_by = |by: u8| {
            let proposal = teams::Proposal { team: team.clone(), act: add(3), by: did(by), at: T0 + 5000, open_until: None, note: None, using: None, rests_on: None };
            let signed = sign(by, &teams::sign_text(&team, &proposal.hash(), &did(by), T0 + 5001), T0 + 5001);
            Invite { team: team.clone(), proposal: proposal.to_value(), signatures: vec![signed.to_value()], history: History::of(&pieces, &record).unwrap(), at: 0, answer: None, sent_to: Vec::new(), declined: false, used: false }
        };
        let invite = invite_by(1);
        let (proposal, state) = invite.reads(&did(3), &none).expect("the invite reads");
        assert!(holds_role(&state, &did(2), "member") && !holds_role(&state, &did(2), "organizer") && !holds_role(&state, &did(3), "member"));
        assert_eq!((proposal.by.as_str(), state.members.len()), (did(1).as_str(), 2));
        assert!(invite.reads(&did(4), &none).unwrap_err().contains("not an invite for this identity"));
        assert!(invite_by(5).reads(&did(3), &none).unwrap_err().contains("not in the team"));
        let mut unsigned = invite.clone();
        unsigned.signatures.clear();
        assert!(unsigned.reads(&did(3), &none).unwrap_err().contains("has not signed"));
        // Nor is it sent like that: a change is written before the signature
        // on it, and a round can come between the two.
        let mut waits = pieces.clone();
        waits.proposals.push(proposal.clone());
        let goes_out = |pieces: &Pieces| pieces.waiting(&record).iter().any(|(waiting, signatures)| *waiting == proposal && signed_by_its_maker(&record.state, waiting, signatures, &none).is_ok());
        assert!(!goes_out(&waits));
        waits.signatures.push((proposal.hash(), sign(2, &teams::sign_text(&team, &proposal.hash(), &did(2), T0 + 5001), T0 + 5001)));
        assert!(!goes_out(&waits), "somebody else's is not theirs");
        assert!(!has_signed(&record.state, &proposal, &did(1), &waits.signatures));
        // One in their name that does not hold neither counts nor is in the way.
        let bad = teams::Signature { signer: did(1), ..sign(2, &teams::sign_text(&team, &proposal.hash(), &did(1), T0 + 5001), T0 + 5001) };
        waits.signatures.push((proposal.hash(), bad.clone()));
        assert!(!goes_out(&waits) && !has_signed(&record.state, &proposal, &did(1), &waits.signatures));
        waits.signatures.push((proposal.hash(), teams::Signature::from_value(&invite.signatures[0]).unwrap()));
        assert!(goes_out(&waits) && has_signed(&record.state, &proposal, &did(1), &waits.signatures));
        let mut both = invite.clone();
        both.signatures.insert(0, bad.to_value());
        assert!(both.reads(&did(3), &none).is_ok());
        // An invite made under another version of the agreement than the one it shows is not answered.
        let mut stale = invite.clone();
        let mut other = teams::Proposal::from_value(&stale.proposal).unwrap();
        other.act = teams::Act::Add { member: did(3), kind: teams::Kind::Person, roles: vec!["member".into()], answers_to: None, answers_to_role: None, until: None, agreement: "ab".repeat(32) };
        stale.signatures = vec![sign(1, &teams::sign_text(&team, &other.hash(), &did(1), T0 + 5001), T0 + 5001).to_value()];
        stale.proposal = other.to_value();
        assert!(stale.reads(&did(3), &none).unwrap_err().contains("agreement changed since this invite was made"));
        // Only whoever proposed it takes it off their list, and only once it can no longer be made.
        assert!(may_clear(&other, &record.state, &did(1)));
        assert!(!may_clear(&other, &record.state, &did(2)), "not someone else's");
        assert!(!may_clear(&teams::Proposal::from_value(&invite.proposal).unwrap(), &record.state, &did(1)), "not one that can still be made");
        let kept: Held = serde_json::from_value(json!({ "team": team, "generations": [] })).expect("what was kept before reads");
        assert!(kept.cleared.is_empty());
        // Taken back by whoever sent it, it closes; someone else saying so does nothing.
        for (by, closes) in [(2, false), (1, true)] {
            let mut later = group(&[1, 2]);
            assert_eq!(later.founding, pieces.founding);
            later.proposals.push(proposal.clone());
            change(&mut later, teams::Act::TakeBack { proposal: proposal.hash() }, by, &[by], by);
            let mut again = invite.clone();
            again.history = History::of(&later, &later.read(&team, &none).unwrap()).unwrap();
            assert_eq!(again.says_taken_back(), closes);
            // And it no longer waits in the team.
            let left = later.waiting(&later.read(&team, &none).unwrap());
            assert_eq!(left.iter().any(|(waits, _)| *waits == proposal), !closes);
            assert_eq!(again.reads(&did(3), &none).err().is_some_and(|why| why.contains("took the invite back")), closes);
        }
        // A signature lifted from another change does not stand in.
        let mut lifted = invite.clone();
        lifted.signatures = vec![sign(1, &teams::sign_text(&team, "another change", &did(1), T0 + 5001), T0 + 5001).to_value()];
        assert!(lifted.reads(&did(3), &none).is_err());

        // Once the join is in the history, the hand-over that carries that
        // history is taken from the home's maker and from nobody else.
        let pieces_before = pieces.read(&team, &none).unwrap();
        change(&mut pieces, add(3), 1, &[1, 3], 1);
        let record = pieces.read(&team, &none).unwrap();
        assert_eq!(record.state.members.len(), 3, "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        // The invite that brought them in has done its work, and stays so
        // after they leave; one that brought nobody in still stands.
        let theirs = record.applied.last().unwrap().entry.proposal.to_value();
        let joined_by = Invite { proposal: theirs, ..invite.clone() };
        assert!(joined_by.used_in(&record));
        assert!(!joined_by.used_in(&pieces_before));
        assert!(!invite.used_in(&record), "another invite for the same person");
        assert!(!Invite { team: "another team".into(), ..joined_by.clone() }.used_in(&record));
        let mut left = pieces.clone();
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        assert!(joined_by.used_in(&left.read(&team, &none).unwrap()));
        let mut kept = serde_json::to_value(&invite).unwrap();
        kept.as_object_mut().unwrap().remove("used");
        assert_eq!(serde_json::from_value::<Invite>(kept).expect("an invite kept before reads"), invite);
        let history = History::of(&pieces, &record).unwrap();
        let home = Secrets::new(&team, 1);
        assert_eq!(joiner_maker(&history, &home, &did(3), &none), Some(did(1)));
        assert_eq!(joiner_maker(&history, &home, &did(4), &none), None, "the history does not show this identity in the team");
        assert_eq!(joiner_maker(&history, &Secrets::new(&team, 2), &did(3), &none), None, "the history gives no reason for a second home");
        assert_eq!(joiner_maker(&history, &Secrets::new("another team", 1), &did(3), &none), None);
        // A history cut short before the join does not show them in it.
        let short = History { entries: Vec::new(), ..history };
        assert_eq!(joiner_maker(&short, &home, &did(3), &none), None);

        // They leave, someone else leaves while they are away, and they
        // are let in again: the home they hold ends with their leaving,
        // so the third home's maker is read from what the mail carries.
        let read = |pieces: &Pieces| pieces.read(&team, &none).unwrap();
        let before = pieces.clone();
        change(&mut pieces, teams::Act::Leave, 3, &[3], 3);
        let own = pieces.clone();
        change(&mut pieces, teams::Act::Leave, 2, &[2], 2);
        change(&mut pieces, add(3), 1, &[1, 3], 1);
        let now = History::of(&pieces, &read(&pieces)).unwrap();
        let named = Secrets::new(&team, 3);
        let third = Secrets { cause: read(&pieces).applied.iter().rev().find(|applied| matches!(applied.entry.proposal.act, teams::Act::Leave)).unwrap().hash.clone(), ..named.clone() };
        assert_eq!(read(&pieces).state.members.len(), 2);
        let maker = |mine: &Pieces, carried: Option<&History>, home: &Secrets, by: u8| held_maker(mine, &read(mine), carried, home, &did(by), &did(3), &none);
        assert_eq!(maker(&own, Some(&now), &third, 1), Maker::Is(did(1)));
        assert_eq!(maker(&own, Some(&now), &third, 2), Maker::No, "signed by someone who does not make it");
        assert_eq!(maker(&own, None, &third, 1), Maker::No, "nothing says who made it");
        assert_eq!(maker(&own, Some(&now), &Secrets::new(&team, 4), 1), Maker::No);
        assert_eq!(maker(&own, Some(&now), &named, 1), Maker::No, "a third home, for another change than the history says");
        // So does someone whose own history has none of it yet.
        assert_eq!(maker(&before, Some(&now), &third, 1), Maker::Is(did(1)));
        // Where what is sent along takes the history another way, and
        // whoever sent it is out of the team by the one here, it waits.
        let out = |act: teams::Act, signers: &[u8]| {
            let mut pieces = before.clone();
            change(&mut pieces, act, 1, signers, 1);
            pieces
        };
        let (gone, mut other) = (out(teams::Act::Leave, &[1]), out(teams::Act::Remove { member: did(2) }, &[1, 3]));
        let cause = other.entries.last().unwrap().hash();
        // Enough say the other way stands, whichever hash is lower.
        for voucher in [2, 3] {
            let at = T0 + 90_000;
            let number = read(&other).state.number;
            other.heads.push(teams::Head { team: team.clone(), number, head: cause.clone(), signed: sign(voucher, &teams::head_text(&team, number, &cause, &did(voucher), at), at) });
        }
        let home = Secrets { cause: cause.clone(), ..Secrets::new(&team, 2) };
        let mut sent = History::of(&other, &read(&other)).unwrap();
        sent.heads = other.heads.iter().map(head_value).collect();
        assert_eq!(joiner_maker(&sent, &home, &did(3), &none), Some(did(1)));
        assert_eq!(read(&gone.with(&sent)).applied.last().unwrap().hash, cause, "read with it, the history goes the other way");
        assert_eq!(maker(&gone, Some(&sent), &home, 1), Maker::Later, "1 has left, by the history here");
        // A home their own history names needs nothing sent along.
        let mut mine = before.clone();
        change(&mut mine, teams::Act::Leave, 2, &[2], 2);
        let second = Secrets { cause: read(&mine).applied.last().unwrap().hash.clone(), ..Secrets::new(&team, 2) };
        // 2 went by themselves, so whoever of the two left sorts first makes it.
        let first = [did(1), did(3)].into_iter().min().unwrap();
        assert_eq!(maker(&mine, None, &second, 1), Maker::Is(first), "read from their own");
    }
}
