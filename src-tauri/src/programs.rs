//! Programs that use the `flowsta` tool under a name of their own.
//!
//! An AI program, a script or an editor connects once, by name ("Claude
//! Code"), and the person says yes in the Vault. It is then a connection of
//! its own beside any other: with its own key and link token, its own yes to
//! seeing the person's teams, its own pause and its own end. A yes for one
//! is never a yes for another. It lives on this device only.
//!
//! The name is what the program calls itself; where it runs from is what the
//! Vault found out (`caller.rs`). Neither holds back a hostile program on
//! the person's own account. What does is that everything a program asks for
//! is shown to the person first.

use crate::commands::{AppState, LinkedThirdPartyApp};
use serde::{Deserialize, Serialize};

/// The origin the `flowsta` tool sends. Only the tool connects by name.
pub const TOOL_ORIGIN: &str = "flowsta-cli://tool";

/// A program not used for this long is no longer connected.
pub const UNUSED_SECS: i64 = 90 * 24 * 60 * 60;

/// How old the kept time of use may be before it is written again.
const USE_WRITTEN_EVERY_SECS: i64 = 60 * 60;

/// The longest name a program may give itself.
const NAME_MAX: usize = 40;

/// What the Vault keeps of a program, beside its connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// What it calls itself.
    pub name: String,
    /// Where the program that started the tool runs from, where the Vault
    /// could tell.
    #[serde(default)]
    pub runs_from: Option<String>,
    /// When it last asked for anything, in unix seconds.
    #[serde(default)]
    pub used_at: i64,
    /// The person paused it: nothing it asks for reaches them.
    #[serde(default)]
    pub paused: bool,
}

/// The routes a program may use: what the `flowsta` tool offers. Anything
/// else belongs to apps, whose data is kept under the app's own id.
const ROUTES: &[&str] = &[
    "/status",
    "/link-status",
    "/link-identity",
    "/revoke-identity",
    "/op-status",
    "/sign-document",
    "/sign-node-manifest",
    "/sign-release-manifest",
    "/team-list",
    "/team-change",
    "/team-secret/run",
    "/team-secret/set",
    "/team-secret/check",
    "/agreements/propose",
    "/agreements/status",
    "/agreements/export",
];

pub fn may_use(path: &str) -> bool {
    ROUTES.contains(&path) || path.starts_with("/op-status/")
}

/// A character that is not seen, or that hides or turns the text around it:
/// controls, direction marks, joiners, tags, and the letters drawn as
/// nothing (the Hangul fillers and the empty Braille cell among them).
pub fn hides(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{2800}' | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF9}'..='\u{FFFB}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
}

/// The name a program gave, as it is shown: one line, no characters that
/// hide or turn text around, and never Flowsta's own.
pub fn name_of(given: &str) -> Result<String, &'static str> {
    let name = given.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !hides(*c)).collect::<String>();
    let name = name.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("The program has to say what it is called.");
    }
    if name.chars().count() > NAME_MAX {
        return Err("That name is too long. Use 40 characters or fewer.");
    }
    if name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase().contains("flowsta") {
        return Err("A program cannot use Flowsta's name. Use the program's own.");
    }
    Ok(name)
}

/// A version inside a name ("app-0.9.3", "tool-2.1.3-beta.1-linux-x64")
/// stands for any version.
fn any_version(part: &str) -> String {
    let chars: Vec<char> = part.chars().collect();
    let (mut out, mut at) = (String::new(), 0);
    while at < chars.len() {
        let mut end = at;
        while end < chars.len() && (chars[end].is_ascii_digit() || chars[end] == '.') {
            end += 1;
        }
        while end > at && chars[end - 1] == '.' {
            end -= 1;
        }
        if !chars[at].is_ascii_digit() || !chars[at..end].contains(&'.') {
            // A run of digits goes as a whole, so that "12.5" is not read from its "2".
            let mut upto = at + 1;
            while chars[at].is_ascii_digit() && upto < chars.len() && chars[upto].is_ascii_digit() {
                upto += 1;
            }
            out.extend(&chars[at..upto]);
            at = upto;
            continue;
        }
        out.push('*');
        at = end;
        let rest: String = chars[at..].iter().collect::<String>().to_ascii_lowercase();
        if let Some(word) = ["-alpha", "-beta", "-rc", "-dev", "-canary", "-nightly", "-preview"].iter().find(|word| rest.starts_with(**word)) {
            at += word.len();
            while at < chars.len() && (chars[at].is_ascii_digit() || (chars[at] == '.' && chars.get(at + 1).is_some_and(|c| c.is_ascii_digit()))) {
                at += 1;
            }
        }
    }
    out
}

