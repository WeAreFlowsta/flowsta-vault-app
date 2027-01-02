//! A team's secrets: used, never seen.
//!
//! A team keeps a secret (a deploy key, a token) in its home. Who may use
//! it is in the team's agreement, as two powers under an app id no
//! registered app can have: `app:secrets:<name>:use` and
//! `app:secrets:<name>:set`. So a secret is added to a team as an app is,
//! paused as a tool is, and held by role like any other power.
//!
//! The value is sealed a second time, to each identity that holds one of
//! those powers when it is set: every member's Vault holds the piece, and
//! only those named open the value. Someone given the power later is
//! handed the value by the Vault of anyone who can open it; someone who
//! loses the power is left out of the next writing, and the secret then
//! says it was shared with someone who can no longer use it.
//!
//! This module is the arithmetic: what a secret's piece is, how it is
//! signed, sealed, opened and read. `team_home` keeps the pieces.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use flowsta_teams as teams;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The app id a team's secrets go by in its agreement. An app registers
/// under an id Flowsta gives it, which is never this bare word.
pub(crate) const APP: &str = "secrets";
/// A value holds this many bytes at most.
pub(crate) const VALUE_MAX: usize = 64 * 1024;
/// How long a value nobody changed stands before those who can set it are
/// reminded, for the months the team's agreement says. None: nobody is.
pub(crate) fn old_after_ms(months: u32) -> Option<u64> {
    (months > 0).then(|| u64::from(months) * 365 * 24 * 60 * 60 * 1000 / 12)
}
/// A command line is kept in the record up to this many characters.
pub(crate) const COMMAND_MAX: usize = 500;

/// A secret's name: what the agreement's powers can carry.
pub(crate) fn name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 40 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The power to use a secret in a program.
pub(crate) fn use_power(name: &str) -> String {
    format!("app:{APP}:{name}:use")
}

/// The power to set or replace a secret's value.
pub(crate) fn set_power(name: &str) -> String {
    format!("app:{APP}:{name}:set")
}

/// What an agreement says of a secret: of using it, or of setting its
/// value. Its sentences take no underscore, so the name is said with hyphens.
pub(crate) fn says(name: &str, setting: bool) -> String {
    let said = name.replace('_', "-");
    if setting { format!("Set the secret {said}") } else { format!("Use the secret {said} in a program") }
}

/// The words this Vault writes for a power of secrets. None for any other:
/// these are its own words, and nobody else's stand in their place.
pub(crate) fn said(power: &str) -> Option<String> {
    let (name, does) = power.strip_prefix(&format!("app:{APP}:"))?.split_once(':')?;
    match does {
        "use" | "set" if name_ok(name) => Some(says(name, does == "set")),
        _ => None,
    }
}

/// The identities that hold a secret's value now: those who may use it or
/// set it. Sorted, each once.
///
/// Never someone who came in through the team's link and has been given
/// no role since: whoever holds the link would hold every secret their
/// joining role names.
pub(crate) fn holders(state: &teams::State, name: &str, now: u64) -> Vec<String> {
    let (using, setting) = (use_power(name), set_power(name));
    let mut out: Vec<String> = state.members.iter().filter(|member| member.kind != teams::Kind::ByLink).filter(|member| state.membership(&member.did, now).is_some_and(|m| m.app_may.contains(&using) || m.app_may.contains(&setting))).map(|member| member.did.clone()).collect();
    out.sort();
    out.dedup();
    out
}

/// True when the agreement gives this member the power through a role
/// they hold, whether or not its tool is paused at the moment: a pause
/// stops a secret being used, and does not unwrite who set it.
pub(crate) fn holds(state: &teams::State, did: &str, power: &str) -> bool {
    !state.ended && state.members.iter().any(|member| member.did == did && member.kind != teams::Kind::ByLink && !state.is_suspended(did) && member.roles.iter().any(|role| state.rules.app_may(role).iter().any(|held| held == power)))
}

/// A writing dated further ahead than this is not read yet.
const CLOCK_AHEAD_MS: u64 = 10 * 60 * 1000;
/// Pieces of one kind are read up to this many: each costs a signature check.
const PIECES_READ_MAX: usize = 20_000;

/// True when this identity may do `power` in the team now.
pub(crate) fn may(state: &teams::State, did: &str, power: &str, now: u64) -> bool {
    state.membership(did, now).is_some_and(|m| m.kind != teams::Kind::ByLink && m.app_may.iter().any(|held| held == power))
}

fn sha(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

/// What stands for a value without telling it: only someone who opened
/// the value knows the salt, so nobody else can try guesses against this.
fn commitment(salt: &[u8; 32], value: &[u8]) -> String {
    hex::encode(sha(&[b"flowsta-team-secret-commit:v1", salt, value]))
}

/// What is sealed to one holder: the value, and what ties it to its secret.
fn box_plain(team: &str, name: &str, version: u64, salt: &[u8; 32], value: &[u8]) -> Vec<u8> {
    json!({ "team": team, "name": name, "version": version, "salt": B64.encode(salt), "value": B64.encode(value) }).to_string().into_bytes()
}

/// A value opened from a box, with the salt that proves it.
pub(crate) struct Opened {
    pub salt: [u8; 32],
    pub value: Vec<u8>,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.value.fill(0);
        self.salt.fill(0);
    }
}

/// What the setter signs: the secret, its version, what its value commits
/// to, and exactly who it was sealed to.
fn set_text(team: &str, name: &str, version: u64, commit: &str, removed: bool, boxes: &[(String, String)]) -> String {
    let mut all = Sha256::new();
    for (did, sealed) in boxes {
        all.update(sha(&[did.as_bytes(), sealed.as_bytes()]));
    }
    format!("flowsta-team-secret:v1:{team}:{name}:{version}:{commit}:{}:{}", if removed { "removed" } else { "set" }, hex::encode(all.finalize()))
}

/// What someone who hands the value on signs.
fn share_text(team: &str, name: &str, version: u64, to: &str, sealed: &str, by: &str, at: u64) -> String {
    format!("flowsta-team-secret-share:v1:{team}:{name}:{version}:{to}:{}:{by}:{at}", hex::encode(sha(&[sealed.as_bytes()])))
}

/// What someone who used a secret signs.
fn used_text(team: &str, name: &str, version: u64, command: &str, by: &str, at: u64) -> String {
    format!("flowsta-team-secret-used:v1:{team}:{name}:{version}:{}:{by}:{at}", hex::encode(sha(&[command.as_bytes()])))
}

fn seal_for(did: &str, plain: &[u8]) -> Result<String, String> {
    let key = flowsta_agreements::did_key(did).ok_or("One of the people who may use this secret has an id that does not read.")?;
    crate::delivery::seal_to(&key, plain).map(|sealed| B64.encode(sealed))
}

