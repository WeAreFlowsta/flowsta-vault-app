//! The kept queue of requests: everything that is waiting for the person.
//!
//! Before Vault 2.0 each kind of request (a sign-in, a link, a file to sign,
//! a manifest ...) had one slot. A second request of the same kind answered
//! the first "no" and took its place, nothing was kept once the asking
//! program stopped waiting, and nothing could be listed. This queue replaces
//! the slots:
//!
//! - any number of requests wait at once, each with an id, oldest first;
//! - "Waiting for you" on Home is `waiting()`, and the dialog shows one
//!   request at a time, the oldest first;
//! - the same question asked twice (a page that sent its sign-in twice)
//!   joins the request already waiting and takes its answer;
//! - a request whose asker has stopped waiting is dropped, unless it was
//!   pushed with `keep`: a kept request (the command-line tool, an AI working
//!   alone) stays until it is answered or its time runs out, and the asker
//!   reads the answer later with `status` and removes it with `collect`.
//!
//! The queue holds only what the dialog shows (`RequestView`) and the
//! channels the answer goes down. What a handler needs to act on a yes (a
//! challenge, a payload) stays with the handler that is waiting; a kept
//! request carries what it needs in `summary`.
//!
//! Not on the queue: approving a sign-in on another device with a code. The
//! person starts that one inside the Vault, nothing is waiting on the other
//! end of a channel, and its challenge stays in `relay_login`. It is dropped
//! at lock like everything here.
//!
//! Time is passed in, so every rule here is tested without waiting.

use serde::Serialize;
use std::sync::Mutex;
use tokio::sync::oneshot;

/// What kind of thing is being asked. The text form is what the front end
/// and the command-line tool see.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestKind {
    SignIn,
    Link,
    DocumentSign,
    ProfileUpdate,
    CellOp,
    RawSign,
    /// A node manifest or a release manifest: the summary says which.
    Manifest,
    /// A connected app asks which of the person's teams use it.
    TeamAccess,
    /// A connected app asks to seal things under the person's identity.
    SealAccess,
    /// A program on this computer asks to be run with one of a team's secrets.
    SecretUse,
    /// A program on this computer asks the person to supply one of a team's secrets.
    SecretSet,
}

