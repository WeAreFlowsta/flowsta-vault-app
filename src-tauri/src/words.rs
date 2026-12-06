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
}

/// What was read out of a document.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Words {
    pub title: Option<String>,
    /// Each section: its heading, if it has one, and its text.
    pub sections: Vec<(Option<String>, String)>,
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

fn clip(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// Paragraphs become sections: a heading opens one, the text under it is
/// its words. Text longer than a clause holds is carried on in the next.
fn sections(paras: Vec<Para>) -> Result<Words, String> {
    let mut title = None;
    let mut out: Vec<(Option<String>, String)> = Vec::new();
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
    for para in paras {
        match para {
            Para::Title(text) if title.is_none() && out.is_empty() && open.is_none() => title = Some(clip(text.trim(), format::MAX_TITLE)),
            Para::Title(text) | Para::Heading(text) => {
                close(&mut open, &mut out);
                open = Some((Some(clip(text.trim(), format::MAX_TITLE)), String::new()));
            }
            Para::Text(text) => {
                let text = text.trim_end();
                if text.trim().is_empty() {
                    continue;
                }
                let mut rest: Vec<char> = text.chars().collect();
                // A paragraph that does not fit beside what is held starts the next clause.
                let held = open.as_ref().map(|(_, held)| held.chars().count()).unwrap_or(0);
                if held > 0 && held + 2 + rest.len() > format::MAX_CLAUSE {
                    close(&mut open, &mut out);
                }
                // One paragraph longer than a clause is cut where a clause ends.
                loop {
                    let (_, held) = open.get_or_insert((None, String::new()));
                    if !held.is_empty() {
                        held.push_str("\n\n");
                    }
                    let room = format::MAX_CLAUSE - held.chars().count();
                    if rest.len() <= room {
                        held.extend(rest.drain(..));
                        break;
                    }
                    held.extend(rest.drain(..room));
                    close(&mut open, &mut out);
                }
            }
        }
    }
    close(&mut open, &mut out);
    if out.is_empty() {
        return Err("No words could be read from this document.".into());
    }
    if out.len() > MAX_CLAUSES {
        return Err(format!("This document is too long for an agreement: it has {} sections and an agreement holds {MAX_CLAUSES}. To sign the file exactly as it is, use Signatures.", out.len()));
    }
    Ok(Words { title: title.filter(|t| !t.is_empty()), sections: out, left_out: Vec::new() })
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
                paras.push(if hashes == 1 && paras.is_empty() { Para::Title(heading) } else { Para::Heading(heading) });
            }
            _ if line.trim().is_empty() && !fenced => flush(&mut para, &mut paras),
            _ => {
                if !para.is_empty() {
                    para.push('\n');
                }
                para.push_str(line.trim_end());
            }
        }
    }
    flush(&mut para, &mut paras);
    sections(paras)
}

/// A Word file: the paragraphs of its main text, with "Title" and
/// "Heading" styles as the title and the headings. Tables, pictures,
/// footnotes, comments and text boxes do not come across and are named;
/// tracked changes come across as changed.
pub(crate) fn from_docx(bytes: &[u8]) -> Result<Words, String> {
    use quick_xml::events::Event;
    use std::io::Read;
    const NOT_WORD: &str = "This file could not be read as a Word document (.docx).";
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| NOT_WORD.to_string())?;
    let mut xml = String::new();
    archive.by_name("word/document.xml").map_err(|_| NOT_WORD.to_string())?.take(64 * 1024 * 1024).read_to_string(&mut xml).map_err(|_| NOT_WORD.to_string())?;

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
    let (mut text, mut style) = (String::new(), String::new());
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
                        note("tables", &mut left_out);
                    }
                    "w:del" | "w:moveFrom" if start => {
                        skipping += 1;
                        note("tracked changes (the text came across as changed)", &mut left_out);
                    }
                    // Word writes the numbers of a numbered list itself: they are not in the text.
                    "w:numPr" if in_para => note("the numbers and bullets of lists", &mut left_out),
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
                    "w:footnoteReference" | "w:endnoteReference" => note("footnotes", &mut left_out),
                    "w:commentReference" => note("comments", &mut left_out),
                    "w:p" if start && in_table == 0 && skipping == 0 => {
                        in_para = true;
                        text.clear();
                        style.clear();
                    }
                    "w:pStyle" if in_para => {
                        if let Some(value) = e.attributes().flatten().find(|a| a.key.as_ref() == "w:val") {
                            style = value.value.to_string();
                        }
                    }
                    "w:t" if start && in_para && skipping == 0 => in_text = true,
                    "w:tab" if in_para && skipping == 0 => text.push('\t'),
                    "w:br" | "w:cr" if in_para && skipping == 0 => text.push('\n'),
                    _ => {}
                }
                let _ = empty;
            }
            Event::Text(t) if in_text => text.push_str(&t.xml_content(quick_xml::XmlVersion::Implicit1_0)),
            // "&amp;" and "&#233;" arrive as their own events.
            Event::GeneralRef(r) if in_text => match r.resolve_char_ref().map_err(|_| NOT_WORD.to_string())? {
                Some(ch) => text.push(ch),
                None => {
                    let name: &str = r;
                    text.push_str(quick_xml::escape::resolve_predefined_entity(name).unwrap_or(""));
                }
            },
            Event::End(e) => match e.name().as_ref() {
                "w:tbl" => in_table = in_table.saturating_sub(1),
                "w:del" | "w:moveFrom" | "w:txbxContent" | "w:drawing" | "w:pict" | "w:object" => skipping = skipping.saturating_sub(1),
                "w:t" => in_text = false,
                "w:p" if in_para && in_table == 0 && skipping == 0 => {
                    in_para = false;
                    let lower = style.to_ascii_lowercase();
                    let read = std::mem::take(&mut text);
                    if !read.trim().is_empty() {
                        paras.push(if lower == "title" {
                            Para::Title(read)
                        } else if lower.starts_with("heading") {
                            Para::Heading(read)
                        } else {
                            Para::Text(read)
                        });
                    }
                }
                _ => {}
            },
            _ => {}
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
    let as_text = || String::from_utf8(bytes.to_vec()).map_err(|_| "This file is not text that can be read (UTF-8).".to_string());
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
    let blocks: Vec<Value> = words
        .sections
        .iter()
        .map(|(heading, text)| match heading {
            Some(heading) => json!({ "block": "clause", "heading": heading, "text": text }),
            None => json!({ "block": "clause", "text": text }),
        })
        .collect();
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
        assert_eq!(words.sections, [(None, "Between Acme & Dana.".to_string()), (Some("The work".to_string()), "Three\tstages\nin all. Agreed.\n\nLast words.".to_string())]);
        assert_eq!(words.left_out, ["tracked changes (the text came across as changed)", "footnotes", "tables", "pictures", "the numbers and bullets of lists"]);
        assert!(from_docx(b"not a zip").is_err());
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