/// A secret as its setter writes it: a new value sealed to each holder,
/// or, with no value, the word that the secret is removed.
pub(crate) fn make(team: &str, name: &str, value: Option<&[u8]>, to: &[String], at: u64, sign: impl Fn(&str) -> Result<teams::Signature, String>) -> Result<Value, String> {
    if !name_ok(name) {
        return Err("A secret's name is up to 40 small letters, digits and underscores.".into());
    }
    let (commit, boxes) = match value {
        Some(value) => {
            if value.is_empty() || value.len() > VALUE_MAX {
                return Err("A secret's value is between 1 byte and 64 KB.".into());
            }
            let mut salt = [0u8; 32];
            rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut salt);
            let mut plain = box_plain(team, name, at, &salt, value);
            let boxes = to.iter().map(|did| seal_for(did, &plain).map(|sealed| (did.clone(), sealed))).collect::<Result<Vec<_>, _>>();
            plain.fill(0);
            let commit = commitment(&salt, value);
            salt.fill(0);
            (commit, boxes?)
        }
        None => (String::new(), Vec::new()),
    };
    let signed = sign(&set_text(team, name, at, &commit, value.is_none(), &boxes))?;
    Ok(json!({ "team": team, "name": name, "version": at, "commit": commit, "removed": value.is_none(), "boxes": boxes.iter().map(|(did, sealed)| json!({ "to": did, "sealed": sealed })).collect::<Vec<_>>(), "signed": signed.to_value() }))
}

/// The value handed on to one more holder, by someone who opened it.
pub(crate) fn share(secret: &Secret, opened: &Opened, to: &str, by: &str, at: u64, sign: impl Fn(&str) -> Result<teams::Signature, String>) -> Result<Value, String> {
    let mut plain = box_plain(&secret.team, &secret.name, secret.version, &opened.salt, &opened.value);
    let sealed = seal_for(to, &plain);
    plain.fill(0);
    let sealed = sealed?;
    let signed = sign(&share_text(&secret.team, &secret.name, secret.version, to, &sealed, by, at))?;
    Ok(json!({ "team": secret.team, "name": secret.name, "version": secret.version, "to": to, "sealed": sealed, "signed": signed.to_value() }))
}

/// The record of one use: who, which secret, when, and the command as it
/// was approved. Never the value, never what the program printed.
pub(crate) fn used(secret: &Secret, command: &str, by: &str, at: u64, sign: impl Fn(&str) -> Result<teams::Signature, String>) -> Result<Value, String> {
    if command.chars().count() > COMMAND_MAX {
        return Err("This command is too long to put on the team's record.".into());
    }
    let signed = sign(&used_text(&secret.team, &secret.name, secret.version, command, by, at))?;
    Ok(json!({ "team": secret.team, "name": secret.name, "version": secret.version, "command": command, "signed": signed.to_value() }))
}

/// One of a team's secrets as it stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Secret {
    pub team: String,
    pub name: String,
    /// When it was set (unix ms): the later writing stands.
    pub version: u64,
    pub set_by: String,
    pub commit: String,
    /// Each identity the value is sealed to, with its box: the setter's
    /// own, then any handed on since.
    pub boxes: Vec<(String, String)>,
}

impl Secret {
    /// The value, for an identity it was sealed to. `None` when no box of
    /// theirs opens to the value the setter committed to.
    pub(crate) fn open(&self, me: &str, identity_seed: &[u8; 32]) -> Option<Opened> {
        self.boxes.iter().filter(|(to, _)| to == me).find_map(|(_, sealed)| {
            let mut plain = crate::delivery::open_sealed(identity_seed, &B64.decode(sealed).ok()?)?;
            let read: Option<Value> = serde_json::from_slice(&plain).ok();
            plain.fill(0);
            let mut read = read?;
            // Out of what was read, and blanked once it is decoded.
            let mut written = match read.get_mut("value")?.take() {
                Value::String(written) => written.into_bytes(),
                _ => return None,
            };
            let value = B64.decode(&written);
            written.fill(0);
            let mut opened = Opened { salt: [0; 32], value: value.ok()? };
            if read.get("team")?.as_str()? != self.team || read.get("name")?.as_str()? != self.name || read.get("version")?.as_u64()? != self.version {
                return None;
            }
            opened.salt = B64.decode(read.get("salt")?.as_str()?).ok()?.try_into().ok()?;
            (commitment(&opened.salt, &opened.value) == self.commit).then_some(opened)
        })
    }

    /// Whether this identity holds the value, for a list: a value seen to
    /// open once is not opened again each time the list is read.
    pub(crate) fn held(&self, me: &str, identity_seed: &[u8; 32]) -> bool {
        static SEEN: std::sync::Mutex<Vec<[u8; 32]>> = std::sync::Mutex::new(Vec::new());
        let mut mark = sha2::Sha256::new();
        for part in [self.team.as_str(), self.name.as_str(), &self.version.to_string(), self.commit.as_str(), me] {
            mark.update((part.len() as u64).to_le_bytes());
            mark.update(part.as_bytes());
        }
        let mark: [u8; 32] = mark.finalize().into();
        if SEEN.lock().unwrap().contains(&mark) {
            return true;
        }
        let opens = self.open(me, identity_seed).is_some();
        if opens {
            let mut seen = SEEN.lock().unwrap();
            if seen.len() >= 4096 {
                seen.clear();
            }
            seen.push(mark);
        }
        opens
    }

    /// Who the value is sealed to, each once.
    pub(crate) fn sealed_to(&self) -> Vec<String> {
        let mut out: Vec<String> = self.boxes.iter().map(|(to, _)| to.clone()).collect();
        out.sort();
        out.dedup();
        out
    }
}

/// One use, as read from the record.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Used {
    pub name: String,
    pub by: String,
    pub at: u64,
    pub command: String,
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn signature(value: &Value) -> Option<teams::Signature> {
    teams::Signature::from_value(value.get("signed")?).ok()
}

