//! The words of a document written elsewhere, pulled in as the written
//! clauses of a draft agreement: plain text, Markdown, a Word file
//! (.docx) and a PDF. Headings and paragraphs come across; rules (who signs, dates,
//! how it ends) are never guessed out of prose, the person sets those as
//! fields. What did not come across is said by name. Nothing leaves the
//! device: the file is read here.

use flowsta_agreements as format;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The largest document read. A Word file is mostly packaging; its text is
/// held to what an agreement can carry further down.
pub(crate) const MAX_DOCUMENT_BYTES: usize = 20 * 1024 * 1024;

/// Room left in a draft for the parties and the rules the person adds.
const MAX_CLAUSES: usize = format::MAX_BLOCKS - 20;

/// One paragraph as read: a heading, or text.
#[derive(Debug, Clone, PartialEq)]
enum Para {
    Title(String),
    Heading(String),
    Text(String),
    /// An item of a list, and whether it sits under another item.
    Item(bool, String),
    /// A table: rows of cells.
    Table(Vec<Vec<String>>),
}

/// What was read out of a document.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Words {
    pub title: Option<String>,
    /// Each section: its heading, if it has one, and its text.
    pub sections: Vec<(Option<String>, String)>,
    /// Each table, and how many of the sections stand before it.
    pub tables: Vec<(usize, Vec<Vec<String>>)>,
    /// What the document held that did not come across, by name.
    pub left_out: Vec<String>,
}

/// Where a draft's words came from, kept with the draft in the person's
/// private data.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BroughtFrom {
    pub name: String,
    pub sha256: String,
    pub left_out: Vec<String>,
}

/// The most characters a document's words can come to and still fit.
const MAX_WORDS: usize = MAX_CLAUSES * format::MAX_CLAUSE;
const TOO_LONG: &str = "This document is too long for an agreement. To sign the file exactly as it is, use Signatures.";

