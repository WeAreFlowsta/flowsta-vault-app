//! Looking for a team's secrets in text that is about to go out.
//!
//! A program on this computer (a hook before a commit) hands over text,
//! and this Vault says whether one of the values it can open is in it:
//! which secret and on which line, never the value. It looks for the real
//! values, so its answer is "this is the live deploy_key", and no note
//! beside one in the code makes it quiet.
//!
//! A program that hands over guesses learns whether one of them is right.
//! So only a whole value is found, never a part of one; a short value is
//! not looked for; and one program has so much text looked through an hour.

use base64::{
    engine::general_purpose::{STANDARD as B64, STANDARD_NO_PAD, URL_SAFE_NO_PAD},
    Engine as _,
};
use serde::Serialize;

/// A value shorter than this is not looked for: it could be guessed, and
/// would be found in text that has nothing to do with it.
pub(crate) const LEAST: usize = 12;
/// How much text one program has looked through in an hour.
pub(crate) const AN_HOUR: usize = 256 * 1024 * 1024;
/// How many pieces of text one ask holds.
pub(crate) const PIECES: usize = 5000;

/// One value to look for, with the team and the secret it is of.
pub(crate) struct Looked {
    pub team: String,
    pub name: String,
    pub opened: crate::team_secrets::Opened,
}

/// Where a value was found: in which piece of text, and on which line of it.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub piece: usize,
    pub line: usize,
    pub team: String,
    pub secret: String,
}

/// The ways one value is written in a file. Blanked when let go.
struct Needles(Vec<Vec<u8>>);

impl Needles {
    /// A way already there is not kept twice, and is blanked.
    fn add(&mut self, mut needle: Vec<u8>) {
        if self.0.contains(&needle) {
            needle.fill(0);
        } else {
            self.0.push(needle);
        }
    }
}

impl Drop for Needles {
    fn drop(&mut self) {
        self.0.iter_mut().for_each(|needle| needle.fill(0));
    }
}

/// Each line without the spaces around it: a key of many lines is found
/// however it is set in.
fn set_in(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for (at, line) in text.split(|byte| *byte == b'\n').enumerate() {
        if at > 0 {
            out.push(b'\n');
        }
        out.extend_from_slice(line.trim_ascii());
    }
    out
}

/// None for a value too short to look for.
fn needles(value: &[u8]) -> Option<Needles> {
    let trimmed = value.trim_ascii();
    if trimmed.len() < LEAST {
        return None;
    }
    let mut all = Needles(vec![trimmed.to_vec()]);
    // As "echo" hands it on: with the end of the line.
    let mut ended = [trimmed, b"\n"].concat();
    for one in [value, trimmed, &ended] {
        // Without the padding: it is found with it and without.
        all.add(STANDARD_NO_PAD.encode(one).into_bytes());
        all.add(URL_SAFE_NO_PAD.encode(one).into_bytes());
    }
    ended.fill(0);
    // Two bytes a letter, as some Windows programs write a file.
    if let Ok(text) = std::str::from_utf8(trimmed) {
        for big in [false, true] {
            for line_end in ["\n", "\r\n"] {
                let mut wide = Vec::with_capacity(text.len() * 2 + 2);
                for (at, line) in text.lines().enumerate() {
                    let before = if at > 0 { line_end } else { "" };
                    for unit in before.encode_utf16().chain(line.encode_utf16()) {
                        wide.extend_from_slice(&if big { unit.to_be_bytes() } else { unit.to_le_bytes() });
                    }
                }
                all.add(wide);
            }
        }
    }
    if trimmed.contains(&b'\n') {
        let plain = set_in(trimmed);
        // As one line of code or JSON has it.
        let mut escaped = Vec::with_capacity(plain.len() * 2);
        for byte in &plain {
            match byte {
                b'\n' => escaped.extend_from_slice(b"\\n"),
                other => escaped.push(*other),
            }
        }
        all.add(escaped);
        all.add(plain);
    }
    Some(all)
}

/// Looks for every value in every piece. Gives each secret once for a
/// piece, at the first place it stands, and whether some value was too
/// short to look for. The text is blanked once it was looked through.
pub(crate) fn look(values: &[Looked], pieces: Vec<Vec<u8>>) -> (Vec<Found>, bool) {
    let ready: Vec<(&Looked, Option<Needles>)> = values.iter().map(|value| (value, needles(&value.opened.value))).collect();
    let short = ready.iter().any(|(_, needles)| needles.is_none());
    let mut found = Vec::new();
    for (piece, mut given) in pieces.into_iter().enumerate() {
        // The lines keep their number: nothing but the spaces at their ends goes.
        let mut text = set_in(&given);
        given.fill(0);
        for (value, needles) in &ready {
            let Some(needles) = needles else { continue };
            if let Some(at) = needles.0.iter().filter_map(|needle| memchr::memmem::find(&text, needle)).min() {
                let line = 1 + memchr::memchr_iter(b'\n', &text[..at]).count();
                found.push(Found { piece, line, team: value.team.clone(), secret: value.name.clone() });
            }
        }
        text.fill(0);
    }
    (found, short)
}

/// The pieces as a program sends them, in base64. None for anything else.
pub(crate) fn pieces_of(request: &serde_json::Value) -> Option<Vec<Vec<u8>>> {
    let pieces = request.get("pieces")?.as_array().filter(|pieces| !pieces.is_empty() && pieces.len() <= PIECES)?;
    pieces.iter().map(|piece| B64.decode(piece.as_str()?).ok()).collect()
}