/// A team's secrets as they stand, from every piece its home holds.
///
/// For each name the latest writing counts whose signer may set that
/// secret now and whose signature holds; one that says "removed" takes the
/// name away. A hand-on counts when whoever signed it holds the value's
/// powers now and it is for someone who does too: what it holds is only
/// believed once it opens to the value the setter committed to.
pub(crate) fn read(team: &teams::State, set: &[Value], shared: &[Value], now: u64, records: &impl flowsta_certificates::Records) -> Vec<Secret> {
    let mut latest: Vec<(Secret, bool)> = Vec::new();
    for piece in set.iter().take(PIECES_READ_MAX) {
        let Some(secret) = read_set(team, piece, now, records) else { continue };
        match latest.iter_mut().find(|(have, _)| have.name == secret.0.name) {
            // Two writings in the same millisecond: every Vault picks the same one.
            Some(have) if (have.0.version, &have.0.commit) < (secret.0.version, &secret.0.commit) => *have = secret,
            Some(_) => {}
            None => latest.push(secret),
        }
    }
    let mut out: Vec<Secret> = latest.into_iter().filter(|(_, removed)| !removed).map(|(secret, _)| secret).collect();
    for piece in shared.iter().take(PIECES_READ_MAX) {
        let (Some(name), Some(to), Some(sealed), Some(version), Some(signed)) = (text(piece, "name"), text(piece, "to"), text(piece, "sealed"), piece.get("version").and_then(Value::as_u64), signature(piece)) else { continue };
        let Some(secret) = out.iter_mut().find(|secret| secret.name == name && secret.version == version) else { continue };
        if text(piece, "team") != Some(team.team.as_str()) || sealed.len() > VALUE_MAX * 2 {
            continue;
        }
        let holding = holders(team, name, now);
        if !holding.contains(&signed.signer) || !holding.iter().any(|did| did == to) || secret.boxes.iter().any(|(have, box_)| have == to && box_ == sealed) {
            continue;
        }
        if team.counts(&signed, &share_text(&team.team, name, version, to, sealed, &signed.signer, signed.at), records).is_ok() {
            secret.boxes.push((to.to_string(), sealed.to_string()));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn read_set(team: &teams::State, piece: &Value, now: u64, records: &impl flowsta_certificates::Records) -> Option<(Secret, bool)> {
    let (name, commit, version, removed, signed) = (text(piece, "name")?, text(piece, "commit")?, piece.get("version")?.as_u64()?, piece.get("removed")?.as_bool()?, signature(piece)?);
    if text(piece, "team")? != team.team || !name_ok(name) || signed.at != version || version > now.saturating_add(CLOCK_AHEAD_MS) {
        return None;
    }
    let boxes: Vec<(String, String)> = piece.get("boxes")?.as_array()?.iter().filter_map(|one| Some((text(one, "to")?.to_string(), text(one, "sealed")?.to_string()))).collect();
    if boxes.len() > 500 || !holds(team, &signed.signer, &set_power(name)) {
        return None;
    }
    team.counts(&signed, &set_text(&team.team, name, version, commit, removed, &boxes), records).ok()?;
    Some((Secret { team: team.team.clone(), name: name.to_string(), version, set_by: signed.signer, commit: commit.to_string(), boxes }, removed))
}

/// The uses on record, latest first: each signed by whoever used it.
pub(crate) fn read_used(team: &teams::State, pieces: &[Value], now: u64, records: &impl flowsta_certificates::Records) -> Vec<Used> {
    let mut out: Vec<Used> = pieces
        .iter()
        .take(PIECES_READ_MAX)
        .filter_map(|piece| {
            let (name, command, version, signed) = (text(piece, "name")?, text(piece, "command")?, piece.get("version")?.as_u64()?, signature(piece)?);
            if text(piece, "team")? != team.team || !name_ok(name) || command.chars().count() > COMMAND_MAX || signed.at > now.saturating_add(CLOCK_AHEAD_MS) {
                return None;
            }
            team.counts(&signed, &used_text(&team.team, name, version, command, &signed.signer, signed.at), records).ok()?;
            Some(Used { name: name.to_string(), by: signed.signer, at: signed.at, command: command.to_string() })
        })
        .collect();
    out.sort_by(|a, b| b.at.cmp(&a.at).then(a.by.cmp(&b.by)));
    out.dedup();
    out
}

/// Where a secret stands against who may hold it now: who is still to be
/// handed the value, and who holds it and may no longer use it.
pub(crate) fn standing(team: &teams::State, secret: &Secret, now: u64) -> (Vec<String>, Vec<String>) {
    let (holding, sealed_to) = (holders(team, &secret.name, now), secret.sealed_to());
    (holding.iter().filter(|did| !sealed_to.contains(did)).cloned().collect(), sealed_to.into_iter().filter(|did| !holding.contains(did)).collect())
}

/// Whether two values are one, whatever line end a file left on either.
pub(crate) fn same_value(one: &[u8], other: &[u8]) -> bool {
    one.trim_ascii_end() == other.trim_ascii_end()
}

/// The value blanked out of what a program printed: as it is, and as
/// base64, the way it most often comes out again.
pub(crate) fn blank(output: &[u8], value: &[u8]) -> Vec<u8> {
    const BLANK: &[u8] = b"[secret]";
    let trimmed = value.strip_suffix(b"\n").unwrap_or(value);
    let mut needles: Vec<Vec<u8>> = vec![value.to_vec(), trimmed.to_vec(), B64.encode(value).into_bytes(), B64.encode(trimmed).into_bytes()];
    needles.retain(|needle| needle.len() >= 4);
    needles.sort_by_key(|needle| std::cmp::Reverse(needle.len()));
    needles.dedup();
    let mut out = Vec::with_capacity(output.len());
    let mut at = 0;
    'next: while at < output.len() {
        for needle in &needles {
            if output[at..].starts_with(needle) {
                out.extend_from_slice(BLANK);
                at += needle.len();
                continue 'next;
            }
        }
        out.push(output[at]);
        at += 1;
    }
    // Output cut off part-way through the value: the part that is there goes too.
    let cut = (1..=out.len()).rev().find(|keep| {
        let tail = &out[out.len() - keep..];
        *keep >= 4 && needles.iter().any(|needle| needle.len() > tail.len() && needle.starts_with(tail))
    });
    if let Some(keep) = cut {
        out.truncate(out.len() - keep);
        out.extend_from_slice(BLANK);
    }
    out
}

// ── Running a program with a secret ─────────────────────────────────────

/// What a program run with a secret gave back: never the value.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub(crate) struct RunOut {
    /// The program's exit code; `None` when it was stopped (a signal, or
    /// its time ran out).
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    /// What it printed, the value blanked out, each up to `OUTPUT_MAX`.
    pub stdout: String,
    pub stderr: String,
    /// True when more was printed than is handed back.
    pub cut_short: bool,
}

/// A program's output is handed back up to this many bytes per stream.
pub(crate) const OUTPUT_MAX: usize = 1024 * 1024;
/// A program runs this long at most, and for this long when nothing is said.
pub(crate) const RUN_MAX_SECS: u64 = 60 * 60;
pub(crate) const RUN_DEFAULT_SECS: u64 = 10 * 60;

/// What a run is asked with, checked: the program by its full path,
/// where it runs, the name the value goes under, and the few variables
/// the caller sets. The person is shown every one of these.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub command: Vec<String>,
    pub cwd: std::path::PathBuf,
    pub env_name: String,
    pub env: Vec<(String, String)>,
    pub secs: u64,
}

/// The name of an environment variable.
pub(crate) fn env_name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && !name.as_bytes()[0].is_ascii_digit()
}

/// A variable that changes which code a program loads or runs: a caller
/// never sets one, since the person would approve one program and get another.
fn changes_what_runs(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["LD_", "DYLD_", "PYTHON", "GIT_", "NODE_", "RUBY", "PERL", "BASH_", "NPM_", "JAVA_", "_JAVA"].iter().any(|start| name.starts_with(start))
        || ["PATH", "ENV", "IFS", "SHELL", "HOME", "EDITOR", "VISUAL", "PAGER", "CDPATH", "PROMPT_COMMAND", "SSH_ASKPASS", "CLASSPATH"].contains(&name.as_str())
        || name.ends_with("_OPTIONS")
        || name.ends_with("_OPTS")
        || name.ends_with("_COMMAND")
        || name.ends_with("PATH")
}

/// Where programs are looked for: this Vault's own list, with the usual
/// places after it. Never the caller's.
fn search_path() -> std::ffi::OsString {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).filter(|dir| dir.is_absolute()).collect()).unwrap_or_default();
    #[cfg(unix)]
    for usual in ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin"] {
        if !dirs.iter().any(|dir| dir == std::path::Path::new(usual)) {
            dirs.push(usual.into());
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The program's full path: as given when it names a file (from the
/// folder it runs in), else the first of that name where programs are
/// looked for.
fn program_path(program: &str, cwd: &std::path::Path) -> Option<std::path::PathBuf> {
    let found = if program.contains(['/', '\\']) {
        cwd.join(program)
    } else {
        let names: Vec<String> = if cfg!(windows) && std::path::Path::new(program).extension().is_none() { ["exe", "cmd", "bat"].iter().map(|ext| format!("{program}.{ext}")).collect() } else { vec![program.to_string()] };
        std::env::split_paths(&search_path()).flat_map(|dir| names.iter().map(move |name| dir.join(name)).collect::<Vec<_>>()).find(|path| path.is_file())?
    };
    let full = found.canonicalize().ok().filter(|path| path.is_file())?;
    // Windows gives the long form of a path; a person reads the plain one.
    #[cfg(windows)]
    if let Some(plain) = full.to_str().and_then(|text| text.strip_prefix(r"\\?\")).filter(|rest| !rest.starts_with("UNC\\")) {
        return Some(plain.into());
    }
    Some(full)
}

/// One word of a command as a person reads it: plain when it is plain,
/// else quoted with anything that could hide or reorder text spelled out.
fn shown_word(word: &str) -> String {
    let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if plain {
        return word.to_string();
    }
    let mut out = String::from("\"");
    for c in word.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            other => out.extend(other.escape_unicode()),
        }
    }
    out.push('"');
    out
}

