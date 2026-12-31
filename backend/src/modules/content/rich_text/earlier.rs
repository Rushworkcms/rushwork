//! The form that rich text had before blocks existed. Entries still hold it, scripts may still send it,
//! and websites get it until their field is switched.

use std::collections::BTreeSet;

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    Block, DEEPEST_LIST, Data, Item, ItemMeta, ListMeta, ListStyle, Piece, Pieces, Text, link,
};
use crate::modules::content::document::writable;

const DEEPEST: usize = 8;
const MARKS: [&str; 5] = ["bold", "italic", "strike", "code", "link"];
/// Between two paragraphs in a quote or an item, which are one text in a block.
const GAP: &str = "\n\n";

pub fn is(value: &Value) -> bool {
    kind(value) == "doc"
}

pub fn clean(value: &Value) -> Result<Value, &'static str> {
    if !is(value) {
        return Err("wrong_kind");
    }
    Ok(json!({ "type": "doc", "content": blocks(value, 0)? }))
}

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or_default()
}

fn children(node: &Value) -> Result<&[Value], &'static str> {
    match node.get("content") {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(children)) => Ok(children),
        Some(_) => Err("wrong_kind"),
    }
}

fn node(kind: &str, attributes: Option<Value>, content: Vec<Value>) -> Value {
    let mut node = Map::new();
    node.insert("type".to_owned(), kind.into());
    if let Some(attributes) = attributes {
        node.insert("attrs".to_owned(), attributes);
    }
    if !content.is_empty() {
        node.insert("content".to_owned(), content.into());
    }
    node.into()
}

fn blocks(parent: &Value, depth: usize) -> Result<Vec<Value>, &'static str> {
    if depth > DEEPEST {
        return Err("too_deep");
    }
    children(parent)?
        .iter()
        .map(|child| block(child, depth))
        .collect()
}

fn block(value: &Value, depth: usize) -> Result<Value, &'static str> {
    let attribute = |name: &str| value.get("attrs").and_then(|all| all.get(name));
    Ok(match kind(value) {
        "paragraph" => node("paragraph", None, inline(value, true)?),
        "heading" => {
            // The title of the page is the first level, and it belongs to the website.
            let level = attribute("level").and_then(Value::as_u64);
            let level = level
                .filter(|level| (2..=4).contains(level))
                .ok_or("not_allowed")?;
            node(
                "heading",
                Some(json!({ "level": level })),
                inline(value, true)?,
            )
        }
        list @ ("bulletList" | "orderedList") => {
            let items: Vec<Value> = children(value)?
                .iter()
                .map(|item| match kind(item) {
                    "listItem" => Ok(node("listItem", None, blocks(item, depth + 1)?)),
                    _ => Err("not_allowed"),
                })
                .collect::<Result<_, _>>()?;
            let start = attribute("start").and_then(Value::as_u64);
            let start = start
                .filter(|start| list == "orderedList" && (2..1_000_000).contains(start))
                .map(|start| json!({ "start": start }));
            node(list, start, items)
        }
        "blockquote" => node("blockquote", None, blocks(value, depth + 1)?),
        "codeBlock" => {
            let language = attribute("language").and_then(Value::as_str);
            let language = language.filter(|language| super::code_language(language));
            node(
                "codeBlock",
                language.map(|language| json!({ "language": language })),
                inline(value, false)?,
            )
        }
        "horizontalRule" => node("horizontalRule", None, Vec::new()),
        _ => return Err("not_allowed"),
    })
}

fn inline(parent: &Value, formatted: bool) -> Result<Vec<Value>, &'static str> {
    children(parent)?
        .iter()
        .map(|child| match kind(child) {
            "hardBreak" if formatted => Ok(node("hardBreak", None, Vec::new())),
            "text" => {
                let text = child
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or("wrong_kind")?;
                if text.is_empty() || !writable(text, true) {
                    return Err("invalid_characters");
                }
                let mut done = Map::new();
                done.insert("type".to_owned(), "text".into());
                done.insert("text".to_owned(), text.into());
                let marks = marks(child)?;
                if formatted && !marks.is_empty() {
                    done.insert("marks".to_owned(), marks.into());
                }
                Ok(done.into())
            }
            _ => Err("not_allowed"),
        })
        .collect()
}