fn clip(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// Paragraphs become sections: a heading opens one, the text under it is
/// its words. Text longer than a clause holds is carried on in the next.
fn sections(paras: Vec<Para>) -> Result<Words, String> {
    let mut title = None;
    let mut out: Vec<(Option<String>, String)> = Vec::new();
    let mut tables: Vec<(usize, Vec<Vec<String>>)> = Vec::new();
    let mut open: Option<(Option<String>, String)> = None;
    let close = |open: &mut Option<(Option<String>, String)>, out: &mut Vec<(Option<String>, String)>| {
        if let Some((heading, text)) = open.take() {
            let text = text.trim().to_string();
            match (heading, text.is_empty()) {
                // A heading with nothing under it is kept as words, so nothing read is dropped.
                (Some(heading), true) => out.push((None, heading)),
                (heading, false) => out.push((heading, text)),
                (None, true) => {}
            }
        }
    };
    // Nothing is worked on that could never fit.
    let mut total = 0usize;
    for para in &paras {
        total += match para {
            Para::Title(text) | Para::Heading(text) | Para::Text(text) | Para::Item(_, text) => text.chars().count(),
            Para::Table(_) => 0,
        };
        if total > MAX_WORDS {
            return Err(TOO_LONG.into());
        }
    }
    // A title or heading is one line. One too long to be a heading (a
    // whole clause styled as one) comes across as words.
    let paras = paras.into_iter().filter_map(|para| match para {
        Para::Title(text) | Para::Heading(text) if text.trim().is_empty() => None,
        Para::Title(text) => {
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            Some(if line.chars().count() > format::MAX_TITLE { Para::Text(line) } else { Para::Title(line) })
        }
        Para::Heading(text) => {
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            Some(if line.chars().count() > format::MAX_TITLE { Para::Text(line) } else { Para::Heading(line) })
        }
        other => Some(other),
    });
    for para in paras {
        match para {
            Para::Title(text) if title.is_none() && out.is_empty() && open.is_none() => title = Some(clip(text.trim(), format::MAX_TITLE)),
            Para::Title(text) | Para::Heading(text) => {
                close(&mut open, &mut out);
                open = Some((Some(clip(text.trim(), format::MAX_TITLE)), String::new()));
            }
            Para::Table(rows) => {
                close(&mut open, &mut out);
                tables.push((out.len(), rows));
            }
            para @ (Para::Text(_) | Para::Item(..)) => {
                // An item is a line of its own under the words before it:
                // "- " for an item, "  - " for one under an item.
                let (lead, text) = match para {
                    Para::Item(under, text) => (if under { "\n  - " } else { "\n- " }, text.split_whitespace().collect::<Vec<_>>().join(" ")),
                    Para::Text(text) => ("\n\n", text),
                    _ => unreachable!(),
                };
                let text = text.trim_end();
                if text.trim().is_empty() {
                    continue;
                }
                let all: Vec<char> = text.chars().collect();
                let mut rest: &[char] = &all;
                // A paragraph that does not fit beside what is held starts the next clause.
                let held = open.as_ref().map(|(_, held)| held.chars().count()).unwrap_or(0);
                if held > 0 && held + lead.chars().count() + rest.len() > format::MAX_CLAUSE {
                    close(&mut open, &mut out);
                }
                // One paragraph longer than a clause is cut where a clause ends.
                loop {
                    let (_, held) = open.get_or_insert((None, String::new()));
                    if !held.is_empty() {
                        held.push_str(lead);
                    } else if lead != "\n\n" {
                        held.push_str(lead.trim_start_matches('\n'));
                    }
                    let room = format::MAX_CLAUSE.saturating_sub(held.chars().count());
                    if rest.len() <= room {
                        held.extend(rest.iter());
                        break;
                    }
                    held.extend(rest[..room].iter());
                    rest = &rest[room..];
                    close(&mut open, &mut out);
                    if out.len() > MAX_CLAUSES {
                        return Err(TOO_LONG.into());
                    }
                }
            }
        }
    }
    close(&mut open, &mut out);
    if out.is_empty() && tables.is_empty() {
        return Err("No words could be read from this document.".into());
    }
    if out.len() + tables.len() > MAX_CLAUSES {
        return Err(format!("This document is too long for an agreement: it has {} sections and an agreement holds {MAX_CLAUSES}. To sign the file exactly as it is, use Signatures.", out.len() + tables.len()));
    }
    Ok(Words { title: title.filter(|t| !t.is_empty()), sections: out, tables, left_out: Vec::new() })
}

/// Plain text: paragraphs are parted by empty lines. No headings are guessed.
pub(crate) fn from_text(text: &str) -> Result<Words, String> {
    let mut paras = Vec::new();
    let mut para = String::new();
    for line in text.replace("\r\n", "\n").split('\n') {
        if line.trim().is_empty() {
            if !para.is_empty() {
                paras.push(Para::Text(std::mem::take(&mut para)));
            }
        } else {
            if !para.is_empty() {
                para.push('\n');
            }
            para.push_str(line.trim_end());
        }
    }
    if !para.is_empty() {
        paras.push(Para::Text(para));
    }
    sections(paras)
}

/// Markdown: `#` headings open sections (the first `# ` line, when it is
/// the first thing in the file, is the title); everything else is kept as
/// it was written, marks included.
pub(crate) fn from_markdown(text: &str) -> Result<Words, String> {
    let mut paras = Vec::new();
    let mut para = String::new();
    let mut fenced = false;
    // Whether the line before this one, in this paragraph, was an item.
    let mut after_item = false;
    let flush = |para: &mut String, paras: &mut Vec<Para>| {
        if !para.is_empty() {
            paras.push(Para::Text(std::mem::take(para)));
        }
    };
    for line in text.replace("\r\n", "\n").split('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        let heading = (!fenced && (1..=6).contains(&hashes) && line[hashes..].starts_with(' ')).then(|| line[hashes..].trim().trim_end_matches('#').trim().to_string());
        match heading {
            Some(heading) if !heading.is_empty() => {
                flush(&mut para, &mut paras);
                after_item = false;
                paras.push(if hashes == 1 && paras.is_empty() { Para::Title(heading) } else { Para::Heading(heading) });
            }
            _ if line.trim().is_empty() && !fenced => {
                flush(&mut para, &mut paras);
                after_item = false;
            }
            _ => {
                // A line that only looks like an item ("30. After that...",
                // carried over from the line above) stays as it was written:
                // an item opens a paragraph, or follows an item or a line
                // that ends in a colon.
                let may_be_item = !fenced && (para.is_empty() || after_item || para.ends_with(':'));
                if !para.is_empty() {
                    para.push('\n');
                }
                // "* item", "+ item" and "1. item" are items as "- item" is.
                let start = line.trim_start();
                let numbered = start.split_once(". ").filter(|(n, _)| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit())).map(|(_, rest)| rest);
                let item = if !may_be_item { None } else { start.strip_prefix("* ").or_else(|| start.strip_prefix("+ ")).or(numbered) };
                match item {
                    Some(item) if !item.trim().is_empty() => {
                        let under = line.starts_with("  ") || line.starts_with('\t');
                        para.push_str(if under { "  - " } else { "- " });
                        para.push_str(item.trim());
                        after_item = true;
                    }
                    _ => {
                        para.push_str(line.trim_end());
                        after_item = may_be_item && start.starts_with("- ");
                    }
                }
            }
        }
    }
    flush(&mut para, &mut paras);
    sections(paras)
}