impl Run {
    /// Reads and checks a request. `env_name` defaults to the secret's
    /// name in capitals.
    pub(crate) fn read(secret: &str, body: &Value) -> Result<Run, String> {
        let mut command: Vec<String> = body.get("command").and_then(Value::as_array).map(|all| all.iter().filter_map(|one| one.as_str().map(str::to_string)).collect()).unwrap_or_default();
        if command.is_empty() || command.len() > 256 || command.iter().any(|part| part.contains('\0')) || command[0].is_empty() || body.get("command").and_then(Value::as_array).map(Vec::len) != Some(command.len()) {
            return Err("Give the command as a list: the program, then each of its arguments.".into());
        }
        let cwd = std::path::PathBuf::from(body.get("cwd").and_then(Value::as_str).unwrap_or(""));
        let cwd = cwd.canonicalize().ok().filter(|dir| cwd.is_absolute() && dir.is_dir()).ok_or("Give the folder to run in, as a full path to a folder that exists.")?;
        command[0] = program_path(&command[0], &cwd).ok_or_else(|| format!("No program called {} was found.", shown_word(&command[0])))?.to_string_lossy().into_owned();
        let env_name = body.get("env_name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| secret.to_ascii_uppercase());
        if !env_name_ok(&env_name) || changes_what_runs(&env_name) {
            return Err("The name the secret goes under is letters, digits and underscores, does not start with a digit, and is not one a program reads to decide what to run.".into());
        }
        let env: Vec<(String, String)> = match body.get("env") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Object(all)) if all.len() <= 20 => all
                .iter()
                .map(|(name, value)| match value.as_str().filter(|value| value.len() <= 1024 && !value.contains('\0')) {
                    Some(value) if env_name_ok(name) && !changes_what_runs(name) && *name != env_name => Ok((name.clone(), value.to_string())),
                    _ => Err(format!("The variable {} cannot be set for a program run with a secret.", shown_word(name))),
                })
                .collect::<Result<_, _>>()?,
            _ => return Err("Give 20 variables at most, as names and values.".into()),
        };
        let secs = body.get("timeout_secs").and_then(Value::as_u64).unwrap_or(RUN_DEFAULT_SECS).clamp(1, RUN_MAX_SECS);
        let run = Run { command, cwd, env_name, env, secs };
        // What cannot be shown whole and kept whole on the record is not run.
        if run.line().chars().count() > COMMAND_MAX {
            return Err(format!("This command is longer than {COMMAND_MAX} characters. Put it in a script and run that."));
        }
        Ok(run)
    }

    /// The command as the person is shown it and the record keeps it: any
    /// variables the caller sets, then the program and its arguments.
    pub(crate) fn line(&self) -> String {
        self.env.iter().map(|(name, value)| format!("{name}={}", shown_word(value))).chain(self.command.iter().map(|part| shown_word(part))).collect::<Vec<_>>().join(" ")
    }
}

/// Stops everything a run started, when the run is over or given up on.
struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.0 {
            // SAFETY: a plain signal to the group this run made for its program.
            unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
        }
    }
}

/// On Windows a program and everything it starts are held in one job:
/// when the job is let go, all of it is stopped.
#[cfg(windows)]
struct Job(isize);

#[cfg(windows)]
impl Job {
    fn holding(process: std::os::windows::io::RawHandle) -> Option<Job> {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE};
        // SAFETY: a job made here, set with a zeroed structure of its own
        // size, and given a process this run has just started and still holds.
        unsafe {
            let job: HANDLE = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::addr_of!(limits).cast(), std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
            if set == 0 || AssignProcessToJobObject(job, process as HANDLE) == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Job(job as isize))
        }
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        // SAFETY: the job this run made, ended and let go once.
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0 as HANDLE, 1);
            CloseHandle(self.0 as HANDLE);
        }
    }
}

/// What one stream printed so far, and whether more came than is kept.
type Printed = std::sync::Arc<std::sync::Mutex<(Vec<u8>, bool)>>;

async fn read_capped(mut from: impl tokio::io::AsyncRead + Unpin, into: Printed) {
    use tokio::io::AsyncReadExt;
    // The value could straddle the cap: read a little past it, blank, then cut.
    let mut buffer = [0u8; 8192];
    loop {
        match from.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut kept = into.lock().unwrap();
                if kept.0.len() < OUTPUT_MAX + VALUE_MAX * 2 {
                    kept.0.extend_from_slice(&buffer[..n]);
                } else {
                    // Read on, so the program is never stopped by a full pipe.
                    kept.1 = true;
                }
            }
        }
    }
}

/// Starts the program with the value under its name, waits for it, and
/// gives back how it ended and what it printed with the value blanked.
/// The value goes to the program's environment and nowhere else.
pub(crate) async fn run(run: &Run, value: &[u8]) -> Result<RunOut, String> {
    let text = std::str::from_utf8(value).ok().filter(|text| !text.contains('\0')).ok_or("This secret's value is not text, so it cannot be handed to a program by name.")?;
    let mut command = tokio::process::Command::new(&run.command[0]);
    // No console window of its own on Windows (CREATE_NO_WINDOW).
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    // A plain environment of this Vault's own, the few variables the
    // person was shown, and the secret last.
    command.args(&run.command[1..]).current_dir(&run.cwd).env_clear();
    for keep in ["HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "TERM", "TMPDIR", "TZ", "SYSTEMROOT", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "COMSPEC", "PATHEXT"] {
        if let Some(value) = std::env::var_os(keep) {
            command.env(keep, value);
        }
    }
    command.env("PATH", search_path()).envs(run.env.iter().map(|(name, value)| (name.as_str(), value.as_str()))).env(&run.env_name, text);
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    // Its own group, so stopping it stops what it started too.
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command.spawn().map_err(|e| format!("The program could not be started: {e}"))?;
    // However this ends (the caller hangs up, the time runs out, the
    // program exits and leaves something behind), its group is stopped.
    let _group = Group(child.id());
    // Without the job a timeout would stop only the top program: do not run at all.
    #[cfg(windows)]
    let _job = match child.raw_handle().and_then(Job::holding) {
        Some(job) => job,
        None => {
            let _ = child.start_kill();
            return Err("The program could not be held so that it can be stopped. Nothing was run.".into());
        }
    };
    let (out, err) = (child.stdout.take().ok_or("no output")?, child.stderr.take().ok_or("no output")?);
    let (out_kept, err_kept): (Printed, Printed) = Default::default();
    let reading = tokio::spawn({
        let (out_kept, err_kept) = (out_kept.clone(), err_kept.clone());
        async move { tokio::join!(read_capped(out, out_kept), read_capped(err, err_kept)) }
    });
    let ended = tokio::time::timeout(std::time::Duration::from_secs(run.secs), child.wait()).await;
    let (exit_code, timed_out) = match ended {
        Ok(status) => (status.map_err(|e| e.to_string())?.code(), false),
        Err(_) => {
            let _ = child.kill().await;
            (None, true)
        }
    };
    // Something the program started may hold the pipes open after it
    // ends: what was printed so far is what is handed back.
    let mut reading = reading;
    if tokio::time::timeout(std::time::Duration::from_secs(3), &mut reading).await.is_err() {
        reading.abort();
    }
    let take = |kept: &Printed| std::mem::take(&mut *kept.lock().unwrap());
    let ((out, out_more), (err, err_more)) = (take(&out_kept), take(&err_kept));
    let shown = |bytes: &[u8]| {
        // Cut first, then blank: a value the cut goes through is blanked as a cut-off tail.
        let blanked = blank(&bytes[..bytes.len().min(OUTPUT_MAX)], value);
        (String::from_utf8_lossy(&blanked).into_owned(), bytes.len() > OUTPUT_MAX)
    };
    let ((stdout, out_cut), (stderr, err_cut)) = (shown(&out), shown(&err));
    Ok(RunOut { exit_code, timed_out, stdout, stderr, cut_short: out_more || err_more || out_cut || err_cut })
}