fn marks(text: &Value) -> Result<Vec<Value>, &'static str> {
    let given = match text.get("marks") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(marks)) => marks,
        Some(_) => return Err("wrong_kind"),
    };
    if !given.iter().all(|mark| MARKS.contains(&kind(mark))) {
        return Err("not_allowed");
    }
    // Always in the same order, so the same text is always the same JSON.
    MARKS
        .iter()
        .filter_map(|name| given.iter().find(|mark| kind(mark) == *name))
        .map(|mark| {
            if kind(mark) != "link" {
                return Ok(json!({ "type": kind(mark) }));
            }
            let address = mark.get("attrs").and_then(|all| all.get("href"));
            let address = link(address.and_then(Value::as_str).unwrap_or_default())?;
            Ok(json!({ "type": "link", "attrs": { "href": address } }))
        })
        .collect()
}

/// The same content gets the same ID each time it is read, so a page can follow a block from one version to the next.
pub fn fresh_id(content: &Value, taken: &BTreeSet<String>) -> String {
    let mut round = 0;
    loop {
        let mut id = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(format!("{round} {content}")));
        id.truncate(10);
        if !taken.contains(&id) {
            return id;
        }
        round += 1;
    }
}

/// Every word stays. Only a quote and an item lose what a block has no place for, and it follows them.
pub fn read(document: &Value) -> Text {
    let mut found = Vec::new();
    for node in children(document).unwrap_or_default() {
        to_blocks(node, &mut found);
    }
    let mut ids = BTreeSet::new();
    let blocks = found.into_iter().map(|data| {
        let id = fresh_id(&json!(data), &ids);
        ids.insert(id.clone());
        Block { id, data }
    });
    Text {
        blocks: blocks.collect(),
    }
}

fn to_blocks(node: &Value, found: &mut Vec<Data>) {
    let attribute = |name: &str| node.get("attrs").and_then(|all| all.get(name));
    let inner = children(node).unwrap_or_default();
    match kind(node) {
        "paragraph" => found.push(Data::Paragraph {
            text: to_pieces(node),
        }),
        "heading" => found.push(Data::Header {
            text: to_pieces(node),
            level: attribute("level")
                .and_then(Value::as_u64)
                .and_then(|level| u8::try_from(level).ok())
                .unwrap_or(super::LARGEST_HEADING),
        }),
        list @ ("bulletList" | "orderedList") => {
            let start = attribute("start").and_then(Value::as_u64);
            let style = style(list);
            found.push(Data::List {
                style,
                meta: ListMeta {
                    start: start.and_then(|start| u32::try_from(start).ok()),
                },
                items: to_items(node, style, 1),
            });
        }
        "blockquote" => {
            let mut text = Pieces::new();
            let mut after = Vec::new();
            for child in inner {
                if matches!(kind(child), "paragraph" | "heading") {
                    join(&mut text, to_pieces(child));
                } else {
                    to_blocks(child, &mut after);
                }
            }
            if !text.is_empty() || after.is_empty() {
                let caption = Pieces::new();
                found.push(Data::Quote { text, caption });
            }
            found.append(&mut after);
        }
        "codeBlock" => found.push(Data::Code {
            code: to_pieces(node)
                .into_iter()
                .map(|piece| piece.text)
                .collect(),
            language: attribute("language")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }),
        "horizontalRule" => found.push(Data::Delimiter {}),
        _ => {}
    }
}

fn style(list: &str) -> ListStyle {
    if list == "orderedList" {
        ListStyle::Ordered
    } else {
        ListStyle::Unordered
    }
}

fn join(text: &mut Pieces, mut more: Pieces) {
    if !text.is_empty() && !more.is_empty() {
        push(text, Piece::plain(GAP));
    }
    more.drain(..).for_each(|piece| push(text, piece));
}