/// The runs of a paragraph as the words an agreement stores: `**bold**`
/// and `*italic*` where the mark stands at the edges of words. Where it
/// cannot (bold inside a word), the words come across without it.
fn marked(runs: &[(String, bool, bool)]) -> String {
    // Neighbors of one look are one run.
    let mut joined: Vec<(String, bool, bool)> = Vec::new();
    for (text, bold, italic) in runs {
        match joined.last_mut() {
            Some((held, b, i)) if b == bold && i == italic => held.push_str(text),
            _ => joined.push((text.clone(), *bold, *italic)),
        }
    }
    let mut out = String::new();
    for (n, (text, bold, italic)) in joined.iter().enumerate() {
        let core = text.trim();
        let mark = match (bold, italic) {
            (true, true) => "***",
            (true, false) => "**",
            (false, true) => "*",
            (false, false) => "",
        };
        let inside = |c: char, open: bool| c.is_alphanumeric() || matches!(c, '"' | '\'') || if open { matches!(c, '(' | '[') } else { matches!(c, ')' | ']' | '.') };
        let after = text[text.trim_end().len()..].chars().next().or_else(|| joined.get(n + 1).and_then(|(next, ..)| next.chars().next()));
        let before = text[..text.len() - text.trim_start().len()].chars().next_back().or_else(|| out.chars().next_back());
        let fits = !mark.is_empty()
            && !core.contains(['*', '\n'])
            && core.chars().next().is_some_and(|c| inside(c, true))
            && core.chars().next_back().is_some_and(|c| inside(c, false))
            && !before.is_some_and(|c| c.is_alphanumeric() || c == '*')
            && !after.is_some_and(|c| c.is_alphanumeric() || c == '*');
        if fits {
            let lead = &text[..text.len() - text.trim_start().len()];
            let trail = &text[text.trim_end().len()..];
            out.push_str(&format!("{lead}{mark}{core}{mark}{trail}"));
        } else {
            // A star in a Word file is a star: it is written as a plain one, never read as a mark.
            out.push_str(&text.replace('*', "\\*"));
        }
    }
    out
}

/// The text of each footnote or endnote of a Word file, by its number.
fn notes_of(xml: &str, element: &str) -> std::collections::HashMap<String, String> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut notes = std::collections::HashMap::new();
    let mut open: Option<(String, String)> = None;
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e)) if e.name().as_ref() == element => {
                let attribute = |key: &str| e.attributes().flatten().find(|a| a.key.as_ref() == key).map(|a| a.value.to_string());
                // The separators Word keeps among the notes are not notes.
                open = match (attribute("w:id"), attribute("w:type")) {
                    (Some(id), None) => Some((id, String::new())),
                    _ => None,
                };
            }
            Ok(Event::Start(e)) if e.name().as_ref() == "w:t" => in_text = true,
            Ok(Event::End(e)) if e.name().as_ref() == "w:t" => in_text = false,
            Ok(Event::End(e)) if e.name().as_ref() == "w:p" => {
                if let Some((_, text)) = open.as_mut() {
                    text.push(' ');
                }
            }
            Ok(Event::Text(t)) if in_text => {
                if let Some((_, text)) = open.as_mut() {
                    text.push_str(&t.xml_content(quick_xml::XmlVersion::Implicit1_0));
                }
            }
            Ok(Event::GeneralRef(r)) if in_text => {
                if let Some((_, text)) = open.as_mut() {
                    match r.resolve_char_ref() {
                        Ok(Some(ch)) => text.push(ch),
                        _ => {
                            let name: &str = &r;
                            text.push_str(quick_xml::escape::resolve_predefined_entity(name).unwrap_or(""));
                        }
                    }
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == element => {
                if let Some((id, text)) = open.take() {
                    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !text.is_empty() {
                        notes.insert(id, text);
                    }
                }
            }
            _ => {}
        }
    }
    notes
}