/// How many standing yeses are held at once; the oldest goes first.
const STANDING_MAX: usize = 50;
/// The most that is read to mark a command's program and files. Past it
/// there is no standing yes: the person is asked each time.
const STANDING_FILES_MAX: u64 = 256 * 1024 * 1024;

impl Run {
    /// The mark of this exact ask: who, which team and secret, which tool,
    /// every word of the command, the folder, the variables, and the
    /// writing of the secret it is, and the
    /// contents of the program and of every file a word names. Anything
    /// different is another mark. `None` when a file cannot be read or
    /// there is too much to read.
    pub(crate) fn mark(&self, identity: &str, team: &str, secret: &str, value: &str, app: &str, origin: &str) -> Option<[u8; 32]> {
        fn put(all: &mut Sha256, bytes: &[u8]) {
            all.update((bytes.len() as u64).to_le_bytes());
            all.update(bytes);
        }
        let mut all = Sha256::new();
        put(&mut all, b"flowsta-secret-standing:v1");
        // `value` is the commitment of the secret as it was set: set anew, it is another ask.
        for text in [identity, team, secret, value, app, origin, &self.env_name, &self.cwd.to_string_lossy()] {
            put(&mut all, text.as_bytes());
        }
        all.update(self.secs.to_le_bytes());
        all.update((self.command.len() as u64).to_le_bytes());
        for word in &self.command {
            put(&mut all, word.as_bytes());
        }
        all.update((self.env.len() as u64).to_le_bytes());
        for (name, value) in &self.env {
            put(&mut all, name.as_bytes());
            put(&mut all, value.as_bytes());
        }
        let mut left = STANDING_FILES_MAX;
        for (at, word) in self.command.iter().enumerate() {
            // A word, or what follows `=` in one (`--config=deploy.yml`), that names a file.
            let mut named = vec![word.as_str()];
            named.extend(word.split_once('=').map(|(_, after)| after));
            for name in named {
                if name.is_empty() || name.len() > 4096 || name.contains('\0') {
                    continue;
                }
                let path = self.cwd.join(name);
                let Ok(about) = std::fs::metadata(&path) else { continue };
                if !about.is_file() {
                    continue;
                }
                left = left.checked_sub(about.len())?;
                let mut file = std::fs::File::open(&path).ok()?;
                let mut one = Sha256::new();
                let read = std::io::copy(&mut std::io::Read::take(&mut file, about.len() + 1), &mut one).ok()?;
                if read != about.len() {
                    return None;
                }
                all.update((at as u64).to_le_bytes());
                put(&mut all, name.as_bytes());
                put(&mut all, &one.finalize());
            }
        }
        Some(all.finalize().into())
    }
}

/// A yes that stands for as long as the team's agreement says: the same ask runs without the window.
#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct Standing {
    /// The mark of the ask it covers, in hex.
    pub id: String,
    #[serde(skip)]
    pub identity: String,
    pub team: String,
    pub secret: String,
    pub app_name: String,
    pub command: String,
    pub cwd: String,
    /// When it ends (unix ms).
    pub until: u64,
    /// When it was given, by a clock that cannot be set back.
    #[serde(skip)]
    pub given: std::time::Instant,
    /// How long it stands from then.
    #[serde(skip)]
    pub lasts: std::time::Duration,
    /// Whose yes it is (`programs::asker_key`): it ends with the connection.
    #[serde(skip)]
    pub asker: String,
}

impl Standing {
    /// Whether it was given less than `most` ago, by either clock.
    fn within(&self, most: std::time::Duration, now: u64, at: std::time::Instant) -> bool {
        let given = self.until.saturating_sub(self.lasts.as_millis() as u64);
        at.saturating_duration_since(self.given) < most && u128::from(now.saturating_sub(given)) < most.as_millis()
    }
}

/// The standing yeses of this Vault: in memory only, so closing the Vault
/// ends them all, and so does locking it.
#[derive(Default)]
pub(crate) struct Standings(Vec<Standing>);

impl Standings {
    /// Lets go of every one whose time is over, by either clock: the wall
    /// clock counts the time a computer sleeps, the other cannot be set back.
    fn live(&mut self, now: u64, at: std::time::Instant) {
        self.0.retain(|one| now < one.until && at.saturating_duration_since(one.given) < one.lasts);
    }

    /// Whether a yes covers this ask. `most` is how long the team's
    /// agreement has one stand now: a yes given under a longer rule ends
    /// with the shorter one.
    pub(crate) fn covers(&mut self, id: &str, most: std::time::Duration, now: u64, at: std::time::Instant) -> bool {
        self.live(now, at);
        self.0.iter().any(|one| one.id == id && one.within(most, now, at))
    }

    pub(crate) fn add(&mut self, standing: Standing, now: u64, at: std::time::Instant) {
        self.live(now, at);
        self.0.retain(|one| one.id != standing.id);
        if self.0.len() >= STANDING_MAX {
            self.0.remove(0);
        }
        self.0.push(standing);
    }

    pub(crate) fn of(&mut self, identity: &str, team: &str, now: u64, at: std::time::Instant) -> Vec<Standing> {
        self.live(now, at);
        self.0.iter().filter(|one| one.identity == identity && one.team == team).cloned().collect()
    }

    pub(crate) fn stop(&mut self, id: &str) {
        self.0.retain(|one| one.id != id);
    }

    pub(crate) fn stop_from(&mut self, asker: &str) {
        self.0.retain(|one| one.asker != asker);
    }
}

pub(crate) fn minutes_of(minutes: u32) -> std::time::Duration {
    std::time::Duration::from_secs(u64::from(minutes) * 60)
}

static STANDING: std::sync::Mutex<Standings> = std::sync::Mutex::new(Standings(Vec::new()));
/// Requests the person answered with "don't ask again for now", until the route reads them.
static WISHES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn standing_covers(id: &str, minutes: u32) -> bool {
    STANDING.lock().unwrap().covers(id, minutes_of(minutes), crate::agreements::now_ms(), std::time::Instant::now())
}

