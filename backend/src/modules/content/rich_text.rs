//! Rich text as JSON. Only the parts named here exist, and the server writes each one again,
//! so nothing else that an editor or a script sends is ever stored.

use serde_json::{Map, Value, json};
use url::Url;

const DEEPEST: usize = 8;
const MARKS: [&str; 5] = ["bold", "italic", "strike", "code", "link"];

/// An address that a website can use without running a script.
pub fn link(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    let bad = |letter: char| letter.is_whitespace() || letter.is_control() || letter == '\\';
    if text.len() > 2048 || text.chars().any(bad) {
        return Err("invalid_link");
    }
    let on_the_site = (text.starts_with('/') && !text.starts_with("//")) || text.starts_with('#');
    let full = Url::parse(text).is_ok_and(|url| match url.scheme() {
        "http" | "https" => url.has_host() && url.username().is_empty() && url.password().is_none(),
        "mailto" | "tel" => !url.path().is_empty(),
        _ => false,
    });
    (on_the_site || full)
        .then(|| text.to_owned())
        .ok_or("invalid_link")
}

/// `None` when nothing is written.
pub fn clean(value: &Value) -> Result<Option<Value>, &'static str> {
    if kind(value) != "doc" {
        return Err("wrong_kind");
    }
    let content = blocks(value, 0)?;
    let empty = |node: &Value| kind(node) == "paragraph" && node.get("content").is_none();
    Ok((!content.iter().all(empty)).then(|| json!({ "type": "doc", "content": content })))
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
            let word = |text: &&str| {
                !text.is_empty()
                    && text.len() <= 30
                    && text
                        .chars()
                        .all(|letter| letter.is_ascii_alphanumeric() || "+-#".contains(letter))
            };
            let language = attribute("language").and_then(Value::as_str).filter(word);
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
                if text.is_empty() || !super::document::writable(text, true) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    #[test]
    fn links_never_run_a_script() {
        for good in [
            "https://example.com/a?b=c#d",
            "http://example.com",
            "/about",
            "#top",
            "mailto:you@example.com",
            "tel:+15550100",
        ] {
            assert_eq!(link(good).unwrap(), good);
        }
        for bad in [
            "",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            " java\nscript:alert(1)",
            "data:text/html,x",
            "vbscript:x",
            "//evil.example.net",
            "/\\evil.example.net",
            "https://you:secret@example.com",
            "example.com",
            "file:///etc/passwd",
        ] {
            assert!(link(bad).is_err(), "{bad}");
        }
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
        assert_eq!(clean(&given).unwrap().unwrap(), kept);
        assert_eq!(
            clean(&kept).unwrap().unwrap(),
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
        let empty = doc(json!({ "type": "paragraph" }));
        assert_eq!(clean(&empty).unwrap(), None);
    }
}