fn push(text: &mut Pieces, piece: Piece) {
    match text.last_mut() {
        Some(last) if last.looks_like(&piece) => last.text.push_str(&piece.text),
        _ => text.push(piece),
    }
}

fn to_pieces(node: &Value) -> Pieces {
    let mut done = Pieces::new();
    for child in children(node).unwrap_or_default() {
        if kind(child) == "hardBreak" {
            push(&mut done, Piece::plain("\n"));
            continue;
        }
        let marks = child.get("marks").and_then(Value::as_array);
        let mark = |name: &str| marks.and_then(|all| all.iter().find(|mark| kind(mark) == name));
        let address = mark("link").and_then(|mark| mark.get("attrs")?.get("href")?.as_str());
        let piece = Piece {
            text: child
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            bold: mark("bold").is_some(),
            italic: mark("italic").is_some(),
            strike: mark("strike").is_some(),
            code: mark("code").is_some(),
            link: address.map(str::to_owned),
        };
        push(&mut done, piece);
    }
    done
}

/// Below the deepest level of a block, the items stand beside their parent.
fn to_items(list: &Value, own: ListStyle, depth: usize) -> Vec<Item> {
    let mut done = Vec::new();
    for node in children(list).unwrap_or_default() {
        let mut item = Item {
            content: Pieces::new(),
            meta: ItemMeta::default(),
            style: None,
            items: Vec::new(),
        };
        for child in children(node).unwrap_or_default() {
            in_item(child, depth, &mut item);
        }
        let below = if depth < DEEPEST_LIST {
            Vec::new()
        } else {
            std::mem::take(&mut item.items)
        };
        item.style = item
            .style
            .filter(|style| *style != own && !item.items.is_empty());
        done.push(item);
        done.extend(below);
    }
    done
}

fn in_item(node: &Value, depth: usize, item: &mut Item) {
    match kind(node) {
        list @ ("bulletList" | "orderedList") => {
            let style = *item.style.get_or_insert_with(|| style(list));
            let depth = if depth < DEEPEST_LIST {
                depth + 1
            } else {
                depth
            };
            item.items.extend(to_items(node, style, depth));
        }
        "blockquote" => {
            for child in children(node).unwrap_or_default() {
                in_item(child, depth, item);
            }
        }
        _ => join(&mut item.content, to_pieces(node)),
    }
}

/// Pictures have no place in it and are left out. The field does not allow them while it has this form.
pub fn write(text: &Text) -> Value {
    let content = text.blocks.iter().flat_map(|block| from_block(&block.data));
    json!({ "type": "doc", "content": content.collect::<Vec<_>>() })
}

fn from_block(data: &Data) -> Vec<Value> {
    match data {
        Data::Paragraph { text } => vec![node("paragraph", None, from_pieces(text))],
        Data::Header { text, level } => {
            let level = Some(json!({ "level": level }));
            vec![node("heading", level, from_pieces(text))]
        }
        Data::List { style, meta, items } => vec![from_items(*style, meta.start, items)],
        Data::Quote { text, caption } => {
            let mut inner = paragraphs(text);
            if !caption.is_empty() {
                inner.push(node("paragraph", None, from_pieces(caption)));
            }
            vec![node("blockquote", None, inner)]
        }
        Data::Image { .. } => Vec::new(),
        Data::Table { content, .. } => {
            let row = |row: &Vec<Pieces>| {
                let mut line = Pieces::new();
                for cell in row {
                    if !line.is_empty() {
                        push(&mut line, Piece::plain(" | "));
                    }
                    cell.iter().for_each(|piece| push(&mut line, piece.clone()));
                }
                node("paragraph", None, from_pieces(&line))
            };
            content.iter().map(row).collect()
        }
        Data::Code { code, language } => {
            let text = (!code.is_empty()).then(|| json!({ "type": "text", "text": code }));
            let language = language.as_ref().map(|name| json!({ "language": name }));
            vec![node("codeBlock", language, text.into_iter().collect())]
        }
        Data::Delimiter {} => vec![node("horizontalRule", None, Vec::new())],
    }
}