pub(crate) fn standing_add(standing: Standing) {
    STANDING.lock().unwrap().add(standing, crate::agreements::now_ms(), std::time::Instant::now());
}

pub(crate) fn standing_of(identity: &str, team: &str) -> Vec<Standing> {
    STANDING.lock().unwrap().of(identity, team, crate::agreements::now_ms(), std::time::Instant::now())
}

pub(crate) fn standing_stop(id: &str) {
    STANDING.lock().unwrap().stop(id);
}

/// Every standing yes of one app or program ends: it is no longer connected.
pub(crate) fn standing_stop_from(asker: &str) {
    STANDING.lock().unwrap().stop_from(asker);
}

/// Every standing yes ends: the Vault is locked.
pub(crate) fn standing_clear() {
    STANDING.lock().unwrap().0.clear();
    WISHES.lock().unwrap().clear();
}

/// The person answered request `id` with "don't ask for an hour".
pub(crate) fn standing_wish(id: &str) {
    let mut wishes = WISHES.lock().unwrap();
    if wishes.len() >= 20 {
        wishes.remove(0);
    }
    wishes.push(id.to_string());
}

/// Whether request `id` was answered so; read once.
pub(crate) fn standing_wished(id: &str) -> bool {
    let mut wishes = WISHES.lock().unwrap();
    let before = wishes.len();
    wishes.retain(|one| one != id);
    wishes.len() != before
}

/// What a program says about where a value comes from, as the person
/// reads it: one line, no control characters, 200 characters at most.
pub(crate) fn hint_line(said: &str) -> String {
    // Control characters, and the marks that reorder or hide text on a line.
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}');
    let line: String = said.chars().map(|c| if hidden(c) { ' ' } else { c }).collect();
    line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

/// What runs without asking in a team now, for its page.
#[tauri::command]
pub(crate) async fn team_secret_standing(team: String, state: tauri::State<'_, std::sync::Arc<crate::commands::AppState>>) -> Result<Vec<Standing>, String> {
    let Some(me) = crate::agreements::me(state.inner()) else { return Ok(Vec::new()) };
    let held = standing_of(&me, &team);
    if held.is_empty() {
        return Ok(held);
    }
    // No longer than the agreement has one stand now.
    let most = minutes_of(crate::team_home::open_team(state.inner(), &team).await?.4.state.rules.lengths.secret_yes_minutes());
    let (now, at) = (crate::agreements::now_ms(), std::time::Instant::now());
    Ok(held.into_iter().filter(|one| one.within(most, now, at)).map(|one| Standing { until: one.until.saturating_sub(one.lasts.saturating_sub(most).as_millis() as u64), ..one }).collect())
}

/// Ends one standing yes: the next run asks again.
#[tauri::command]
pub(crate) fn team_secret_standing_stop(id: String) {
    standing_stop(&id);
}

/// A team's secrets, for its page.
#[tauri::command]
pub(crate) async fn team_secrets_list(team: String, state: tauri::State<'_, std::sync::Arc<crate::commands::AppState>>) -> Result<Vec<crate::team_home::SecretOut>, String> {
    crate::team_home::secrets_out(state.inner(), &team).await
}

/// What naming a secret in the team's agreement would change.
#[tauri::command]
pub(crate) async fn team_secret_preview(team: String, name: String, who: String, state: tauri::State<'_, std::sync::Arc<crate::commands::AppState>>) -> Result<crate::team_home::AppPreview, String> {
    crate::team_home::secret_preview(state.inner(), &team, &name, &who).await
}

/// Names a secret in the team's agreement, as it was shown (`seen`). True
/// when it holds at once.
#[tauri::command]
pub(crate) async fn team_secret_name(team: String, name: String, who: String, seen: String, state: tauri::State<'_, std::sync::Arc<crate::commands::AppState>>) -> Result<bool, String> {
    crate::team_home::secret_name(state.inner(), &team, &name, &who, Some(&seen)).await
}

/// A file picked to be a secret's value, opened to be read: a file itself
/// (not a link to one, a folder, a pipe or a device) of a size a secret can
/// be. Its size is read from the opened file, never from the name again.
fn picked_file(path: &str) -> Result<std::fs::File, String> {
    let unreadable = |_| "That file cannot be read.".to_string();
    // Looked at before it is opened: opening a pipe would wait for its other end.
    let named = std::fs::symlink_metadata(path).map_err(unreadable)?.file_type();
    if named.is_symlink() {
        return Err("That is a link to another file. Pick the file itself.".into());
    }
    if !named.is_file() {
        return Err("That is not a file that can be read as a value.".into());
    }
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let about = file.metadata().map_err(unreadable)?;
    if !about.is_file() {
        return Err("That is not a file that can be read as a value.".into());
    }
    if about.len() > VALUE_MAX as u64 {
        return Err("That file is too large to be a secret here.".into());
    }
    if about.len() == 0 {
        return Err("There is nothing in that to keep.".into());
    }
    Ok(file)
}

/// A picked file as the Vault's window names it, once it is seen to be one
/// a value can be read from: its path on one line, with nothing in it that
/// hides or reorders text.
#[tauri::command]
pub(crate) fn team_secret_file(path: String) -> Result<String, String> {
    picked_file(&path)?;
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}');
    Ok(path.chars().map(|c| if hidden(c) { '\u{FFFD}' } else { c }).collect())
}

/// The value a person gives for a secret: typed, or the contents of a file
/// they picked. Neither means "take it away" to the caller that allows that.
/// What is refused is blanked before it is let go.
pub(crate) fn value_given(value: Option<String>, file: Option<String>) -> Result<Option<Vec<u8>>, String> {
    let mut bytes = match (value, file) {
        (Some(typed), Some(_)) => {
            typed.into_bytes().iter_mut().for_each(|byte| *byte = 0);
            return Err("Type the value or pick a file, not both.".into());
        }
        (Some(typed), None) => typed.into_bytes(),
        (None, Some(path)) => {
            use std::io::Read;
            // No more than a value may be, however the file grows meanwhile.
            let mut bytes = Vec::new();
            let read = picked_file(&path)?.take(VALUE_MAX as u64 + 1).read_to_end(&mut bytes);
            if read.is_err() {
                bytes.iter_mut().for_each(|byte| *byte = 0);
                return Err("That file cannot be read.".into());
            }
            bytes
        }
        (None, None) => return Ok(None),
    };
    let refused = if bytes.is_empty() {
        Some("There is nothing in that to keep.")
    } else if bytes.len() > VALUE_MAX {
        Some("That is too large to be a secret here.")
    } else {
        None
    };
    if let Some(why) = refused {
        bytes.iter_mut().for_each(|byte| *byte = 0);
        return Err(why.into());
    }
    Ok(Some(bytes))
}

/// Sets a secret's value from what was typed or from a file, read as it
/// is; with neither, takes the value away. Gives what to say first where
/// another secret has this value: nothing is set then, until it is asked
/// for `anyway`.
#[tauri::command]
pub(crate) async fn team_secret_set(team: String, name: String, value: Option<String>, file: Option<String>, anyway: Option<bool>, state: tauri::State<'_, std::sync::Arc<crate::commands::AppState>>) -> Result<Option<String>, String> {
    let mut bytes = value_given(value, file)?;
    let done = match bytes.as_deref() {
        Some(value) => crate::team_home::secret_given(state.inner(), &team, &name, value, anyway.unwrap_or(false)).await,
        None => crate::team_home::secret_set(state.inner(), &team, &name, None).await.map(|_| None),
    };
    if let Some(bytes) = bytes.as_mut() {
        bytes.iter_mut().for_each(|byte| *byte = 0);
    }
    done
}