/// Where a program runs from, without the parts an update or a new start
/// changes: a version stands for any version, and the folder an AppImage is
/// opened in, which is new each time, for any such folder.
fn place(path: &str) -> String {
    let is_version = |part: &str| {
        let part = part.strip_prefix('v').unwrap_or(part);
        part.contains('.') && part.chars().next().is_some_and(|c| c.is_ascii_digit()) && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    };
    path.split(['/', '\\']).map(|part| if is_version(part) { "*".to_string() } else if part.starts_with(".mount_") { ".mount_*".to_string() } else { any_version(part) }).collect::<Vec<_>>().join("/")
}

/// Whether a program runs from another place than when it was connected.
/// Not known, then or now, is not another place.
pub fn moved(before: Option<&str>, now: Option<&str>) -> bool {
    matches!((before, now), (Some(before), Some(now)) if place(before) != place(now))
}

pub fn unused_too_long(program: &Program, now: i64) -> bool {
    program.used_at > 0 && now.saturating_sub(program.used_at) >= UNUSED_SECS
}

/// The connections of programs that were not used for 90 days end. Their
/// names, for the activity list, and what was remembered of them is kept
/// under ([`asker_key`]).
pub fn take_unused(links: &mut Vec<LinkedThirdPartyApp>, now: i64) -> Vec<(String, String)> {
    let mut ended = Vec::new();
    links.retain(|link| match &link.program {
        Some(program) if unused_too_long(program, now) => {
            ended.push((program.name.clone(), remembered_under(link)));
            false
        }
        _ => true,
    });
    ended
}

/// Ends what was not used for 90 days, and says so in the activity list.
pub fn end_unused(state: &AppState, now: i64) {
    let ended = take_unused(&mut state.linked_third_party_apps.lock().unwrap(), now);
    if ended.is_empty() {
        return;
    }
    state.save_linked_apps();
    for (name, asker) in ended {
        crate::team_secrets::standing_stop_from(&asker);
        state.activity.record("program_ended", format!("{name} was not used for 90 days, so its connection ended"), None, None, Some(name));
    }
}

/// A program asked for something: kept as its last use, written at most
/// once an hour.
pub fn used(state: &AppState, key: &str, now: i64) {
    let write = {
        let mut links = state.linked_third_party_apps.lock().unwrap();
        let Some(program) = links.iter_mut().find(|link| link.app_agent_pub_key == key).and_then(|link| link.program.as_mut()) else { return };
        let write = now.saturating_sub(program.used_at) >= USE_WRITTEN_EVERY_SECS;
        if write {
            program.used_at = now;
        }
        write
    };
    if write {
        state.save_linked_apps();
    }
}

/// Whether the link is the asking one: the program's own when a program
/// asks, and never a program's when an app or the tool without a name does.
pub fn is_asker(link: &LinkedThirdPartyApp, client_id: &str, origin: Option<&str>, program: Option<&str>) -> bool {
    link.client_id.as_deref() == Some(client_id)
        && link.origin.as_deref() == origin
        && link.program.as_ref().map(|_| link.app_agent_pub_key.as_str()) == program
}

/// What everything remembered of an asker is kept under: the app's id, and
/// for a program its own key as well.
pub fn asker_key(client_id: &str, program: Option<&str>) -> String {
    match program {
        Some(key) => format!("{client_id} {key}"),
        None => client_id.to_string(),
    }
}

