//! The names of the files a person signed, kept in their own private data
//! so each of their devices shows them. A signature's public record holds
//! the file's fingerprint and never its name: the name is sealed with the
//! person's data key like every other private record, one record a file.

use crate::agreements;
use crate::commands::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tauri::State;

const NAME_TYPE: &str = "creation_name";
/// The longest name kept, in characters: what a file system allows.
const NAME_MAX: usize = 255;
/// The most names written in one call: each is a write to the private cell.
const KEEP_AT_ONCE: usize = 25;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Named {
    file_hash: String,
    name: String,
    at: u64,
}

/// A file's fingerprint as the signing records spell it: 64 hex characters, lower case.
fn fingerprint(given: &str) -> Option<String> {
    let hash = given.trim().to_ascii_lowercase();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

/// A name fit to keep: the file's own name without its folder, no control
/// characters, no longer than a file system allows.
fn clean(given: &str) -> Option<String> {
    let last = given.rsplit(['/', '\\']).next().unwrap_or(given);
    let name: String = last.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// One name a file: the one written last.
fn newest(kept: Vec<Named>) -> HashMap<String, String> {
    let mut by: HashMap<String, (u64, String)> = HashMap::new();
    for one in kept {
        match by.get(&one.file_hash) {
            Some((at, _)) if *at >= one.at => {}
            _ => {
                by.insert(one.file_hash, (one.at, one.name));
            }
        }
    }
    by.into_iter().map(|(hash, (_, name))| (hash, name)).collect()
}

/// Which of the names given are worth writing: well formed, for a file
/// that has no name kept yet. The first name kept for a file stays: two
/// devices that know one file by two names would otherwise write over each
/// other for good. At most `KEEP_AT_ONCE`.
fn to_write(given: Vec<(String, String)>, held: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut seen = std::collections::HashSet::new();
    given
        .into_iter()
        .filter_map(|(hash, name)| Some((fingerprint(&hash)?, clean(&name)?)))
        .filter(|(hash, _)| !held.contains_key(hash) && seen.insert(hash.clone()))
        .take(KEEP_AT_ONCE)
        .collect()
}

async fn held(state: &Arc<AppState>) -> Result<HashMap<String, String>, String> {
    let kept = crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == NAME_TYPE)
        .filter_map(|item| serde_json::from_value::<Named>(item.body).ok())
        .collect();
    Ok(newest(kept))
}

/// The names this person's devices have kept, by file fingerprint.
#[tauri::command]
pub async fn creation_names(state: State<'_, Arc<AppState>>) -> Result<HashMap<String, String>, String> {
    held(&state).await
}

/// Keep the names of signed files, each beside its fingerprint. A file
/// that has a name kept is left alone. Says how many were written.
#[tauri::command]
pub async fn creation_names_keep(names: Vec<(String, String)>, state: State<'_, Arc<AppState>>) -> Result<usize, String> {
    let have = held(&state).await?;
    let mut written = 0;
    for (file_hash, name) in to_write(names, &have) {
        let body = Named { file_hash: file_hash.clone(), name, at: agreements::now_ms() };
        crate::seals::store(&state, NAME_TYPE, format!("{NAME_TYPE}:{file_hash}"), &body).await?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn a_fingerprint_is_sixty_four_hex_characters_and_nothing_else() {
        assert_eq!(fingerprint(&A.to_uppercase()), Some(A.to_string()));
        assert_eq!(fingerprint(&A[..63]), None);
        assert_eq!(fingerprint(&format!("{}g", &A[..63])), None);
        assert_eq!(fingerprint("../../etc/passwd"), None);
    }

    #[test]
    fn a_name_is_kept_without_its_folder_or_control_characters_and_never_empty() {
        assert_eq!(clean("/home/sam/Pictures/Harbor at dusk.jpg"), Some("Harbor at dusk.jpg".to_string()));
        assert_eq!(clean("C:\\Users\\sam\\Night train.wav"), Some("Night train.wav".to_string()));
        assert_eq!(clean("a\u{0}b\nc"), Some("abc".to_string()));
        assert_eq!(clean("   "), None);
        assert_eq!(clean(&"x".repeat(400)).map(|n| n.chars().count()), Some(NAME_MAX));
    }

    #[test]
    fn the_name_written_last_is_the_one_shown() {
        let names = newest(vec![
            Named { file_hash: A.into(), name: "old.png".into(), at: 1 },
            Named { file_hash: A.into(), name: "new.png".into(), at: 5 },
            Named { file_hash: B.into(), name: "b.pdf".into(), at: 2 },
        ]);
        assert_eq!(names.get(A).map(String::as_str), Some("new.png"));
        assert_eq!(names.get(B).map(String::as_str), Some("b.pdf"));
    }

    #[test]
    fn only_well_formed_names_for_files_with_none_kept_are_written_and_not_too_many() {
        let held: HashMap<String, String> = [(A.to_string(), "a.png".to_string())].into();
        let asked = vec![
            (A.to_string(), "a.png".to_string()),
            (B.to_string(), "b.pdf".to_string()),
            (B.to_string(), "again.pdf".to_string()),
            ("not a fingerprint".to_string(), "c.txt".to_string()),
            (A.to_string(), "  ".to_string()),
        ];
        assert_eq!(to_write(asked, &held), vec![(B.to_string(), "b.pdf".to_string())]);
        // The first name kept for a file stays.
        assert!(to_write(vec![(A.to_string(), "renamed.png".to_string())], &held).is_empty());
        let many: Vec<(String, String)> = (0..60).map(|i| (format!("{:064x}", i), format!("f{i}.png"))).collect();
        assert_eq!(to_write(many, &HashMap::new()).len(), KEEP_AT_ONCE);
    }
}