fn from_items(style: ListStyle, start: Option<u32>, items: &[Item]) -> Value {
    let done = items.iter().map(|item| {
        let mut inner = paragraphs(&item.content);
        if !item.items.is_empty() {
            inner.push(from_items(item.style.unwrap_or(style), None, &item.items));
        }
        node("listItem", None, inner)
    });
    let name = if style == ListStyle::Ordered {
        "orderedList"
    } else {
        "bulletList"
    };
    node(
        name,
        start.map(|start| json!({ "start": start })),
        done.collect(),
    )
}

/// One for each part between two gaps.
fn paragraphs(text: &Pieces) -> Vec<Value> {
    let mut parts = vec![Pieces::new()];
    for piece in text {
        for (place, part) in piece.text.split(GAP).enumerate() {
            if place > 0 {
                parts.push(Pieces::new());
            }
            if let Some(last) = parts.last_mut().filter(|_| !part.is_empty()) {
                last.push(Piece {
                    text: part.to_owned(),
                    ..piece.clone()
                });
            }
        }
    }
    let parts = parts.iter();
    parts
        .map(|part| node("paragraph", None, from_pieces(part)))
        .collect()
}

fn from_pieces(text: &Pieces) -> Vec<Value> {
    let mut done = Vec::new();
    for piece in text {
        let on = [piece.bold, piece.italic, piece.strike, piece.code];
        let on = MARKS.iter().zip(on).filter(|(_, on)| *on);
        let mut marks: Vec<Value> = on.map(|(name, _)| json!({ "type": name })).collect();
        if let Some(address) = &piece.link {
            marks.push(json!({ "type": "link", "attrs": { "href": address } }));
        }
        for (place, line) in piece.text.split('\n').enumerate() {
            if place > 0 {
                done.push(json!({ "type": "hardBreak" }));
            }
            if line.is_empty() {
                continue;
            }
            let mut text = Map::new();
            text.insert("type".to_owned(), "text".into());
            text.insert("text".to_owned(), line.into());
            if !marks.is_empty() {
                text.insert("marks".to_owned(), marks.clone().into());
            }
            done.push(text.into());
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    #[test]
    fn only_known_parts_are_kept() {
        let given = json!({ "type": "doc", "content": [
            { "type": "heading", "attrs": { "level": 2, "style": "color:red" }, "content": [text("Hello")] },
            { "type": "paragraph", "onclick": "x", "content": [
                { "type": "text", "text": "a", "marks": [
                    { "type": "link", "attrs": { "href": "/a", "target": "_blank", "class": "x" } }, { "type": "bold" } ] },
                { "type": "hardBreak" } ] },
            { "type": "orderedList", "attrs": { "start": 1, "type": null }, "content": [
                { "type": "listItem", "content": [{ "type": "paragraph", "content": [text("one")] }] }] },
        ] });
        let kept = json!({ "type": "doc", "content": [
            { "type": "heading", "attrs": { "level": 2 }, "content": [text("Hello")] },
            { "type": "paragraph", "content": [
                { "type": "text", "text": "a", "marks": [{ "type": "bold" }, { "type": "link", "attrs": { "href": "/a" } }] },
                { "type": "hardBreak" } ] },
            { "type": "orderedList", "content": [
                { "type": "listItem", "content": [{ "type": "paragraph", "content": [text("one")] }] }] },
        ] });
        assert_eq!(clean(&given).unwrap(), kept);
        assert_eq!(
            clean(&kept).unwrap(),
            kept,
            "cleaning twice changes nothing"
        );
    }

    #[test]
    fn everything_else_is_refused() {
        let doc = |node: Value| json!({ "type": "doc", "content": [node] });
        let mut deep = json!({ "type": "paragraph" });
        for _ in 0..12 {
            deep = json!({ "type": "blockquote", "content": [deep] });
        }
        for bad in [
            json!("text"),
            json!({ "type": "paragraph" }),
            doc(json!({ "type": "iframe" })),
            doc(json!({ "type": "heading", "attrs": { "level": 1 } })),
            doc(json!({ "type": "paragraph", "content": [{ "type": "image" }] })),
            doc(
                json!({ "type": "paragraph", "content": [{ "type": "text", "text": "a", "marks": [{ "type": "color" }] }] }),
            ),
            doc(
                json!({ "type": "paragraph", "content": [{ "type": "text", "text": "a", "marks": [{ "type": "link", "attrs": { "href": "javascript:x" } }] }] }),
            ),
            doc(deep),
        ] {
            assert!(clean(&bad).is_err(), "{bad}");
        }
    }

    fn node_of(kind: &str, content: Vec<Value>) -> Value {
        json!({ "type": kind, "content": content })
    }

    #[test]
    fn a_text_goes_into_blocks_and_back() {
        let line = |words: &str| node_of("paragraph", vec![text(words)]);
        let given = json!({ "type": "doc", "content": [
            { "type": "heading", "attrs": { "level": 3 }, "content": [text("Care")] },
            { "type": "paragraph", "content": [
                text("Wash "), { "type": "text", "text": "cold", "marks": [{ "type": "bold" }, { "type": "link", "attrs": { "href": "/cold" } }] },
                { "type": "hardBreak" }, text("and dry.") ] },
            { "type": "paragraph" },
            { "type": "orderedList", "attrs": { "start": 4 }, "content": [
                node_of("listItem", vec![line("one"), line("still one"), node_of("bulletList", vec![node_of("listItem", vec![line("deeper")])])]),
                node_of("listItem", vec![line("two")]) ] },
            node_of("blockquote", vec![line("First."), line("Second.")]),
            { "type": "codeBlock", "attrs": { "language": "rust" }, "content": [text("a\nb")] },
            { "type": "horizontalRule" },
        ] });
        let blocks = read(&given);
        assert_eq!(write(&blocks), given);
        assert_eq!(read(&given), blocks, "each block keeps its ID");
        let value = blocks.to_value();
        assert_eq!(
            value["blocks"][3]["data"],
            json!({
                "style": "ordered", "meta": { "start": 4 }, "items": [
                    { "content": [{ "text": "one\n\nstill one" }], "style": "unordered", "items": [{ "content": [{ "text": "deeper" }], "items": [] }] },
                    { "content": [{ "text": "two" }], "items": [] },
                ],
            })
        );
    }

    #[test]
    fn every_word_of_an_earlier_text_stays() {
        let line = |words: &str| node_of("paragraph", vec![text(words)]);
        let mut deep = line("w9");
        for level in (4..9).rev() {
            let item = node_of("listItem", vec![line(&format!("w{level}")), deep]);
            deep = node_of("bulletList", vec![item]);
        }
        let inside = node_of(
            "listItem",
            vec![
                line("w3"),
                node_of("codeBlock", vec![text("w10")]),
                node_of("blockquote", vec![line("w11")]),
            ],
        );
        let given = json!({ "type": "doc", "content": [
            node_of("blockquote", vec![line("w1"), node_of("bulletList", vec![inside]), line("w2"), node_of("blockquote", vec![line("w12")])]),
            deep,
        ] });
        let given = clean(&given).unwrap();
        let blocks = read(&given).to_value();
        let again = super::super::clean(&blocks, &super::super::TextRules::default(), true);
        assert_eq!(
            again.unwrap().unwrap().to_value(),
            blocks,
            "what was read can be saved"
        );
        for number in 1..=12 {
            assert!(
                blocks.to_string().contains(&format!("w{number}")),
                "w{number} {blocks}"
            );
        }
        assert_eq!(
            blocks["blocks"][0]["data"]["text"],
            json!([{ "text": "w1\n\nw2" }])
        );
        assert_eq!(blocks["blocks"][1]["type"], "list");
    }
}