/// [`asker_key`] of a connection.
pub fn remembered_under(link: &LinkedThirdPartyApp) -> String {
    asker_key(link.client_id.as_deref().unwrap_or_default(), link.program.as_ref().map(|_| link.app_agent_pub_key.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60;

    fn link(key: &str, program: Option<Program>) -> LinkedThirdPartyApp {
        LinkedThirdPartyApp {
            app_name: "Flowsta command line".into(),
            app_agent_pub_key: key.into(),
            linked_at: 1,
            client_id: Some("tool".into()),
            origin: Some(TOOL_ORIGIN.into()),
            companion_client_id: None,
            link_token_hash: None,
            token_required: true,
            teams_allowed_as: None,
            teams_listed: false,
            seals_allowed: false,
            program,
        }
    }
    fn program(name: &str, used_at: i64) -> Program {
        Program { name: name.into(), runs_from: None, used_at, paused: false }
    }

    #[test]
    fn a_name_is_one_plain_line_and_never_flowstas() {
        assert_eq!(name_of("  Claude \n Code ").unwrap(), "Claude Code");
        assert_eq!(name_of("Claude\u{202E}edoC\u{200B}").unwrap(), "ClaudeedoC");
        // Letters drawn as nothing do not make a second "Claude".
        assert_eq!(name_of("Claude\u{3164}\u{2800}\u{E0041}").unwrap(), "Claude");
        for no in ["", "\u{3164}\u{FFA0}", " \u{200B} ", "Flowsta Vault", "f l o w s t a", "FLOW-STA", &"x".repeat(41)] {
            assert!(name_of(no).is_err(), "{no:?}");
        }
        assert!(name_of(&"x".repeat(40)).is_ok());
    }

    #[test]
    fn an_update_in_place_is_not_another_place() {
        let at = |v: &str| format!("~/.local/share/claude/versions/{v}/claude");
        assert!(!moved(Some(&at("2.1.3")), Some(&at("2.2.0"))));
        assert!(!moved(Some("C:\\Apps\\tool-dir\\v1.2.3\\a.exe"), Some("C:\\Apps\\tool-dir\\v1.2.4\\a.exe")));
        assert!(moved(Some(&at("2.1.3")), Some("/tmp/2.1.3/claude")));
        // A version inside a name, and an AppImage's folder of the moment.
        for (was, is) in [
            ("C:\\Users\\ada\\AppData\\Local\\Claude\\app-0.9.3\\claude.exe", "C:\\Users\\ada\\AppData\\Local\\Claude\\app-0.10.0\\claude.exe"),
            ("~/.vscode/extensions/maker.tool-2.1.3-linux-x64/bin/tool", "~/.vscode/extensions/maker.tool-2.2.0-linux-x64/bin/tool"),
            ("~/Apps/Tool-1.0.0-beta.1.AppImage", "~/Apps/Tool-1.0.0.AppImage"),
            ("/tmp/.mount_ToolAbC123/usr/bin/tool", "/tmp/.mount_ToolXyZ789/usr/bin/tool"),
            ("/usr/bin/python3.12", "/usr/bin/python3.13"),
        ] {
            assert!(!moved(Some(was), Some(is)), "{was}");
        }
        assert!(moved(Some("~/Apps/app-0.9.3/claude"), Some("~/Apps/other-0.9.3/claude")));
        assert!(moved(Some("~/tool2/run"), Some("~/tool3/run")));
        // Not known is not another place.
        assert!(!moved(None, Some("/tmp/claude")));
        assert!(!moved(Some("/tmp/claude"), None));
    }

    #[test]
    fn ninety_days_without_use_end_a_programs_connection_and_no_other() {
        let now = 200 * DAY;
        let mut links = vec![link("a", Some(program("Old", now - 90 * DAY))), link("b", Some(program("Used", now - 89 * DAY))), link("c", None), link("d", Some(program("Never noted", 0)))];
        assert_eq!(take_unused(&mut links, now), [("Old".to_string(), "tool a".to_string())]);
        assert_eq!(links.iter().map(|l| l.app_agent_pub_key.as_str()).collect::<Vec<_>>(), ["b", "c", "d"]);
    }

    #[test]
    fn a_yes_for_one_is_not_a_yes_for_another() {
        let (ada, bot, tool) = (link("ada", Some(program("Ada", 1))), link("bot", Some(program("Bot", 1))), link("tool-key", None));
        let asks = |l: &LinkedThirdPartyApp, p: Option<&str>| is_asker(l, "tool", Some(TOOL_ORIGIN), p);
        assert!(asks(&ada, Some("ada")) && !asks(&bot, Some("ada")) && !asks(&tool, Some("ada")));
        assert!(asks(&tool, None) && !asks(&ada, None) && !asks(&bot, None));
        assert!(!is_asker(&ada, "another app", Some(TOOL_ORIGIN), Some("ada")));
        assert_ne!(asker_key("tool", Some("ada")), asker_key("tool", Some("bot")));
        assert_eq!(asker_key("tool", None), "tool");
    }

    #[test]
    fn a_program_gets_what_the_tool_offers_and_nothing_of_an_apps() {
        for yes in ["/status", "/team-list", "/sign-document", "/op-status/abc", "/agreements/propose"] {
            assert!(may_use(yes), "{yes}");
        }
        for no in ["/sign", "/authenticate", "/backup", "/backup/retrieve", "/app-secret", "/devices", "/seal", "/teams", "/connections", "/agreements", "/op-statuses"] {
            assert!(!may_use(no), "{no}");
        }
    }
}