impl RequestKind {
    /// The event that puts this kind's dialog on screen.
    pub fn event(self) -> &'static str {
        match self {
            RequestKind::SignIn => "auth-request",
            RequestKind::Link => "link-identity-request",
            RequestKind::DocumentSign => "document-sign-request",
            RequestKind::ProfileUpdate => "profile-update-request",
            RequestKind::CellOp => "cell-op-request",
            RequestKind::RawSign => "raw-sign-request",
            RequestKind::Manifest => "manifest-sign-request",
            RequestKind::TeamAccess => "team-access-request",
            RequestKind::SealAccess => "seal-access-request",
            RequestKind::SecretUse => "secret-use-request",
            RequestKind::SecretSet => "secret-set-request",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestState {
    Waiting,
    Approved,
    Declined,
    /// Its time ran out before the person answered.
    Expired,
}

/// What the Vault shows for one request. Never holds a secret.
#[derive(Clone, Debug, Serialize)]
pub struct RequestView {
    pub id: String,
    pub kind: RequestKind,
    /// The app, site or program that asked, as the Vault names it.
    pub who: String,
    pub origin: Option<String>,
    /// The Vault's own summary of what is asked, for the dialog. Never a
    /// summary supplied by the asker.
    pub summary: serde_json::Value,
    pub created_ms: u64,
    pub state: RequestState,
    pub answered_ms: Option<u64>,
    /// Kept after its asker stops waiting.
    pub kept: bool,
    /// Somebody is still waiting on the answer.
    pub live: bool,
    /// A yes counts only once the person has shown that it is them, with
    /// the Vault's password: a program asked, and a program that controls
    /// the screen could press the button.
    pub prove: bool,
}

pub struct NewRequest {
    pub kind: RequestKind,
    pub who: String,
    pub origin: Option<String>,
    pub summary: serde_json::Value,
    /// The key of the program that asks, where one does (programs.rs).
    pub asker: Option<String>,
    /// See [`RequestView::prove`].
    pub prove: bool,
    /// Two requests of the same kind with the same key are the same
    /// question: the second joins the first. None never joins.
    pub join_key: Option<String>,
    /// Stay in the queue after the asker stops waiting.
    pub keep: bool,
    /// How long a kept request may wait, and how long its answer is held
    /// for the asker to read. Ignored unless `keep`.
    pub keep_ms: u64,
}

pub struct Pushed {
    pub id: String,
    /// The answer: true for yes. Closed without a value if the request is
    /// removed unanswered.
    pub answer: oneshot::Receiver<bool>,
    /// This request joined one that was already waiting; no new dialog.
    pub joined: bool,
}

impl Pushed {
    /// A question that is not put to the person: answered no.
    pub fn refused() -> Pushed {
        let (tx, rx) = oneshot::channel();
        let _ = tx.send(false);
        Pushed { id: String::new(), answer: rx, joined: false }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AnswerError {
    /// No request with this id (never existed, or already removed).
    NotFound,
    /// Already answered or expired.
    NotWaiting,
    /// A yes to this one needs the person to show that it is them first.
    NotProved,
}

/// Wrong passwords for one request before it is answered no.
const TRIES: u8 = 5;

struct Entry {
    view: RequestView,
    asker: Option<String>,
    proved: bool,
    wrong: u8,
    join_key: Option<String>,
    keep_until_ms: u64,
    waiters: Vec<oneshot::Sender<bool>>,
}

impl Entry {
    fn live(&self) -> bool {
        self.waiters.iter().any(|w| !w.is_closed())
    }
    fn view(&self) -> RequestView {
        let mut v = self.view.clone();
        v.live = self.live();
        v
    }
}

#[derive(Default)]
struct Inner {
    next: u64,
    entries: Vec<Entry>,
}

#[derive(Default)]
pub struct RequestQueue {
    inner: Mutex<Inner>,
}

impl RequestQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a request, or joins the same question already waiting.
    pub fn push(&self, new: NewRequest, now_ms: u64) -> Pushed {
        let (tx, rx) = oneshot::channel();
        let mut inner = self.inner.lock().unwrap();
        Self::sweep_locked(&mut inner, now_ms);

        if let Some(key) = new.join_key.as_deref() {
            if let Some(open) = inner.entries.iter_mut().find(|e| {
                e.view.state == RequestState::Waiting
                    && e.view.kind == new.kind
                    && e.join_key.as_deref() == Some(key)
                    // A yes that needed less than this one does is not its yes.
                    && e.view.prove == new.prove
                    && (e.live() || e.view.kept)
            }) {
                open.waiters.push(tx);
                return Pushed { id: open.view.id.clone(), answer: rx, joined: true };
            }
        }

        inner.next += 1;
        let id = format!("req-{}-{}", now_ms, inner.next);
        inner.entries.push(Entry {
            view: RequestView {
                id: id.clone(),
                kind: new.kind,
                who: new.who,
                origin: new.origin,
                summary: new.summary,
                created_ms: now_ms,
                state: RequestState::Waiting,
                answered_ms: None,
                kept: new.keep,
                live: true,
                prove: new.prove,
            },
            asker: new.asker,
            proved: false,
            wrong: 0,
            join_key: new.join_key,
            keep_until_ms: if new.keep { now_ms.saturating_add(new.keep_ms) } else { 0 },
            waiters: vec![tx],
        });
        Pushed { id, answer: rx, joined: false }
    }

    /// Every request waiting for the person, oldest first.
    pub fn waiting(&self, now_ms: u64) -> Vec<RequestView> {
        let mut inner = self.inner.lock().unwrap();
        Self::sweep_locked(&mut inner, now_ms);
        inner.entries.iter().filter(|e| e.view.state == RequestState::Waiting).map(Entry::view).collect()
    }

    /// The request the dialog shows now: the oldest one waiting.
    pub fn head(&self, now_ms: u64) -> Option<RequestView> {
        self.waiting(now_ms).into_iter().next()
    }

    /// The oldest request of one kind that is waiting.
    pub fn head_of(&self, kind: RequestKind, now_ms: u64) -> Option<RequestView> {
        self.waiting(now_ms).into_iter().find(|v| v.kind == kind)
    }

    /// The request an answer from a dialog is for: the one whose id the
    /// dialog carried, if it is of the dialog's kind and still waiting. An
    /// answer that names no request answers nothing, so a click can never
    /// land on a request the dialog did not show.
    pub fn shown(&self, kind: RequestKind, id: Option<&str>, now_ms: u64) -> Option<RequestView> {
        self.status(id?, now_ms).filter(|v| v.kind == kind && v.state == RequestState::Waiting)
    }

    /// One request by id, waiting or answered (a kept request's asker reads
    /// its answer here).
    pub fn status(&self, id: &str, now_ms: u64) -> Option<RequestView> {
        let mut inner = self.inner.lock().unwrap();
        Self::sweep_locked(&mut inner, now_ms);
        inner.entries.iter().find(|e| e.view.id == id).map(Entry::view)
    }

    /// The person's answer. Everyone waiting on the request gets it. A kept
    /// request stays, answered, until `collect` or its time runs out; any
    /// other is removed.
    pub fn answer(&self, id: &str, approved: bool, now_ms: u64) -> Result<RequestView, AnswerError> {
        let mut inner = self.inner.lock().unwrap();
        let at = inner.entries.iter().position(|e| e.view.id == id).ok_or(AnswerError::NotFound)?;
        if inner.entries[at].view.state != RequestState::Waiting {
            return Err(AnswerError::NotWaiting);
        }
        let entry = &mut inner.entries[at];
        if approved && entry.view.prove && !entry.proved {
            return Err(AnswerError::NotProved);
        }
        entry.view.state = if approved { RequestState::Approved } else { RequestState::Declined };
        entry.view.answered_ms = Some(now_ms);
        for waiter in entry.waiters.drain(..) {
            let _ = waiter.send(approved);
        }
        let view = entry.view();
        if !view.kept {
            inner.entries.remove(at);
        }
        Ok(view)
    }

    /// The person typed the Vault's password for this request (`right`), or
    /// something else. After five wrong ones the request is answered no.
    /// Returns whether the request still waits.
    pub fn proved(&self, id: &str, right: bool, now_ms: u64) -> bool {
        {
            let mut inner = self.inner.lock().unwrap();
            let Some(entry) = inner.entries.iter_mut().find(|e| e.view.id == id && e.view.state == RequestState::Waiting) else { return false };
            if right {
                entry.proved = true;
                return true;
            }
            entry.wrong = entry.wrong.saturating_add(1);
            if entry.wrong < TRIES {
                return true;
            }
        }
        let _ = self.answer(id, false, now_ms);
        false
    }

    /// Whether a yes to this request would be taken.
    pub fn may_say_yes(&self, id: &str) -> bool {
        self.inner.lock().unwrap().entries.iter().any(|e| e.view.id == id && (!e.view.prove || e.proved))
    }

    /// A kept request's asker has read the answer: remove it. Returns it.
    pub fn collect(&self, id: &str) -> Option<RequestView> {
        let mut inner = self.inner.lock().unwrap();
        let at = inner.entries.iter().position(|e| e.view.id == id && e.view.state != RequestState::Waiting)?;
        Some(inner.entries.remove(at).view())
    }

    /// Answers no to everything waiting and forgets it all. For a switch of
    /// identity: what was asked of one identity is never answered by another.
    pub fn decline_all(&self, now_ms: u64) -> usize {
        let mut inner = self.inner.lock().unwrap();
        let mut n = 0;
        for mut entry in inner.entries.drain(..) {
            if entry.view.state == RequestState::Waiting {
                n += 1;
                entry.view.answered_ms = Some(now_ms);
                for waiter in entry.waiters.drain(..) {
                    let _ = waiter.send(false);
                }
            }
        }
        n
    }

    /// Answers no to every waiting request whose asker is waiting right now,
    /// and leaves kept ones. For the lock: an app that is waiting gets a clean
    /// no at once, and what a tool left for later is still there after the
    /// unlock.
    pub fn decline_unkept(&self, now_ms: u64) -> usize {
        let mut inner = self.inner.lock().unwrap();
        let mut n = 0;
        inner.entries.retain_mut(|entry| {
            if entry.view.kept || entry.view.state != RequestState::Waiting {
                return true;
            }
            n += 1;
            entry.view.answered_ms = Some(now_ms);
            for waiter in entry.waiters.drain(..) {
                let _ = waiter.send(false);
            }
            false
        });
        n
    }

    /// Answers no to everything one program has waiting, kept or not: it was
    /// paused or removed.
    pub fn decline_from(&self, asker: &str, now_ms: u64) -> usize {
        let waiting: Vec<String> = {
            let inner = self.inner.lock().unwrap();
            inner.entries.iter().filter(|e| e.asker.as_deref() == Some(asker) && e.view.state == RequestState::Waiting).map(|e| e.view.id.clone()).collect()
        };
        waiting.iter().filter(|id| self.answer(id, false, now_ms).is_ok()).count()
    }

    /// Drops what nobody is waiting for: a request whose asker left (unless
    /// kept), and a kept request past its time. Called by every read.
    fn sweep_locked(inner: &mut Inner, now_ms: u64) {
        for entry in inner.entries.iter_mut() {
            if entry.view.kept && entry.view.state == RequestState::Waiting && now_ms >= entry.keep_until_ms {
                entry.view.state = RequestState::Expired;
                entry.view.answered_ms = Some(now_ms);
                // Dropping the senders closes the channel: a waiter sees "no answer".
                entry.waiters.clear();
                // The asker gets the same time again to read that it expired.
                entry.keep_until_ms = now_ms.saturating_add(entry.keep_until_ms.saturating_sub(entry.view.created_ms));
            }
        }
        inner.entries.retain(|e| match (e.view.kept, e.view.state) {
            (false, RequestState::Waiting) => e.live(),
            (false, _) => false,
            (true, RequestState::Waiting) => true,
            (true, _) => now_ms < e.keep_until_ms.max(e.view.answered_ms.unwrap_or(0)),
        });
    }

    /// Runs the sweep with nothing else: for a timer, so a request whose
    /// asker left stops showing without waiting for the next read.
    pub fn sweep(&self, now_ms: u64) {
        let mut inner = self.inner.lock().unwrap();
        Self::sweep_locked(&mut inner, now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(kind: RequestKind, who: &str) -> NewRequest {
        NewRequest {
            kind,
            who: who.into(),
            origin: Some(format!("https://{}.example", who)),
            summary: serde_json::json!({ "what": who }),
            asker: None,
            prove: false,
            join_key: None,
            keep: false,
            keep_ms: 0,
        }
    }

    #[test]
    fn a_program_that_is_stopped_gets_a_no_for_all_it_asked_and_no_other_does() {
        let q = RequestQueue::new();
        let from = |who: &str, asker: Option<&str>, keep: bool| NewRequest { asker: asker.map(String::from), keep, keep_ms: 1000, ..ask(RequestKind::DocumentSign, who) };
        let mut one = q.push(from("a", Some("bot"), false), 1);
        let mut kept = q.push(from("b", Some("bot"), true), 1);
        let _other = q.push(from("c", Some("ada"), false), 1);
        let _app = q.push(from("d", None, false), 1);
        assert_eq!(q.decline_from("bot", 2), 2);
        assert_eq!((one.answer.try_recv(), kept.answer.try_recv()), (Ok(false), Ok(false)));
        assert_eq!(q.waiting(3).iter().map(|v| v.who.as_str()).collect::<Vec<_>>(), ["c", "d"]);
    }

    #[test]
    fn a_yes_to_a_program_counts_only_after_the_password() {
        let q = RequestQueue::new();
        let from = |who: &str| NewRequest { prove: true, ..ask(RequestKind::DocumentSign, who) };
        let mut one = q.push(from("a"), 1);
        assert!(!q.may_say_yes(&one.id));
        assert_eq!(q.answer(&one.id, true, 2).unwrap_err(), AnswerError::NotProved);
        assert!(one.answer.try_recv().is_err(), "nothing was answered");
        assert!(q.proved(&one.id, false, 2) && !q.may_say_yes(&one.id), "a wrong one proves nothing");
        assert!(q.proved(&one.id, true, 2) && q.may_say_yes(&one.id));
        q.answer(&one.id, true, 3).unwrap();
        assert_eq!(one.answer.try_recv(), Ok(true));
        // Proved for one request is not proved for the next.
        let mut two = q.push(from("b"), 4);
        assert_eq!(q.answer(&two.id, true, 5).unwrap_err(), AnswerError::NotProved);
        assert!((0..4).all(|_| q.proved(&two.id, false, 5)));
        assert!(!q.proved(&two.id, false, 5), "the fifth wrong one ends it");
        assert_eq!(two.answer.try_recv(), Ok(false));
        // A no never needs it.
        let mut three = q.push(from("c"), 6);
        q.answer(&three.id, false, 7).unwrap();
        assert_eq!(three.answer.try_recv(), Ok(false));
    }

    #[test]
    fn two_requests_of_one_kind_both_wait_oldest_first() {
        // The slot this replaces answered the first "no" when the second came.
        let q = RequestQueue::new();
        let mut a = q.push(ask(RequestKind::SignIn, "one"), 1_000);
        let mut b = q.push(ask(RequestKind::SignIn, "two"), 1_001);
        let waiting = q.waiting(1_002);
        assert_eq!(waiting.len(), 2);
        assert_eq!(waiting[0].who, "one");
        assert_eq!(q.head(1_002).unwrap().id, a.id);
        assert!(a.answer.try_recv().is_err(), "the first is still unanswered");
        assert!(b.answer.try_recv().is_err());
    }

    #[test]
    fn an_answer_reaches_its_own_request_and_the_next_becomes_the_head() {
        let q = RequestQueue::new();
        let mut a = q.push(ask(RequestKind::SignIn, "one"), 1_000);
        let mut b = q.push(ask(RequestKind::DocumentSign, "two"), 1_001);
        let view = q.answer(&a.id, true, 1_005).unwrap();
        assert_eq!(view.state, RequestState::Approved);
        assert_eq!(a.answer.try_recv(), Ok(true));
        assert!(b.answer.try_recv().is_err());
        assert_eq!(q.head(1_006).unwrap().id, b.id);
        q.answer(&b.id, false, 1_007).unwrap();
        assert_eq!(b.answer.try_recv(), Ok(false));
        assert!(q.waiting(1_008).is_empty());
    }

    #[test]
    fn the_same_question_twice_takes_one_answer() {
        let q = RequestQueue::new();
        let mut first = ask(RequestKind::SignIn, "page");
        first.join_key = Some("page|client".into());
        let mut again = ask(RequestKind::SignIn, "page");
        again.join_key = Some("page|client".into());
        let mut a = q.push(first, 1_000);
        let mut b = q.push(again, 1_001);
        assert!(!a.joined);
        assert!(b.joined);
        assert_eq!(a.id, b.id);
        assert_eq!(q.waiting(1_002).len(), 1);
        q.answer(&a.id, true, 1_003).unwrap();
        assert_eq!(a.answer.try_recv(), Ok(true));
        assert_eq!(b.answer.try_recv(), Ok(true));
    }

    /// One click is never the answer to a question that needs the password.
    #[test]
    fn a_question_that_needs_the_password_joins_none_that_does_not() {
        let q = RequestQueue::new();
        let with = |prove: bool| NewRequest { prove, join_key: Some("same".into()), ..ask(RequestKind::SignIn, "a") };
        let first = q.push(with(false), 1);
        let second = q.push(with(true), 1);
        assert!(!second.joined && second.id != first.id);
        assert!(q.push(with(true), 1).joined);
    }

    #[test]
    fn the_same_key_on_another_kind_does_not_join() {
        let q = RequestQueue::new();
        let mut a = ask(RequestKind::SignIn, "page");
        a.join_key = Some("k".into());
        let mut b = ask(RequestKind::Link, "page");
        b.join_key = Some("k".into());
        let _first = q.push(a, 1_000);
        let second = q.push(b, 1_001);
        assert!(!second.joined);
        assert_eq!(q.waiting(1_002).len(), 2);
    }

    #[test]
    fn a_request_whose_asker_left_is_dropped() {
        let q = RequestQueue::new();
        let a = q.push(ask(RequestKind::SignIn, "gone"), 1_000);
        let _b = q.push(ask(RequestKind::SignIn, "here"), 1_001);
        let id = a.id.clone();
        drop(a); // the asking program timed out
        let waiting = q.waiting(1_002);
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].who, "here");
        assert!(matches!(q.answer(&id, true, 1_003), Err(AnswerError::NotFound)));
    }

    #[test]
    fn a_joined_request_lives_while_any_asker_waits() {
        let q = RequestQueue::new();
        let mut one = ask(RequestKind::SignIn, "page");
        one.join_key = Some("k".into());
        let mut two = ask(RequestKind::SignIn, "page");
        two.join_key = Some("k".into());
        let a = q.push(one, 1_000);
        let mut b = q.push(two, 1_001);
        drop(a);
        assert_eq!(q.waiting(1_002).len(), 1);
        q.answer(&b.id, true, 1_003).unwrap();
        assert_eq!(b.answer.try_recv(), Ok(true));
    }

    #[test]
    fn a_kept_request_outlives_its_asker_and_its_answer_is_read_later() {
        let q = RequestQueue::new();
        let mut tool = ask(RequestKind::Manifest, "flowsta");
        tool.keep = true;
        tool.keep_ms = 60_000;
        let a = q.push(tool, 1_000);
        let id = a.id.clone();
        drop(a); // the tool printed "waiting in Flowsta Vault" and exited
        let waiting = q.waiting(5_000);
        assert_eq!(waiting.len(), 1);
        assert!(!waiting[0].live);
        assert!(waiting[0].kept);
        q.answer(&id, true, 6_000).unwrap();
        assert!(q.waiting(6_001).is_empty(), "answered: no longer waiting for the person");
        assert_eq!(q.status(&id, 6_002).unwrap().state, RequestState::Approved);
        assert_eq!(q.collect(&id).unwrap().state, RequestState::Approved);
        assert!(q.status(&id, 6_003).is_none());
    }

    #[test]
    fn a_kept_request_expires_and_says_so_before_it_goes() {
        let q = RequestQueue::new();
        let mut tool = ask(RequestKind::Manifest, "flowsta");
        tool.keep = true;
        tool.keep_ms = 10_000;
        let mut a = q.push(tool, 1_000);
        assert_eq!(q.waiting(10_999).len(), 1);
        assert!(q.waiting(11_000).is_empty());
        assert_eq!(q.status(&a.id, 11_001).unwrap().state, RequestState::Expired);
        assert!(matches!(a.answer.try_recv(), Err(oneshot::error::TryRecvError::Closed)));
        assert!(matches!(q.answer(&a.id, true, 11_002), Err(AnswerError::NotWaiting)));
        assert!(q.status(&a.id, 21_001).is_none(), "gone after the same time again");
    }

    #[test]
    fn answering_twice_is_refused() {
        let q = RequestQueue::new();
        let mut kept = ask(RequestKind::RawSign, "tool");
        kept.keep = true;
        kept.keep_ms = 60_000;
        let a = q.push(kept, 1_000);
        q.answer(&a.id, false, 1_001).unwrap();
        assert!(matches!(q.answer(&a.id, true, 1_002), Err(AnswerError::NotWaiting)));
        assert!(matches!(q.answer("req-0-0", true, 1_002), Err(AnswerError::NotFound)));
        assert_eq!(q.status(&a.id, 1_003).unwrap().state, RequestState::Declined, "the first answer stands");
    }

    #[test]
    fn a_switch_of_identity_answers_no_to_everything() {
        let q = RequestQueue::new();
        let mut a = q.push(ask(RequestKind::SignIn, "one"), 1_000);
        let mut kept = ask(RequestKind::RawSign, "tool");
        kept.keep = true;
        kept.keep_ms = 60_000;
        let mut b = q.push(kept, 1_001);
        assert_eq!(q.decline_all(1_002), 2);
        assert_eq!(a.answer.try_recv(), Ok(false));
        assert_eq!(b.answer.try_recv(), Ok(false));
        assert!(q.waiting(1_003).is_empty());
        assert!(q.status(&b.id, 1_003).is_none());
    }

    #[test]
    fn the_lock_answers_no_to_apps_waiting_and_leaves_what_was_kept() {
        let q = RequestQueue::new();
        let mut app = q.push(ask(RequestKind::SignIn, "app"), 1_000);
        let mut kept = ask(RequestKind::Manifest, "tool");
        kept.keep = true;
        kept.keep_ms = 60_000;
        let mut tool = q.push(kept, 1_001);
        assert_eq!(q.decline_unkept(1_002), 1);
        assert_eq!(app.answer.try_recv(), Ok(false));
        assert!(tool.answer.try_recv().is_err(), "still unanswered");
        let waiting = q.waiting(1_003);
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].who, "tool");
    }

    #[test]
    fn a_dialogs_answer_is_for_the_request_it_showed_and_no_other() {
        let q = RequestQueue::new();
        let first = q.push(ask(RequestKind::SignIn, "first"), 1_000);
        let second = q.push(ask(RequestKind::SignIn, "second"), 1_001);
        let link = q.push(ask(RequestKind::Link, "link"), 1_002);
        assert_eq!(q.shown(RequestKind::SignIn, Some(&second.id), 1_003).unwrap().who, "second", "by id, not by place in line");
        assert!(q.shown(RequestKind::SignIn, None, 1_003).is_none(), "no id: nothing is answered");
        assert!(q.shown(RequestKind::SignIn, Some(&link.id), 1_003).is_none(), "another kind's dialog cannot answer it");
        assert!(q.shown(RequestKind::SignIn, Some("req-0-0"), 1_003).is_none(), "an id that is not waiting");
        q.answer(&first.id, true, 1_004).unwrap();
        assert!(q.shown(RequestKind::SignIn, Some(&first.id), 1_005).is_none(), "answered once: gone");
    }

    #[test]
    fn the_oldest_of_one_kind() {
        let q = RequestQueue::new();
        let _a = q.push(ask(RequestKind::Link, "link"), 1_000);
        let b = q.push(ask(RequestKind::SignIn, "first"), 1_001);
        let _c = q.push(ask(RequestKind::SignIn, "second"), 1_002);
        assert_eq!(q.head_of(RequestKind::SignIn, 1_003).unwrap().id, b.id);
        assert!(q.head_of(RequestKind::RawSign, 1_003).is_none());
    }

    #[test]
    fn ids_are_never_reused() {
        let q = RequestQueue::new();
        let a = q.push(ask(RequestKind::SignIn, "one"), 1_000);
        q.answer(&a.id, true, 1_000).unwrap();
        let b = q.push(ask(RequestKind::SignIn, "one"), 1_000);
        assert_ne!(a.id, b.id);
    }

    #[test]
    fn the_view_is_what_the_front_end_reads() {
        let q = RequestQueue::new();
        let a = q.push(ask(RequestKind::Manifest, "node tool"), 1_000);
        let json = serde_json::to_value(q.status(&a.id, 1_001).unwrap()).unwrap();
        assert_eq!(json["kind"], "manifest");
        assert_eq!(json["state"], "waiting");
        assert_eq!(json["who"], "node tool");
        assert_eq!(json["live"], true);
        assert_eq!(json["summary"]["what"], "node tool");
    }
}
