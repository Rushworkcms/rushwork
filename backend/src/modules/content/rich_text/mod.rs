//! Rich text as a list of blocks, with the names that Editor.js uses. Formatted text is kept in pieces and never as HTML.
//! Only the parts named here exist, and the server writes each one again, so nothing else is ever stored.

mod earlier;
mod forms;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use url::Url;
use utoipa::ToSchema;
use uuid::Uuid;

use super::document::{Fault, writable};

const MOST_BLOCKS: usize = 500;
const DEEPEST_LIST: usize = 4;
const MOST_ROWS: usize = 100;
const MOST_COLUMNS: usize = 12;
const LONGEST_CODE: u32 = 20_000;
/// The first level is the title of the page, and it belongs to the website.
const LARGEST_HEADING: u8 = 2;
const SMALLEST_HEADING: u8 = 4;

/// What a text may hold beside paragraphs, which are always allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Header,
    /// With dots or with numbers.
    List,
    Checklist,
    Quote,
    Image,
    Table,
    Code,
    Delimiter,
}

impl BlockKind {
    const EARLIER: [Self; 5] = [
        Self::Header,
        Self::List,
        Self::Quote,
        Self::Code,
        Self::Delimiter,
    ];
}

/// What websites get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextForm {
    /// Blocks, with formatted text in pieces.
    Blocks,
    /// Blocks, with formatted text as HTML. Rushwork writes it from the pieces, with only `b`, `i`, `s`, `code`, `br` and `a`.
    Html,
    /// The form from before blocks existed. It has no checklists, pictures or tables.
    #[default]
    Earlier,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TextRules {
    /// The blocks that editors may use beside paragraphs. When it is missing, all that the earlier form has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<BlockKind>>,
    /// 2, 3 or 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largest_heading: Option<u8>,
    /// The most characters in all blocks together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longest: Option<u32>,
    /// What websites get. When it is missing, the earlier form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<TextForm>,
}

impl TextRules {
    pub fn form(&self) -> TextForm {
        self.form.unwrap_or_default()
    }

    pub fn allowed(&self) -> &[BlockKind] {
        self.blocks.as_deref().unwrap_or(&BlockKind::EARLIER)
    }

    pub fn check(&self) -> Result<(), &'static str> {
        let heading = self.largest_heading.unwrap_or(LARGEST_HEADING);
        if !(LARGEST_HEADING..=SMALLEST_HEADING).contains(&heading) || self.longest == Some(0) {
            return Err("invalid_limit");
        }
        let mut allowed = self.allowed().to_vec();
        allowed.sort_unstable();
        allowed.dedup();
        if allowed.len() != self.allowed().len() {
            return Err("same_option");
        }
        let holds = |kind: &BlockKind| BlockKind::EARLIER.contains(kind);
        if self.form() == TextForm::Earlier && !allowed.iter().all(holds) {
            return Err("not_in_earlier_form");
        }
        Ok(())
    }
}

/// Some letters with the same formatting. A line break is `\n`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Piece {
    text: String,
    #[serde(default, skip_serializing_if = "is_off")]
    bold: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    italic: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    strike: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    code: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<String>,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
fn is_off(mark: &bool) -> bool {
    !mark
}

impl Piece {
    fn plain(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            ..Self::default()
        }
    }

    fn looks_like(&self, other: &Self) -> bool {
        (self.bold, self.italic, self.strike, self.code)
            == (other.bold, other.italic, other.strike, other.code)
            && self.link == other.link
    }
}