/// A Word file: the paragraphs of its main text, with "Title" and
/// "Heading" styles as the title and the headings. Lists come across as
/// items, bold and italic as marks, a table as a table, and a footnote as
/// an item under the paragraph it was marked on. Pictures, comments and
/// text boxes do not come across and are named; tracked changes come
/// across as changed.
pub(crate) fn from_docx(bytes: &[u8]) -> Result<Words, String> {
    use quick_xml::events::Event;
    use std::io::Read;
    const NOT_WORD: &str = "This file could not be read as a Word document (.docx).";
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| NOT_WORD.to_string())?;
    let mut xml = String::new();
    archive.by_name("word/document.xml").map_err(|_| NOT_WORD.to_string())?.take(64 * 1024 * 1024 + 1).read_to_string(&mut xml).map_err(|_| NOT_WORD.to_string())?;
    if xml.len() > 64 * 1024 * 1024 {
        return Err(TOO_LONG.into());
    }
    let mut notes = std::collections::HashMap::new();
    for (file, element, kind) in [("word/footnotes.xml", "w:footnote", "f"), ("word/endnotes.xml", "w:endnote", "e")] {
        let mut held = String::new();
        if let Ok(entry) = archive.by_name(file) {
            if entry.take(16 * 1024 * 1024).read_to_string(&mut held).is_ok() {
                notes.extend(notes_of(&held, element).into_iter().map(|(id, text)| (format!("{kind}{id}"), text)));
            }
        }
    }

    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut paras: Vec<Para> = Vec::new();
    let mut left_out: Vec<&'static str> = Vec::new();
    let note = |what: &'static str, left_out: &mut Vec<&'static str>| {
        if !left_out.contains(&what) {
            left_out.push(what);
        }
    };
    // Depths: inside a table, inside something whose text is not the
    // document's own (a deleted run, a text box, a picture's description).
    let (mut in_table, mut skipping) = (0u32, 0u32);
    let (mut in_para, mut in_text) = (false, false);
    let mut style = String::new();
    // The paragraph's words in runs: (words, bold, italic).
    let mut runs: Vec<(String, bool, bool)> = Vec::new();
    // Inside a run, inside the paragraph's own settings, and the run's look.
    let (mut in_run, mut in_para_settings, mut bold, mut italic) = (false, false, false, false);
    // A list paragraph and whether it sits under another item; the notes marked in it.
    let (mut listed, mut under) = (false, false);
    let mut marked_notes: Vec<String> = Vec::new();
    // The table being read: its rows of cells.
    let mut table: Vec<Vec<String>> = Vec::new();
    // How much has been read: a document past what an agreement holds is refused there and then.
    let mut read_so_far = 0usize;
    fn say(runs: &mut Vec<(String, bool, bool)>, words: &str, bold: bool, italic: bool) {
        match runs.last_mut() {
            Some((held, b, i)) if *b == bold && *i == italic => held.push_str(words),
            _ => runs.push((words.to_string(), bold, italic)),
        }
    }
    loop {
        let event = reader.read_event().map_err(|_| NOT_WORD.to_string())?;
        let (start, empty) = (matches!(event, Event::Start(_)), matches!(event, Event::Empty(_)));
        match &event {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name();
                match name.as_ref() {
                    "w:tbl" if start => {
                        in_table += 1;
                        if in_table == 1 {
                            table.clear();
                        }
                    }
                    // One row and one cell past what a table holds are kept, so the table reads as too large.
                    "w:tr" if start && in_table == 1 && table.len() <= format::MAX_TABLE_ROWS => table.push(Vec::new()),
                    "w:tc" if start && in_table == 1 => {
                        if let Some(row) = table.last_mut().filter(|row| row.len() <= format::MAX_TABLE_COLUMNS) {
                            row.push(String::new());
                        }
                    }
                    "w:del" | "w:moveFrom" if start => {
                        skipping += 1;
                        note("tracked changes (the text came across as changed)", &mut left_out);
                    }
                    // Word writes the numbers of a list itself: the paragraph comes across as an item.
                    "w:numPr" if in_para => listed = true,
                    "w:ilvl" if in_para => under = e.attributes().flatten().any(|a| a.key.as_ref() == "w:val" && a.value.as_ref() != "0"),
                    "w:pPr" if in_para && start => in_para_settings = true,
                    "w:r" if in_para && start => {
                        in_run = true;
                        bold = false;
                        italic = false;
                    }
                    "w:b" | "w:i" if in_run && !in_para_settings => {
                        let off = e.attributes().flatten().any(|a| a.key.as_ref() == "w:val" && matches!(a.value.as_ref(), "0" | "false" | "off"));
                        if name.as_ref() == "w:b" {
                            bold = !off;
                        } else {
                            italic = !off;
                        }
                    }
                    "w:txbxContent" if start => {
                        skipping += 1;
                        note("text boxes", &mut left_out);
                    }
                    "w:ins" | "w:moveTo" => note("tracked changes (the text came across as changed)", &mut left_out),
                    "w:drawing" | "w:pict" | "w:object" => {
                        note("pictures", &mut left_out);
                        if start {
                            skipping += 1;
                        }
                    }
                    "w:footnoteReference" | "w:endnoteReference" => {
                        let kind = if name.as_ref() == "w:footnoteReference" { "f" } else { "e" };
                        let id = e.attributes().flatten().find(|a| a.key.as_ref() == "w:id").map(|a| format!("{kind}{}", a.value));
                        // A footnote comes across once, as an item under the paragraph it was marked on.
                        match id.filter(|_| in_para && in_table == 0).and_then(|id| notes.remove(&id)) {
                            Some(said) => {
                                read_so_far += said.len();
                                marked_notes.push(said);
                            }
                            None => note("footnotes", &mut left_out),
                        }
                    }
                    "w:commentReference" => note("comments", &mut left_out),
                    "w:p" if start && skipping == 0 => {
                        in_para = true;
                        runs.clear();
                        style.clear();
                        listed = false;
                        under = false;
                        in_run = false;
                        in_para_settings = false;
                    }
                    "w:pStyle" if in_para => {
                        if let Some(value) = e.attributes().flatten().find(|a| a.key.as_ref() == "w:val") {
                            style = value.value.to_string();
                        }
                    }
                    "w:t" if start && in_para && skipping == 0 => in_text = true,
                    "w:tab" if in_para && skipping == 0 => say(&mut runs, "\t", false, false),
                    "w:br" | "w:cr" if in_para && skipping == 0 => say(&mut runs, "\n", false, false),
                    _ => {}
                }
                let _ = empty;
            }
            Event::Text(t) if in_text => say(&mut runs, &t.xml_content(quick_xml::XmlVersion::Implicit1_0), bold && in_run, italic && in_run),
            // "&amp;" and "&#233;" arrive as their own events.
            Event::GeneralRef(r) if in_text => match r.resolve_char_ref().map_err(|_| NOT_WORD.to_string())? {
                Some(ch) => say(&mut runs, &ch.to_string(), bold && in_run, italic && in_run),
                None => {
                    let name: &str = r;
                    say(&mut runs, quick_xml::escape::resolve_predefined_entity(name).unwrap_or(""), bold && in_run, italic && in_run);
                }
            },
            Event::End(e) => match e.name().as_ref() {
                "w:pPr" => in_para_settings = false,
                "w:r" => in_run = false,
                "w:tbl" => {
                    in_table = in_table.saturating_sub(1);
                    if in_table == 0 {
                        // Cells are plain words on one line; rows are as long as the longest.
                        let mut rows: Vec<Vec<String>> = std::mem::take(&mut table)
                            .into_iter()
                            .map(|row| row.into_iter().map(|cell| cell.replace('|', "/").split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>())
                            .filter(|row| row.iter().any(|cell| !cell.is_empty()))
                            .collect();
                        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
                        rows.iter_mut().for_each(|row| row.resize(width, String::new()));
                        let fits = rows.len() <= format::MAX_TABLE_ROWS && width <= format::MAX_TABLE_COLUMNS && rows.iter().flatten().all(|cell| cell.chars().count() <= format::MAX_CELL);
                        if rows.is_empty() {
                        } else if fits {
                            paras.push(Para::Table(rows));
                        } else {
                            note("tables too large for an agreement (100 rows of 8 columns at most, 500 characters in a cell)", &mut left_out);
                        }
                    }
                }
                "w:del" | "w:moveFrom" | "w:txbxContent" | "w:drawing" | "w:pict" | "w:object" => skipping = skipping.saturating_sub(1),
                "w:t" => in_text = false,
                "w:p" if in_para && skipping == 0 && in_table > 0 => {
                    in_para = false;
                    let read: String = std::mem::take(&mut runs).into_iter().map(|(words, ..)| words).collect();
                    if let Some(cell) = table.last_mut().and_then(|row| row.last_mut()) {
                        if !cell.is_empty() {
                            cell.push(' ');
                        }
                        cell.push_str(read.trim());
                    }
                }
                "w:p" if in_para && skipping == 0 => {
                    in_para = false;
                    let lower = style.to_ascii_lowercase();
                    let held = std::mem::take(&mut runs);
                    let plain: String = held.iter().map(|(words, ..)| words.as_str()).collect();
                    if !plain.trim().is_empty() {
                        paras.push(if lower == "title" {
                            Para::Title(plain)
                        } else if lower.starts_with("heading") {
                            Para::Heading(plain)
                        } else if listed {
                            Para::Item(under, marked(&held))
                        } else {
                            Para::Text(marked(&held))
                        });
                    }
                    for said in marked_notes.drain(..) {
                        paras.push(Para::Item(listed, said.replace('*', "\\*")));
                    }
                }
                _ => {}
            },
            _ => {}
        }
        if let Event::Text(t) = &event {
            read_so_far += t.len();
        }
        if read_so_far > MAX_WORDS * 4 {
            return Err(TOO_LONG.into());
        }
    }
    let mut words = sections(paras)?;
    words.left_out = left_out.into_iter().map(str::to_string).collect();
    Ok(words)
}