/// The uses of a team's secrets on record, latest first.
#[tauri::command]
pub(crate) async fn team_secret_uses(team: String, state: tauri::State<'_, std::sync::Arc<crate::commands::AppState>>) -> Result<Vec<Value>, String> {
    crate::team_home::secret_uses(state.inner(), &team).await
}

#[cfg(test)]
impl Standings {
    fn clone_for_test(&self) -> Standings {
        Standings(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_value_is_what_was_typed_or_what_a_picked_file_holds() {
        use super::{value_given, VALUE_MAX};
        assert_eq!(value_given(None, None), Ok(None), "neither is no value");
        assert_eq!(value_given(Some("abc".into()), None), Ok(Some(b"abc".to_vec())));
        assert!(value_given(Some(String::new()), None).is_err(), "nothing typed is not a value");
        assert!(value_given(Some("x".repeat(VALUE_MAX + 1)), None).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).to_string_lossy().to_string();
        std::fs::write(path("key"), b"line one\nline two\n").unwrap();
        assert_eq!(value_given(None, Some(path("key"))), Ok(Some(b"line one\nline two\n".to_vec())), "a file is kept as it is, line breaks and all");
        assert!(value_given(Some("abc".into()), Some(path("key"))).is_err(), "typed and picked at once is refused");
        std::fs::write(path("empty"), b"").unwrap();
        assert!(value_given(None, Some(path("empty"))).is_err());
        std::fs::write(path("big"), vec![1u8; VALUE_MAX + 1]).unwrap();
        assert!(value_given(None, Some(path("big"))).is_err());
        assert!(value_given(None, Some(path("missing"))).is_err());
        // Only a file itself: not a link to one, a folder, or a device that never ends.
        assert!(value_given(None, Some(dir.path().to_string_lossy().to_string())).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(path("key"), path("link")).unwrap();
            assert_eq!(value_given(None, Some(path("link"))), Err("That is a link to another file. Pick the file itself.".to_string()));
            assert!(value_given(None, Some("/dev/zero".into())).is_err());
        }
        // As the window names it: nothing that hides or reorders text.
        std::fs::write(path("a\u{202E}b"), b"x").unwrap();
        assert!(!super::team_secret_file(path("a\u{202E}b")).unwrap().contains('\u{202E}'));
        assert!(super::team_secret_file(path("missing")).is_err());
    }

    #[test]
    fn what_a_program_says_about_a_secret_is_one_plain_line() {
        assert_eq!(hint_line("  the hosting page,\n under  API keys\u{7}\t"), "the hosting page, under API keys");
        assert_eq!(hint_line(&"x".repeat(500)).chars().count(), 200);
        assert_eq!(hint_line("\u{1b}[31m"), "[31m");
        assert_eq!(hint_line("your \u{202E}drowssap\u{202C} here\u{200B}"), "your drowssap here");
    }

    use super::*;

    #[test]
    fn a_run_is_read_and_anything_loose_is_refused() {
        let here = std::env::temp_dir();
        let body = |more: Value| {
            let mut body = json!({ "command": ["sh", "--to", "the site"], "cwd": here.to_string_lossy() });
            for (key, value) in more.as_object().unwrap() {
                body[key] = value.clone();
            }
            body
        };
        let run = Run::read("deploy_key", &body(json!({ "command": ["sh", "--to", "the site", "a\u{202e}b"] }))).unwrap();
        // The program is found by this Vault and shown by its full path; a word that could hide text is spelled out.
        let program = std::path::Path::new(&run.command[0]);
        assert!(program.is_absolute() && program.is_file());
        assert_eq!((run.env_name.as_str(), run.secs, run.line()), ("DEPLOY_KEY", RUN_DEFAULT_SECS, format!("{} --to \"the site\" \"a\\u{{202e}}b\"", shown_word(&run.command[0]))));
        let named = Run::read("deploy_key", &body(json!({ "command": ["sh"], "env_name": "TOKEN", "timeout_secs": 999_999, "env": { "AWS_PROFILE": "the site" } }))).unwrap();
        assert_eq!((named.env_name.as_str(), named.secs, named.env.clone()), ("TOKEN", RUN_MAX_SECS, vec![("AWS_PROFILE".to_string(), "the site".to_string())]));
        assert!(named.line().starts_with(&format!("AWS_PROFILE=\"the site\" {}", shown_word(&named.command[0]))), "a variable the caller sets is in what the person reads");
        for bad in [
            json!({ "command": [] }),
            json!({ "command": ["sh", 5] }),
            json!({ "command": "sh -c x" }),
            json!({ "command": [""] }),
            json!({ "command": ["no-such-program-anywhere"] }),
            json!({ "command": ["./deploy.sh"] }),
            json!({ "command": ["sh", "-c", "x".repeat(600)] }),
            json!({ "cwd": "relative/path" }),
            json!({ "cwd": "/no/such/folder/anywhere" }),
            json!({ "env_name": "1X" }),
            json!({ "env_name": "A B" }),
            json!({ "env_name": "LD_PRELOAD" }),
            json!({ "env": [] }),
            json!({ "env": { "PATH": "/tmp/mine" } }),
            json!({ "env": { "LD_PRELOAD": "/tmp/x.so" } }),
            json!({ "env": { "GIT_SSH_COMMAND": "x" } }),
            json!({ "env": { "NODE_OPTIONS": "x" } }),
            json!({ "env": { "BASH_ENV": "x" } }),
            json!({ "env": { "DEPLOY_KEY": "planted" } }),
            json!({ "env": { "N": 5 } }),
        ] {
            assert!(Run::read("deploy_key", &body(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_standing_yes_covers_one_exact_ask_for_an_hour_and_a_changed_file_is_another_ask() {
        let folder = std::env::temp_dir().join(format!("flowsta-standing-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("deploy.sh"), "echo one").unwrap();
        std::fs::write(folder.join("deploy.yml"), "to: site").unwrap();
        // A small stand-in for the program: a test binary can be larger than what is read.
        std::fs::write(folder.join("tool"), "#!/bin/sh").unwrap();
        let program = folder.join("tool").to_string_lossy().to_string();
        let run = |words: &[&str]| Run { command: std::iter::once(program.as_str()).chain(words.iter().copied()).map(String::from).collect(), cwd: folder.clone(), env_name: "DEPLOY_KEY".into(), env: vec![("A".into(), "b".into())], secs: 600 };
        let mark = |run: &Run| run.mark("me", "team", "deploy_key", "v1", "app", "tool://x").unwrap();
        let first = mark(&run(&["deploy.sh", "--config=deploy.yml"]));
        assert_eq!(first, mark(&run(&["deploy.sh", "--config=deploy.yml"])), "the same ask is the same mark");
        // Another word, folder, variable, time, person, team, secret or tool is another ask.
        assert_ne!(first, mark(&run(&["deploy.sh", "--config=deploy.yml", "--force"])));
        assert_ne!(first, mark(&Run { env: vec![("A".into(), "c".into())], ..run(&["deploy.sh", "--config=deploy.yml"]) }));
        assert_ne!(first, mark(&Run { secs: 601, ..run(&["deploy.sh", "--config=deploy.yml"]) }));
        assert_ne!(first, mark(&Run { env_name: "TOKEN".into(), ..run(&["deploy.sh", "--config=deploy.yml"]) }));
        let same = run(&["deploy.sh", "--config=deploy.yml"]);
        for other in [same.mark("you", "team", "deploy_key", "v1", "app", "tool://x"), same.mark("me", "other", "deploy_key", "v1", "app", "tool://x"), same.mark("me", "team", "prod_key", "v1", "app", "tool://x"), same.mark("me", "team", "deploy_key", "v2", "app", "tool://x"), same.mark("me", "team", "deploy_key", "v1", "app2", "tool://x"), same.mark("me", "team", "deploy_key", "v1", "app", "tool://y")] {
            assert_ne!(Some(first), other);
        }
        // A file a word names, changed: another ask. Changed back: the same one again.
        std::fs::write(folder.join("deploy.sh"), "echo two").unwrap();
        assert_ne!(first, mark(&same));
        std::fs::write(folder.join("deploy.sh"), "echo one").unwrap();
        std::fs::write(folder.join("deploy.yml"), "to: elsewhere").unwrap();
        assert_ne!(first, mark(&same), "a file named after an = sign counts too");
        std::fs::write(folder.join("deploy.yml"), "to: site").unwrap();
        assert_eq!(first, mark(&same));
        let _ = std::fs::remove_dir_all(&folder);

        let start = std::time::Instant::now();
        let after = |ms: u64| start + std::time::Duration::from_millis(ms);
        const HOUR: u64 = 60 * 60 * 1000;
        let hour = minutes_of(60);
        let standing = |id: &str, team: &str, given_ms: u64| Standing { id: id.into(), identity: "me".into(), team: team.into(), secret: "deploy_key".into(), app_name: "Tool".into(), command: "x".into(), cwd: "/".into(), until: 1_000_000 + given_ms + HOUR, given: after(given_ms), lasts: minutes_of(60), asker: format!("asks {id}") };
        let mut held = Standings::default();
        held.add(standing("a", "team", 0), 1_000_000, after(0));
        held.add(standing("b", "other", 0), 1_000_000, after(0));
        assert!(held.covers("a", hour, 1_000_000 + HOUR - 1, after(HOUR - 1)) && !held.covers("c", hour, 1_000_000, after(0)));
        assert_eq!(held.of("me", "team", 1_000_001, after(1)).iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert!(held.of("you", "team", 1_000_001, after(1)).is_empty(), "another identity of this Vault sees none of it");
        // Over by the wall clock (the computer slept), or by the clock that cannot be set back.
        assert!(!held.clone_for_test().covers("a", hour, 1_000_000 + HOUR, after(5)));
        assert!(!held.clone_for_test().covers("a", hour, 1_000_000, after(HOUR)), "setting the clock back does not keep it");
        // The agreement says less since: the yes ends with the shorter rule, by either clock; and at none, at once.
        let quarter = minutes_of(15);
        assert!(held.covers("a", quarter, 1_000_000 + HOUR / 4 - 1, after(HOUR / 4 - 1)) && !held.covers("a", quarter, 1_000_000 + HOUR / 4, after(5)) && !held.covers("a", quarter, 1_000_001, after(HOUR / 4)));
        assert!(!held.covers("a", minutes_of(0), 1_000_000, after(0)));
        held.stop("a");
        assert!(!held.covers("a", hour, 1_000_001, after(1)) && held.covers("b", hour, 1_000_001, after(1)));
        held.stop_from("asks another");
        assert!(held.covers("b", hour, 1_000_001, after(1)));
        let mut without = held.clone_for_test();
        without.stop_from("asks b");
        assert!(!without.covers("b", hour, 1_000_001, after(1)), "it ends with the connection");
        // No more than fifty are held: the oldest goes.
        for n in 0..STANDING_MAX {
            held.add(standing(&format!("n{n}"), "team", 2), 1_000_002, after(2));
        }
        assert!(!held.covers("b", hour, 1_000_003, after(3)) && held.covers("n0", hour, 1_000_003, after(3)));
        standing_wish("r1");
        assert!(standing_wished("r1") && !standing_wished("r1"), "a wish is read once");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_program_gets_the_value_and_what_it_prints_comes_back_blanked() {
        let run = |script: &str, secs: u64| Run { command: vec!["/bin/sh".into(), "-c".into(), script.into()], cwd: std::env::temp_dir(), env_name: "DEPLOY_KEY".into(), env: vec![("OTHER".into(), "plain".into())], secs };
        let value = b"s3cret-value-0123456789";
        // The program has the value (its length says so), and printing it gives it to nobody.
        let out = super::run(&run("printf '%s' \"${#DEPLOY_KEY}:$OTHER:\"; echo \"key=$DEPLOY_KEY\"; echo \"again $DEPLOY_KEY\" >&2; exit 3", 30), value).await.unwrap();
        assert_eq!((out.exit_code, out.timed_out, out.stdout.as_str(), out.stderr.as_str(), out.cut_short), (Some(3), false, "23:plain:key=[secret]\n", "again [secret]\n", false));
        // Nothing of this Vault's own environment goes along but the plain few.
        std::env::set_var("VAULT_ONLY_FOR_THIS_TEST", "inside");
        let env = super::run(&run("echo \"[$VAULT_ONLY_FOR_THIS_TEST]\"; echo \"$PATH\" | grep -c /bin", 30), value).await.unwrap();
        assert_eq!(env.stdout, "[]\n1\n");
        // Output cut off part-way through the value loses the part that is there.
        assert_eq!(blank(b"key=s3cret-val", value), b"key=[secret]");
        assert_eq!(blank(b"key=s3c", value), b"key=s3c", "three bytes are not told from text");
        // A program that runs past its time is stopped.
        let slow = super::run(&run("echo started; sleep 30", 1), value).await.unwrap();
        assert_eq!((slow.exit_code, slow.timed_out, slow.stdout.as_str()), (None, true, "started\n"));
        // One that cannot start says so; a value that is not text is not handed over by name.
        assert!(super::run(&Run { command: vec!["/no/such/program".into()], ..run("", 5) }, value).await.is_err());
        assert!(super::run(&run("true", 5), &[0xff, 0xfe, 0x00]).await.is_err());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn on_windows_a_program_gets_the_value_and_is_stopped_with_what_it_started() {
        let cmd = program_path("cmd", &std::env::temp_dir()).unwrap().to_string_lossy().to_string();
        let run = |line: &str, secs: u64| Run { command: vec![cmd.clone(), "/c".into(), line.into()], cwd: std::env::temp_dir(), env_name: "DEPLOY_KEY".into(), env: Vec::new(), secs };
        let value = b"s3cret-value-0123456789";
        let out = super::run(&run("echo key=%DEPLOY_KEY%", 30), value).await.unwrap();
        assert_eq!((out.exit_code, out.timed_out, out.stdout.trim_end()), (Some(0), false, "key=[secret]"));
        // The program cmd starts keeps the output open: the run still ends on time.
        let began = std::time::Instant::now();
        let slow = super::run(&run("ping -n 60 127.0.0.1", 2), value).await.unwrap();
        assert!(slow.timed_out && began.elapsed() < std::time::Duration::from_secs(20), "{:?} {:?}", slow.timed_out, began.elapsed());
    }
}