type Pieces = Vec<Piece>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ListStyle {
    Unordered,
    Ordered,
    Checklist,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListMeta {
    /// The first number, if it is not 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checked: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    content: Pieces,
    #[serde(default, skip_serializing_if = "is_default")]
    meta: ItemMeta,
    /// How the items below look, if not like those of the whole list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<ListStyle>,
    #[serde(default)]
    items: Vec<Item>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Data {
    Paragraph {
        text: Pieces,
    },
    Header {
        text: Pieces,
        level: u8,
    },
    List {
        style: ListStyle,
        #[serde(default, skip_serializing_if = "is_default")]
        meta: ListMeta,
        items: Vec<Item>,
    },
    Quote {
        text: Pieces,
        #[serde(default)]
        caption: Pieces,
    },
    Image {
        media: Uuid,
        #[serde(default)]
        caption: Pieces,
    },
    Table {
        #[serde(default, rename = "withHeadings")]
        with_headings: bool,
        content: Vec<Vec<Pieces>>,
    },
    Code {
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
    Delimiter {},
}

const KINDS: [&str; 8] = [
    "paragraph",
    "header",
    "list",
    "quote",
    "image",
    "table",
    "code",
    "delimiter",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Block {
    id: String,
    #[serde(flatten)]
    data: Data,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Text {
    blocks: Vec<Block>,
}

/// A fault, and the block that has it. Without a block it is about the whole text.
pub type FaultInBlock = (Option<String>, Fault);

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

fn pieces(given: Pieces) -> Result<Pieces, Fault> {
    let mut done: Pieces = Vec::with_capacity(given.len());
    for mut piece in given {
        if piece.text.contains('\r') {
            piece.text = piece.text.replace("\r\n", "\n");
        }
        if !writable(&piece.text, true) {
            return Err("invalid_characters".into());
        }
        piece.link = piece.link.map(|address| link(&address)).transpose()?;
        match done.last_mut() {
            _ if piece.text.is_empty() => {}
            // The same text is always the same JSON.
            Some(last) if last.looks_like(&piece) => last.text.push_str(&piece.text),
            _ => done.push(piece),
        }
    }
    Ok(done)
}

fn items(given: Vec<Item>, style: ListStyle, depth: usize) -> Result<Vec<Item>, Fault> {
    if depth > DEEPEST_LIST {
        return Err(Fault::new("too_deep", DEEPEST_LIST));
    }
    given
        .into_iter()
        .map(|item| {
            let below = item.style.unwrap_or(style);
            let checked = item.meta.checked.unwrap_or(false);
            Ok(Item {
                content: pieces(item.content)?,
                meta: ItemMeta {
                    checked: (style == ListStyle::Checklist).then_some(checked),
                },
                style: Some(below).filter(|below| *below != style && !item.items.is_empty()),
                items: if item.items.is_empty() {
                    Vec::new()
                } else {
                    items(item.items, below, depth + 1)?
                },
            })
        })
        .collect()
}

/// The name of a programming language, for websites that color code.
fn code_language(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 30
        && text
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "+-#".contains(letter))
}

fn data(given: Data) -> Result<Data, Fault> {
    Ok(match given {
        Data::Paragraph { text } => Data::Paragraph {
            text: pieces(text)?,
        },
        Data::Header { text, level } => {
            if !(LARGEST_HEADING..=SMALLEST_HEADING).contains(&level) {
                return Err("not_allowed".into());
            }
            Data::Header {
                text: pieces(text)?,
                level,
            }
        }
        Data::List {
            style,
            meta,
            items: given,
        } => Data::List {
            style,
            meta: ListMeta {
                start: meta
                    .start
                    .filter(|start| style == ListStyle::Ordered && (2..1_000_000).contains(start)),
            },
            items: items(given, style, 1)?,
        },
        Data::Quote { text, caption } => Data::Quote {
            text: pieces(text)?,
            caption: pieces(caption)?,
        },
        Data::Image { media, caption } => Data::Image {
            media,
            caption: pieces(caption)?,
        },
        Data::Table {
            with_headings,
            content,
        } => {
            let columns = content.first().map_or(0, Vec::len);
            if columns == 0 || content.iter().any(|row| row.len() != columns) {
                return Err("uneven_table".into());
            }
            if content.len() > MOST_ROWS || columns > MOST_COLUMNS {
                return Err("table_too_large".into());
            }
            let rows = content
                .into_iter()
                .map(|row| row.into_iter().map(pieces).collect());
            Data::Table {
                with_headings,
                content: rows.collect::<Result<_, _>>()?,
            }
        }
        Data::Code { code, language } => {
            let code = code.replace("\r\n", "\n");
            super::document::limit(&code, None, LONGEST_CODE)?;
            if !writable(&code, true) {
                return Err("invalid_characters".into());
            }
            Data::Code {
                code,
                language: language.filter(|language| code_language(language)),
            }
        }
        Data::Delimiter {} => Data::Delimiter {},
    })
}

fn block_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "-_".contains(letter))
}

impl Data {
    /// `None` for paragraphs.
    fn kinds(&self) -> Vec<BlockKind> {
        fn styles(items: &[Item], found: &mut Vec<BlockKind>) {
            for item in items {
                found.extend(item.style.map(kind));
                styles(&item.items, found);
            }
        }
        const fn kind(style: ListStyle) -> BlockKind {
            match style {
                ListStyle::Checklist => BlockKind::Checklist,
                ListStyle::Ordered | ListStyle::Unordered => BlockKind::List,
            }
        }
        match self {
            Self::Paragraph { .. } => Vec::new(),
            Self::Header { .. } => vec![BlockKind::Header],
            Self::List { style, items, .. } => {
                let mut found = vec![kind(*style)];
                styles(items, &mut found);
                found
            }
            Self::Quote { .. } => vec![BlockKind::Quote],
            Self::Image { .. } => vec![BlockKind::Image],
            Self::Table { .. } => vec![BlockKind::Table],
            Self::Code { .. } => vec![BlockKind::Code],
            Self::Delimiter {} => vec![BlockKind::Delimiter],
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, Self::Paragraph { text } if text.is_empty())
    }
}

fn block(given: &Value) -> Result<Data, Fault> {
    let given = given.as_object().ok_or("wrong_kind")?;
    let kind = given.get("type").and_then(Value::as_str);
    let known = |name: &String| matches!(name.as_str(), "id" | "type" | "data");
    if !kind.is_some_and(|kind| KINDS.contains(&kind)) || !given.keys().all(known) {
        return Err("not_allowed".into());
    }
    let mut parts = Map::new();
    parts.insert("type".to_owned(), kind.into());
    let empty = || Value::Object(Map::new());
    let inner = given.get("data").cloned().unwrap_or_else(empty);
    parts.insert("data".to_owned(), inner);
    data(Data::deserialize(Value::Object(parts)).map_err(|_| "wrong_block")?)
}

/// Both forms are fine. The answer is always made of blocks, and `None` when nothing is written.
/// `publish` asks about the rules of the field too: a draft may keep a block that was allowed once.
pub fn clean(
    value: &Value,
    rules: &TextRules,
    publish: bool,
) -> Result<Option<Text>, Vec<FaultInBlock>> {
    let whole = |fault: Fault| vec![(None, fault)];
    let text = if earlier::is(value) {
        let document = earlier::clean(value).map_err(|problem| whole(problem.into()))?;
        earlier::read(&document)
    } else {
        blocks(value)?
    };
    if text.blocks.len() > MOST_BLOCKS {
        return Err(whole(Fault::new("too_many_blocks", MOST_BLOCKS)));
    }
    if let Some(longest) = rules.longest
        && text.letters() > longest as usize
    {
        return Err(whole(Fault::new("too_long", longest)));
    }
    let mut faults = Vec::new();
    if publish {
        let largest = rules.largest_heading.unwrap_or(LARGEST_HEADING);
        for block in &text.blocks {
            let allowed = |kind: &BlockKind| rules.allowed().contains(kind);
            if !block.data.kinds().iter().all(allowed) {
                faults.push((Some(block.id.clone()), "block_not_allowed".into()));
            } else if matches!(block.data, Data::Header { level, .. } if level < largest) {
                let fault = Fault::new("heading_too_large", largest);
                faults.push((Some(block.id.clone()), fault));
            }
        }
    }
    if !faults.is_empty() {
        return Err(faults);
    }
    let empty = text.blocks.iter().all(|block| block.data.is_empty());
    Ok((!empty).then_some(text))
}

fn blocks(value: &Value) -> Result<Text, Vec<FaultInBlock>> {
    let whole = |problem: &'static str| vec![(None, problem.into())];
    let given = value.as_object().ok_or_else(|| whole("wrong_kind"))?;
    // Editor.js also gives the time and its version. An entry has its own.
    let known = |name: &String| matches!(name.as_str(), "blocks" | "time" | "version");
    let list = given.get("blocks").and_then(Value::as_array);
    let list = list.filter(|_| given.keys().all(known));
    let list = list.ok_or_else(|| whole("wrong_kind"))?;
    if list.len() > MOST_BLOCKS {
        return Err(vec![(None, Fault::new("too_many_blocks", MOST_BLOCKS))]);
    }
    let mut text = Text::default();
    let mut faults = Vec::new();
    let mut ids = BTreeSet::new();
    for given in list {
        let id = match given.get("id") {
            None | Some(Value::Null) => earlier::fresh_id(given, &ids),
            Some(id) => match id.as_str().filter(|id| block_id(id)) {
                Some(id) => id.to_owned(),
                None => return Err(whole("invalid_key")),
            },
        };
        if !ids.insert(id.clone()) {
            return Err(whole("same_key"));
        }
        match block(given) {
            Ok(data) => text.blocks.push(Block { id, data }),
            Err(fault) => faults.push((Some(id), fault)),
        }
    }
    if faults.is_empty() {
        Ok(text)
    } else {
        Err(faults)
    }
}

impl Text {
    /// What the database holds, in either form. Something else reads as an empty text.
    pub fn read(stored: &Value) -> Self {
        if earlier::is(stored) {
            return earlier::read(stored);
        }
        blocks(stored).unwrap_or_default()
    }

    pub fn to_value(&self) -> Value {
        let blocks: Vec<Value> = self.blocks.iter().map(|block| json!(block)).collect();
        json!({ "blocks": blocks })
    }

    /// The files of its picture blocks, with the ID of the block.
    pub fn pictures(&self) -> impl Iterator<Item = (&str, Uuid)> {
        self.blocks.iter().filter_map(|block| match block.data {
            Data::Image { media, .. } => Some((block.id.as_str(), media)),
            _ => None,
        })
    }

    /// Whether the form from before blocks existed can show all of it.
    pub fn fits_earlier_form(&self) -> bool {
        let mut kinds = self.blocks.iter().flat_map(|block| block.data.kinds());
        kinds.all(|kind| BlockKind::EARLIER.contains(&kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> TextRules {
        use BlockKind::*;
        TextRules {
            blocks: Some(vec![
                Header, List, Checklist, Quote, Image, Table, Code, Delimiter,
            ]),
            form: Some(TextForm::Blocks),
            ..TextRules::default()
        }
    }

    fn problems(
        value: Value,
        rules: &TextRules,
        publish: bool,
    ) -> Vec<(Option<String>, &'static str)> {
        let faults = clean(&value, rules, publish).err().unwrap_or_default();
        let faults = faults.into_iter();
        faults
            .map(|(block, fault)| (block, fault.problem))
            .collect()
    }

    fn one(kind: &str, data: Value) -> Value {
        json!({ "blocks": [{ "id": "a", "type": kind, "data": data }] })
    }

    #[test]
    fn a_link_needs_a_safe_start() {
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
            "java\u{200B}script:alert(1)",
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
    fn blocks_get_one_fixed_form() {
        let media = Uuid::now_v7();
        let given = json!({ "time": 1, "version": "2.31.7", "blocks": [
            { "id": "p", "type": "paragraph", "data": { "text": [
                { "text": "A " }, { "text": "" }, { "text": "lamp ", "bold": false }, { "text": "x", "bold": true, "link": " /a " }] } },
            { "id": "l", "type": "list", "data": { "style": "checklist", "meta": { "start": 5 }, "items": [
                { "content": [{ "text": "One" }], "meta": { "checked": true } }, { "content": [], "items": [] }] } },
            { "id": "i", "type": "image", "data": { "media": media } },
            { "id": "d", "type": "delimiter" },
        ] });
        let kept = json!({ "blocks": [
            { "id": "p", "type": "paragraph", "data": { "text": [
                { "text": "A lamp " }, { "text": "x", "bold": true, "link": "/a" }] } },
            { "id": "l", "type": "list", "data": { "style": "checklist", "items": [
                { "content": [{ "text": "One" }], "meta": { "checked": true }, "items": [] },
                { "content": [], "meta": { "checked": false }, "items": [] }] } },
            { "id": "i", "type": "image", "data": { "media": media, "caption": [] } },
            { "id": "d", "type": "delimiter", "data": {} },
        ] });
        let text = clean(&given, &all(), true).unwrap().unwrap();
        assert_eq!(text.to_value(), kept);
        assert_eq!(text.pictures().collect::<Vec<_>>(), [("i", media)]);
        let again = clean(&kept, &all(), true).unwrap().unwrap();
        assert_eq!(again, text, "cleaning twice changes nothing");
        assert_eq!(Text::read(&kept), text);
        let empty = json!({ "blocks": [{ "type": "paragraph", "data": { "text": [] } }] });
        assert_eq!(clean(&empty, &all(), true).unwrap(), None);
    }

    #[test]
    fn an_unknown_block_is_refused() {
        let text = json!([{ "text": "a" }]);
        for (bad, problem) in [
            (one("raw", json!({ "html": "<b>" })), "not_allowed"),
            (one("embed", json!({})), "not_allowed"),
            (
                one("paragraph", json!({ "text": "<b>a</b>" })),
                "wrong_block",
            ),
            (
                one("paragraph", json!({ "text": text, "align": "left" })),
                "wrong_block",
            ),
            (
                one(
                    "paragraph",
                    json!({ "text": [{ "text": "a", "color": "red" }] }),
                ),
                "wrong_block",
            ),
            (
                one(
                    "paragraph",
                    json!({ "text": [{ "text": "a", "link": "javascript:x" }] }),
                ),
                "invalid_link",
            ),
            (
                one("paragraph", json!({ "text": [{ "text": "a\u{0}" }] })),
                "invalid_characters",
            ),
            (
                one("header", json!({ "text": text, "level": 1 })),
                "not_allowed",
            ),
            (
                one("table", json!({ "content": [[text, text], [text]] })),
                "uneven_table",
            ),
            (
                one("image", json!({ "media": "https://example.com/a.png" })),
                "wrong_block",
            ),
        ] {
            assert_eq!(
                problems(bad, &all(), false),
                [(Some("a".to_owned()), problem)]
            );
        }
        let extra =
            json!({ "blocks": [{ "id": "a", "type": "delimiter", "data": {}, "tunes": {} }] });
        assert_eq!(
            problems(extra, &all(), false),
            [(Some("a".to_owned()), "not_allowed")]
        );
        for bad in [
            json!("a"),
            json!({ "type": "paragraph" }),
            json!({ "blocks": [], "html": "" }),
        ] {
            assert_eq!(problems(bad, &all(), false), [(None, "wrong_kind")]);
        }
    }

    #[test]
    fn a_text_has_limits_for_blocks() {
        let lines = |count: usize| {
            let line = json!({ "type": "delimiter", "data": {} });
            json!({ "blocks": vec![line; count] })
        };
        assert!(clean(&lines(MOST_BLOCKS), &all(), false).is_ok());
        assert_eq!(
            problems(lines(MOST_BLOCKS + 1), &all(), false),
            [(None, "too_many_blocks")]
        );
        let mut item = json!({ "content": [], "items": [] });
        for _ in 0..DEEPEST_LIST {
            item = json!({ "content": [], "items": [item] });
        }
        let deep = one("list", json!({ "style": "ordered", "items": [item] }));
        assert_eq!(
            problems(deep, &all(), false),
            [(Some("a".to_owned()), "too_deep")]
        );
        let wide = one(
            "table",
            json!({ "content": [vec![json!([]); MOST_COLUMNS + 1]] }),
        );
        assert_eq!(
            problems(wide, &all(), false),
            [(Some("a".to_owned()), "table_too_large")]
        );
        let code = one(
            "code",
            json!({ "code": "a".repeat(LONGEST_CODE as usize + 1) }),
        );
        assert_eq!(
            problems(code, &all(), false),
            [(Some("a".to_owned()), "too_long")]
        );
        let short = TextRules {
            longest: Some(3),
            ..all()
        };
        let four = one("paragraph", json!({ "text": [{ "text": "four" }] }));
        assert_eq!(problems(four, &short, false), [(None, "too_long")]);
    }

    #[test]
    fn a_forbidden_block_stops_publishing() {
        let rules = TextRules {
            blocks: Some(vec![BlockKind::Header, BlockKind::List]),
            largest_heading: Some(3),
            ..all()
        };
        let text = json!([{ "text": "a" }]);
        let here = Some("a".to_owned());
        let table = one("table", json!({ "content": [[text]] }));
        assert_eq!(problems(table.clone(), &rules, false), []);
        assert_eq!(
            problems(table, &rules, true),
            [(here.clone(), "block_not_allowed")]
        );
        let inside = json!({ "style": "unordered", "items": [
            { "content": [], "style": "checklist", "items": [{ "content": [] }] }] });
        assert_eq!(
            problems(one("list", inside), &rules, true),
            [(here.clone(), "block_not_allowed")]
        );
        let heading = one("header", json!({ "text": text, "level": 2 }));
        assert_eq!(
            problems(heading, &rules, true),
            [(here, "heading_too_large")]
        );
    }

    #[test]
    fn the_earlier_form_has_no_new_blocks() {
        let with = |blocks, form| TextRules {
            blocks: Some(blocks),
            form,
            ..TextRules::default()
        };
        assert!(TextRules::default().check().is_ok());
        assert!(
            with(vec![BlockKind::Table], Some(TextForm::Blocks))
                .check()
                .is_ok()
        );
        assert_eq!(
            with(vec![BlockKind::Table], None).check(),
            Err("not_in_earlier_form")
        );
        assert_eq!(
            with(vec![BlockKind::Code; 2], None).check(),
            Err("same_option")
        );
    }
}