/// A PDF: the text its pages hold, as paragraphs. A PDF says where each
/// letter sits and not what is a heading, so headings arrive as plain
/// paragraphs, and what is not text does not arrive at all. A scan holds
/// pictures of words and no words.
pub(crate) fn from_pdf(bytes: &[u8]) -> Result<Words, String> {
    const NOT_READ: &str = "This PDF could not be read. Save it as a Word file (.docx) or as text and bring that in. To sign the PDF exactly as it is, use Signatures.";
    const NO_WORDS: &str = "This PDF holds no words that can be read: it may be a scan. To sign the PDF exactly as it is, use Signatures.";
    // The reader meets files written by every program there is, and stops
    // the thread on some of them: that is caught here and said plainly.
    let owned = bytes.to_vec();
    let text = std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&owned))
        .map_err(|_| NOT_READ.to_string())?
        .map_err(|_| NOT_READ.to_string())?;
    if text.trim().is_empty() {
        return Err(NO_WORDS.into());
    }
    // A page break arrives as a form feed: a paragraph ends there.
    let mut words = from_text(&text.replace('\u{c}', "\n\n"))?;
    words.left_out = vec!["headings as headings".to_string(), "tables, pictures and page layout".to_string()];
    Ok(words)
}

/// Reads a document by what its name says it is.
pub(crate) fn read(name: &str, bytes: &[u8]) -> Result<Words, String> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err("This document is too large to bring in (20 MB at most).".into());
    }
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    // A mark some programs put at the start of a text file is not part of its words.
    let as_text = || String::from_utf8(bytes.to_vec()).map(|text| text.trim_start_matches('\u{feff}').to_string()).map_err(|_| "This file is not text that can be read (UTF-8).".to_string());
    match extension.as_str() {
        "docx" => from_docx(bytes),
        "md" | "markdown" => from_markdown(&as_text()?),
        "txt" | "text" => from_text(&as_text()?),
        "pdf" => from_pdf(bytes),
        "doc" | "odt" | "rtf" | "pages" => Err("Save this document as a Word file (.docx) or as text first, then bring that in.".into()),
        _ => Err("Bring in a Word file (.docx), a PDF, Markdown (.md) or plain text (.txt).".into()),
    }
}