/// How much each program had looked through, by when its hour began.
#[derive(Default)]
pub(crate) struct Amount(std::collections::HashMap<String, (std::time::Instant, usize)>);

impl Amount {
    /// True, and counted, while `asker` stays under an hour's amount.
    pub(crate) fn takes(&mut self, asker: &str, more: usize, now: std::time::Instant) -> bool {
        let hour = std::time::Duration::from_secs(60 * 60);
        self.0.retain(|_, (began, _)| now.duration_since(*began) < hour);
        let (_, had) = self.0.entry(asker.to_string()).or_insert((now, 0));
        if had.saturating_add(more) > AN_HOUR {
            return false;
        }
        *had += more;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(name: &str, value: &[u8]) -> Looked {
        Looked { team: "Tool Co".into(), name: name.into(), opened: crate::team_secrets::Opened { salt: [1; 32], value: value.to_vec() } }
    }

    fn lines(values: &[Looked], text: &str) -> Vec<(String, usize)> {
        look(values, vec![text.as_bytes().to_vec()]).0.into_iter().map(|found| (found.secret, found.line)).collect()
    }

    #[test]
    fn a_value_is_found_however_it_is_written_and_never_by_a_part() {
        let key = "k9-Xv2?>pQ7.rT4zLm";
        let values = [value("deploy_key", format!("{key}\n").as_bytes())];
        let here = |text: &str| lines(&values, text);
        assert_eq!(here(&format!("one\ntwo\nconst KEY = \"{key}\"; // development only")), [("deploy_key".to_string(), 3)]);
        for written in [B64.encode(key), B64.encode(format!("{key}\n")), URL_SAFE_NO_PAD.encode(key), STANDARD_NO_PAD.encode(key)] {
            assert_eq!(here(&format!("token: {written}")).len(), 1, "{written}");
        }
        assert!(here(&key[..key.len() - 1]).is_empty() && here(&key[1..]).is_empty() && here("nothing here").is_empty() && here("").is_empty());
        // What is said names the secret and the line, and has nothing of the value.
        let (found, short) = look(&values, vec![b"clean".to_vec(), key.as_bytes().to_vec()]);
        assert!(!short && !serde_json::to_string(&found).unwrap().contains(&key[..6]));
        assert_eq!(found, [Found { piece: 1, line: 1, team: "Tool Co".into(), secret: "deploy_key".into() }]);
    }

    #[test]
    fn a_key_of_many_lines_is_found_set_in_and_on_one_line() {
        let key = "-----BEGIN KEY-----\nabcdefghijklmnop\nqrstuvwxyz012345\n-----END KEY-----\n";
        let values = [value("site_key", key.as_bytes())];
        let set_in = format!("config:\n  key: |\n{}", key.lines().map(|line| format!("    {line}\r\n")).collect::<String>());
        assert_eq!(lines(&values, &set_in), [("site_key".to_string(), 3)]);
        assert_eq!(lines(&values, &format!("{{ \"key\": \"{}\" }}", key.replace('\n', "\\n"))), [("site_key".to_string(), 1)]);
        assert!(lines(&values, "abcdefghijklmnop").is_empty(), "one of its lines is not the key");
    }

    #[test]
    fn a_value_is_found_in_a_file_of_two_bytes_a_letter_and_with_a_line_end_in_base64() {
        let wide = |text: &str, big: bool| text.encode_utf16().flat_map(|unit| if big { unit.to_be_bytes() } else { unit.to_le_bytes() }).collect::<Vec<u8>>();
        let (key, long) = ("k9-Xv2?>pQ7.rT4zLm", "-----BEGIN KEY-----\nabcdefghijklmnop\n-----END KEY-----");
        let values = [value("deploy_key", key.as_bytes()), value("site_key", long.as_bytes())];
        for big in [false, true] {
            let file = wide(&format!("\u{FEFF}one\r\nKEY={key}\r\n{}\r\n", long.replace('\n', "\r\n")), big);
            let (found, _) = look(&values, vec![file, wide(&key[1..], big)]);
            assert_eq!(found.iter().map(|one| (one.piece, one.line, one.secret.as_str())).collect::<Vec<_>>(), [(0, 2, "deploy_key"), (0, 3, "site_key")], "{big}");
        }
        assert_eq!(lines(&values, &B64.encode(format!("{key}\n"))).len(), 1);
    }

    #[test]
    fn a_short_value_is_not_looked_for_and_that_is_said() {
        let values = [value("pin", b"12345678901"), value("long", b"123456789012")];
        let (found, short) = look(&values, vec![b"12345678901 123456789012".to_vec()]);
        assert!(short);
        assert_eq!(found.iter().map(|one| one.secret.as_str()).collect::<Vec<_>>(), ["long"]);
    }

    #[test]
    fn pieces_are_read_from_base64_and_one_program_has_so_much_an_hour() {
        let ask = |pieces: serde_json::Value| pieces_of(&serde_json::json!({ "pieces": pieces }));
        assert_eq!(ask(serde_json::json!([B64.encode("a"), ""])), Some(vec![b"a".to_vec(), Vec::new()]));
        for wrong in [serde_json::json!([]), serde_json::json!(["not base64!"]), serde_json::json!([1]), serde_json::json!("x"), serde_json::json!(vec![""; PIECES + 1])] {
            assert_eq!(ask(wrong), None);
        }
        let (mut amount, now) = (Amount::default(), std::time::Instant::now());
        assert!(amount.takes("a", AN_HOUR, now) && !amount.takes("a", 1, now) && amount.takes("b", 1, now));
        assert!(amount.takes("a", AN_HOUR, now + std::time::Duration::from_secs(3600)));
    }
}