/// The draft a document becomes: its words as written clauses, in the
/// agreement format, with nothing else decided.
pub(crate) fn draft(name: &str, words: &Words) -> Value {
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name).trim();
    let title = words.title.clone().unwrap_or_else(|| clip(stem, format::MAX_TITLE));
    let table = |rows: &Vec<Vec<String>>| json!({ "block": "table", "rows": rows });
    let mut blocks: Vec<Value> = Vec::new();
    for (n, (heading, text)) in words.sections.iter().enumerate() {
        blocks.extend(words.tables.iter().filter(|(before, _)| *before == n).map(|(_, rows)| table(rows)));
        blocks.push(match heading {
            Some(heading) => json!({ "block": "clause", "heading": heading, "text": text }),
            None => json!({ "block": "clause", "text": text }),
        });
    }
    blocks.extend(words.tables.iter().filter(|(before, _)| *before >= words.sections.len()).map(|(_, rows)| table(rows)));
    json!({ "format": "flowsta.agreement.v1", "title": if title.is_empty() { "Untitled".to_string() } else { title }, "blocks": blocks })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF showing `line`, written out by hand.
    fn pdf(line: &str) -> Vec<u8> {
        let stream = if line.is_empty() { String::new() } else { format!("BT /F1 12 Tf 72 720 Td ({line}) Tj ET") };
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for offset in offsets {
            out.push_str(&format!("{offset:010} 00000 n \n"));
        }
        out.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
        out.into_bytes()
    }

    fn docx(document: &str) -> Vec<u8> {
        use std::io::Write;
        let mut out = std::io::Cursor::new(Vec::new());
        {
            let mut archive = zip::ZipWriter::new(&mut out);
            archive.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            archive.write_all(document.as_bytes()).unwrap();
            archive.finish().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn plain_text_becomes_one_section_of_its_paragraphs() {
        let words = from_text("Dana delivers the design.\r\nIn three stages.\n\n\nAcme pays within 14 days.\n").unwrap();
        assert_eq!(words.title, None);
        assert_eq!(words.sections, [(None, "Dana delivers the design.\nIn three stages.\n\nAcme pays within 14 days.".to_string())]);
        assert!(from_text(" \n\n").is_err());
    }

    #[test]
    fn markdown_headings_open_sections_and_the_first_is_the_title() {
        let words = from_markdown("# Web design\n\nBetween Acme and Dana.\n\n## The work\nThree stages.\n\n```\n# not a heading\n```\n\n## Payment ##\n\n- 50% up front\n- 50% at the end\n\n### Nothing under this\n").unwrap();
        assert_eq!(words.title.as_deref(), Some("Web design"));
        assert_eq!(
            words.sections,
            [
                (None, "Between Acme and Dana.".to_string()),
                (Some("The work".to_string()), "Three stages.\n\n```\n# not a heading\n```".to_string()),
                (Some("Payment".to_string()), "- 50% up front\n- 50% at the end".to_string()),
                (None, "Nothing under this".to_string()),
            ]
        );
        // A `#` heading further down is a heading, not the title.
        assert_eq!(from_markdown("Words first.\n\n# Later\n\nMore.").unwrap().title, None);
    }

    #[test]
    fn a_word_file_gives_its_paragraphs_and_names_what_it_leaves() {
        let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Web design</w:t></w:r></w:p>
            <w:p><w:r><w:t xml:space="preserve">Between Acme &amp; </w:t></w:r><w:r><w:t>Dana.</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>The work</w:t></w:r></w:p>
            <w:p><w:r><w:t>Three</w:t><w:tab/><w:t>stages</w:t><w:br/><w:t>in all.</w:t></w:r><w:del><w:r><w:delText>Four stages.</w:delText></w:r></w:del><w:ins><w:r><w:t> Agreed.</w:t></w:r></w:ins><w:r><w:footnoteReference w:id="1"/></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>A cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            <w:p><w:r><w:drawing><wp:docPr descr="x"/></w:drawing></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:hyperlink r:id="rId5"><w:r><w:t>Last words.</w:t></w:r></w:hyperlink></w:p>
        </w:body></w:document>"#;
        let words = from_docx(&docx(document)).unwrap();
        assert_eq!(words.title.as_deref(), Some("Web design"));
        assert_eq!(words.sections[0], (None, "Between Acme & Dana.".to_string()));
        assert_eq!(words.left_out, ["tracked changes (the text came across as changed)", "footnotes", "pictures"]);
        assert_eq!(words.sections[1].1, "Three\tstages\nin all. Agreed.");
        // The table stands where it stood: the list item after it opens the next words.
        assert_eq!(words.sections[2], (None, "- Last words.".to_string()));
        assert_eq!(words.tables, [(2, vec![vec!["A cell".to_string()]])]);
        assert!(from_docx(b"not a zip").is_err());
    }

    #[test]
    fn a_word_file_keeps_its_lists_bold_tables_and_footnotes() {
        let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Payment</w:t></w:r></w:p>
            <w:p><w:pPr><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:t xml:space="preserve">The </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Fee</w:t></w:r><w:r><w:t xml:space="preserve"> is </w:t></w:r><w:r><w:rPr><w:i/><w:b w:val="0"/></w:rPr><w:t xml:space="preserve">due </w:t></w:r><w:r><w:t>when:</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>the files are delivered</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>in</w:t><w:br/><w:t>writing</w:t></w:r></w:p>
            <w:p><w:r><w:t>un</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>believ</w:t></w:r><w:r><w:t>able, 2</w:t></w:r><w:r><w:rPr><w:b/><w:i/></w:rPr><w:t>(net)</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Role</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Day</w:t></w:r></w:p><w:p><w:r><w:t>rate | net</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>Designer</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>
            <w:p><w:r><w:t>After the table.</w:t></w:r></w:p>
        </w:body></w:document>"#;
        let footnotes = r#"<?xml version="1.0"?><w:footnotes xmlns:w="x"><w:footnote w:type="separator" w:id="0"><w:p><w:r><w:t>sep</w:t></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:t xml:space="preserve"> Net of </w:t></w:r><w:r><w:t>tax.</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
        let mut bytes = std::io::Cursor::new(Vec::new());
        {
            use std::io::Write;
            let mut archive = zip::ZipWriter::new(&mut bytes);
            for (name, body) in [("word/document.xml", document), ("word/footnotes.xml", footnotes)] {
                archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                archive.write_all(body.as_bytes()).unwrap();
            }
            archive.finish().unwrap();
        }
        let words = from_docx(&bytes.into_inner()).unwrap();
        assert_eq!(
            words.sections,
            [
                (Some("Payment".to_string()), "The **Fee** is *due* when:\n- Net of tax.\n- the files are delivered\n  - in writing\n\nunbelievable, 2(net)".to_string()),
                (None, "After the table.".to_string()),
            ]
        );
        assert_eq!(words.tables, [(1, vec![vec!["Role".to_string(), "Day rate / net".to_string()], vec!["Designer".to_string(), String::new()]])]);
        assert!(words.left_out.is_empty());
        // The draft holds the table between the clauses, and the check takes all of it.
        let draft = draft("terms.docx", &words);
        let kinds: Vec<&str> = draft["blocks"].as_array().unwrap().iter().map(|b| b["block"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["clause", "table", "clause"]);
        // Nothing is wrong with it but the people it does not name yet.
        let problems = format::check(&draft).unwrap_err();
        assert!(problems.iter().all(|p| p.says.contains("parties") || p.at.contains("parties") || p.at == "blocks"), "{problems:?}");
        let lines: Vec<(u8, String)> = format::clause_lines(1, &words.sections[0].1).into_iter().map(|l| (l.level, l.text)).collect();
        assert_eq!(lines.iter().map(|(level, text)| (*level, text.as_str())).collect::<Vec<_>>(), [(1, "The **Fee** is *due* when:"), (2, "Net of tax."), (2, "the files are delivered"), (3, "in writing"), (1, "unbelievable, 2(net)")]);
    }

    #[test]
    fn a_star_in_a_word_file_is_a_plain_star() {
        let document = r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t xml:space="preserve">Due in *2026* and </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>paid</w:t></w:r><w:r><w:t>.</w:t></w:r></w:p></w:body></w:document>"#;
        let words = from_docx(&docx(document)).unwrap();
        assert_eq!(words.sections[0].1, r"Due in \*2026\* and **paid**.");
    }

    #[test]
    fn a_footnote_marked_many_times_comes_across_once() {
        let marks = r#"<w:r><w:footnoteReference w:id="2"/></w:r>"#.repeat(5000);
        let document = format!(r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>Words.</w:t></w:r>{marks}</w:p></w:body></w:document>"#);
        let note = "n".repeat(100_000);
        let footnotes = format!(r#"<?xml version="1.0"?><w:footnotes xmlns:w="x"><w:footnote w:id="2"><w:p><w:r><w:t>{note}</w:t></w:r></w:p></w:footnote></w:footnotes>"#);
        let mut bytes = std::io::Cursor::new(Vec::new());
        {
            use std::io::Write;
            let mut archive = zip::ZipWriter::new(&mut bytes);
            for (name, body) in [("word/document.xml", &document), ("word/footnotes.xml", &footnotes)] {
                archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                archive.write_all(body.as_bytes()).unwrap();
            }
            archive.finish().unwrap();
        }
        let words = from_docx(&bytes.into_inner()).unwrap();
        let all: usize = words.sections.iter().map(|(_, text)| text.len()).sum();
        assert!(all < 110_000, "the note is held once, not once a mark: {all}");
        assert!(words.left_out.iter().any(|what| what == "footnotes"));
    }

    #[test]
    fn a_document_past_what_an_agreement_holds_is_refused_early() {
        let long = "a".repeat(MAX_WORDS + 1);
        assert_eq!(from_text(&long).unwrap_err(), TOO_LONG);
        let document = format!(r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:body></w:document>"#, "a".repeat(MAX_WORDS * 4 + 1));
        assert_eq!(from_docx(&docx(&document)).unwrap_err(), TOO_LONG);
        // A table of rows without end is not held: it reads as too large.
        let rows = "<w:tr><w:tc><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr>".repeat(5000);
        let document = format!(r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>Words.</w:t></w:r></w:p><w:tbl>{rows}</w:tbl></w:body></w:document>"#);
        let words = from_docx(&docx(&document)).unwrap();
        assert!(words.tables.is_empty());
        assert!(words.left_out.iter().any(|what| what.starts_with("tables too large")));
    }

    #[test]
    fn an_item_that_lands_on_the_limit_opens_the_next_clause() {
        for held in [format::MAX_CLAUSE - 4, format::MAX_CLAUSE - 3, format::MAX_CLAUSE - 1, format::MAX_CLAUSE] {
            for item in ["x", "xy"] {
                let words = sections(vec![Para::Text("a".repeat(held)), Para::Item(true, item.to_string()), Para::Item(false, "z".to_string())]).unwrap();
                assert!(words.sections.iter().all(|(_, text)| text.chars().count() <= format::MAX_CLAUSE), "{held} {item}");
                let kept: String = words.sections.iter().map(|(_, text)| text.as_str()).collect();
                assert!(kept.contains(item) && kept.contains('z'));
            }
        }
    }

    #[test]
    fn a_wrapped_line_that_looks_like_an_item_keeps_its_words() {
        let words = from_markdown("The fee is due on day\n30. After that interest accrues.\n+ 20% VAT is added\n* as noted\n\n1. first\n2. second\n* third\n").unwrap();
        assert_eq!(words.sections[0].1, "The fee is due on day\n30. After that interest accrues.\n+ 20% VAT is added\n* as noted\n\n- first\n- second\n- third");
    }

    #[test]
    fn a_heading_is_one_line_and_a_long_one_is_words() {
        let long = "word ".repeat(60);
        let document = format!(
            r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Fees</w:t><w:br/><w:t>and</w:t><w:tab/><w:t>costs</w:t></w:r></w:p>
            <w:p><w:r><w:t>Paid monthly.</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>{long}</w:t></w:r></w:p>
            </w:body></w:document>"#
        );
        let words = from_docx(&docx(&document)).unwrap();
        assert_eq!(words.sections[0].0.as_deref(), Some("Fees and costs"));
        assert!(words.sections[0].1.ends_with(long.trim()), "a heading too long to be one is kept as words");
        assert_eq!(read("a.md", "\u{feff}# Title\n\nWords.".as_bytes()).unwrap().title.as_deref(), Some("Title"));
    }

    #[test]
    fn markdown_lists_of_every_marker_are_items() {
        let words = from_markdown("# Terms\n\nDue when:\n* delivered\n+ approved\n  1. in writing\n\n```\n* not a list\n```\n2 * 3 stays").unwrap();
        assert_eq!(words.sections[0].1, "Due when:\n- delivered\n- approved\n  - in writing\n\n```\n* not a list\n```\n2 * 3 stays");
    }

    #[test]
    fn long_text_is_carried_on_in_the_next_clause_and_too_long_is_said() {
        let para = "a".repeat(format::MAX_CLAUSE + 10);
        let words = from_text(&format!("{para}\n\nshort")).unwrap();
        assert_eq!(words.sections.len(), 2);
        assert_eq!(words.sections[0].1.chars().count(), format::MAX_CLAUSE);
        assert!(words.sections.iter().all(|(_, text)| text.chars().count() <= format::MAX_CLAUSE));
        assert_eq!(words.sections.iter().map(|(_, t)| t.replace("\n\nshort", "").len()).sum::<usize>(), format::MAX_CLAUSE + 10);

        let many: String = (0..MAX_CLAUSES + 1).map(|i| format!("## Part {i}\n\nWords.\n\n")).collect();
        assert!(from_markdown(&many).unwrap_err().contains("too long for an agreement"));
    }

    #[test]
    fn the_draft_is_in_the_format_and_decides_nothing_else() {
        let words = from_markdown("# Web design\n\n## The work\n\nThree stages.").unwrap();
        let document = draft("brief.md", &words);
        assert_eq!(document, json!({ "format": "flowsta.agreement.v1", "title": "Web design", "blocks": [{ "block": "clause", "heading": "The work", "text": "Three stages." }] }));
        // Only who is agreeing is missing: the person adds that in the builder.
        let problems = format::check(&document).unwrap_err();
        assert!(problems.iter().all(|p| p.says.contains("parties") || p.at.contains("parties") || p.at == "blocks"), "{problems:?}");
        // No title in the file: its name, without the ending.
        assert_eq!(draft("Our terms.txt", &from_text("Words.").unwrap())["title"], "Our terms");
        assert!(read("scan.pdf", b"%PDF").unwrap_err().contains("Signatures"));

        // A PDF with words in it: its paragraphs come across.
        let words = read("terms.pdf", &pdf("Payment is due in thirty days.")).unwrap();
        assert!(words.sections.iter().any(|(_, text)| text.contains("Payment is due in thirty days.")), "{words:?}");
        assert!(!words.left_out.is_empty(), "a PDF always says what it could not carry");
        // A PDF with a page and no words reads as a scan.
        assert!(read("scan.pdf", &pdf("")).unwrap_err().contains("scan"));
        assert!(read("old.doc", b"x").unwrap_err().contains(".docx"));
    }
}
