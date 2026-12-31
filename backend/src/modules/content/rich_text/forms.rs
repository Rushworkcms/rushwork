//! What websites get of a text, and its plain words.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use uuid::Uuid;

use super::{Block, Data, Item, ListStyle, MOST_BLOCKS, Piece, Pieces, Text, TextForm, earlier};

fn escape(text: &str, done: &mut String) {
    for letter in text.chars() {
        match letter {
            '&' => done.push_str("&amp;"),
            '<' => done.push_str("&lt;"),
            '>' => done.push_str("&gt;"),
            '"' => done.push_str("&quot;"),
            '\'' => done.push_str("&#39;"),
            '\n' => done.push_str("<br>"),
            other => done.push(other),
        }
    }
}

/// Only the tags that are written here can come out.
fn html(text: &Pieces) -> String {
    let mut done = String::new();
    for piece in text {
        let tags = [
            (piece.bold, "b"),
            (piece.italic, "i"),
            (piece.strike, "s"),
            (piece.code, "code"),
        ];
        let tags = tags.iter().filter(|(on, _)| *on).map(|(_, tag)| tag);
        if let Some(address) = &piece.link {
            done.push_str("<a href=\"");
            escape(address, &mut done);
            done.push_str("\">");
        }
        tags.clone()
            .for_each(|tag| done.push_str(&format!("<{tag}>")));
        escape(&piece.text, &mut done);
        tags.rev()
            .for_each(|tag| done.push_str(&format!("</{tag}>")));
        if piece.link.is_some() {
            done.push_str("</a>");
        }
    }
    done
}

fn words(text: &Pieces) -> String {
    text.iter().map(|piece| piece.text.as_str()).collect()
}

fn html_items(items: &[Item]) -> Value {
    let done = items.iter().map(|item| {
        let mut done = json!(item);
        if let Some(done) = done.as_object_mut() {
            done.insert("content".to_owned(), html(&item.content).into());
            done.insert("items".to_owned(), html_items(&item.items));
        }
        done
    });
    done.collect()
}

fn html_block(block: &Block) -> Value {
    let mut done = json!(block);
    let mut set = |name: &str, value: Value| {
        if let Some(data) = done.get_mut("data").and_then(Value::as_object_mut) {
            data.insert(name.to_owned(), value);
        }
    };
    match &block.data {
        Data::Paragraph { text } | Data::Header { text, .. } => set("text", html(text).into()),
        Data::List { items, .. } => set("items", html_items(items)),
        Data::Quote { text, caption } => {
            set("text", html(text).into());
            set("caption", html(caption).into());
        }
        Data::Image { caption, .. } => set("caption", html(caption).into()),
        Data::Table { content, .. } => {
            let rows = content.iter();
            let rows = rows.map(|row| row.iter().map(html).collect::<Vec<_>>());
            set("content", json!(rows.collect::<Vec<_>>()));
        }
        Data::Code { .. } | Data::Delimiter {} => {}
    }
    done
}

impl Text {
    /// `file` gives a picture as websites know it. Without it, the block is left out.
    pub fn deliver(
        &self,
        stored: &Value,
        form: TextForm,
        file: impl Fn(Uuid) -> Option<Value>,
    ) -> Value {
        if form == TextForm::Earlier {
            return self.earlier(stored);
        }
        let blocks = self.blocks.iter().filter_map(|block| {
            let mut done = if form == TextForm::Html {
                html_block(block)
            } else {
                json!(block)
            };
            if let Data::Image { media, .. } = block.data {
                let file = file(media)?;
                let data = done.get_mut("data")?.as_object_mut()?;
                data.remove("media");
                data.insert("file".to_owned(), file);
            }
            Some(done)
        });
        json!({ "blocks": blocks.collect::<Vec<_>>() })
    }

    /// One that was `stored` in the earlier form comes out exactly as it went in.
    pub fn earlier(&self, stored: &Value) -> Value {
        if earlier::is(stored) {
            return stored.clone();
        }
        earlier::write(self)
    }

    fn lines(&self) -> Vec<String> {
        fn listed(items: &[Item], lines: &mut Vec<String>) {
            for item in items {
                lines.push(words(&item.content));
                listed(&item.items, lines);
            }
        }
        let mut lines = Vec::new();
        for block in &self.blocks {
            match &block.data {
                Data::Paragraph { text } | Data::Header { text, .. } => lines.push(words(text)),
                Data::List { items, .. } => listed(items, &mut lines),
                Data::Quote { text, caption } => lines.extend([words(text), words(caption)]),
                Data::Image { caption, .. } => lines.push(words(caption)),
                Data::Table { content, .. } => lines.extend(content.iter().flatten().map(words)),
                Data::Code { code, .. } => lines.push(code.clone()),
                Data::Delimiter {} => {}
            }
        }
        lines
    }

    /// Each block as plain words, with an empty line between them. Pictures and lines between parts are left out.
    pub fn plain(&self) -> String {
        fn listed(items: &[Item], style: ListStyle, depth: usize, lines: &mut Vec<String>) {
            for (place, item) in items.iter().enumerate() {
                let mark = match style {
                    ListStyle::Ordered => format!("{}.", place + 1),
                    ListStyle::Unordered | ListStyle::Checklist => "-".to_owned(),
                };
                lines.push(format!(
                    "{}{mark} {}",
                    "  ".repeat(depth),
                    words(&item.content)
                ));
                listed(&item.items, item.style.unwrap_or(style), depth + 1, lines);
            }
        }
        let blocks = self.blocks.iter().filter_map(|block| {
            Some(match &block.data {
                Data::Paragraph { text } | Data::Header { text, .. } => words(text),
                Data::List { style, items, .. } => {
                    let mut lines = Vec::new();
                    listed(items, *style, 0, &mut lines);
                    lines.join("\n")
                }
                Data::Quote { text, caption } => format!("{}\n{}", words(text), words(caption))
                    .trim_end()
                    .to_owned(),
                Data::Table { content, .. } => {
                    let rows = content.iter();
                    let rows =
                        rows.map(|row| row.iter().map(words).collect::<Vec<_>>().join(" | "));
                    rows.collect::<Vec<_>>().join("\n")
                }
                Data::Code { code, .. } => code.clone(),
                Data::Image { .. } | Data::Delimiter {} => return None,
            })
        });
        let blocks: Vec<String> = blocks.filter(|text| !text.is_empty()).collect();
        blocks.join("\n\n")
    }

    /// A paragraph for each part between empty lines.
    pub fn of_lines(text: &str) -> Self {
        let mut parts: Vec<String> = Vec::new();
        let mut open = false;
        for line in text.lines() {
            let empty = line.trim().is_empty();
            match parts.last_mut().filter(|_| open) {
                Some(part) if !empty => part.push_str(&format!("\n{line}")),
                None if !empty => parts.push(line.to_owned()),
                _ => {}
            }
            open = !empty;
        }
        // Nothing is lost when there are more than a text may have.
        if parts.len() > MOST_BLOCKS {
            let rest = parts.split_off(MOST_BLOCKS - 1);
            parts.push(rest.join("\n\n"));
        }
        let mut ids = BTreeSet::new();
        let blocks = parts.iter().map(|part| {
            let id = earlier::fresh_id(&part.as_str().into(), &ids);
            ids.insert(id.clone());
            let text = vec![Piece::plain(part)];
            Block {
                id,
                data: Data::Paragraph { text },
            }
        });
        Self {
            blocks: blocks.collect(),
        }
    }

    pub fn letters(&self) -> usize {
        self.lines().iter().map(|line| line.chars().count()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> Text {
        Text::read(&json!({ "blocks": [
            { "id": "p", "type": "paragraph", "data": { "text": [
                { "text": "1 < 2 & \"x\"\n" },
                { "text": "</b><img src=x onerror=alert(1)>", "bold": true, "italic": true, "link": "/a?b=1&c='\"" } ] } },
            { "id": "l", "type": "list", "data": { "style": "ordered", "items": [
                { "content": [{ "text": "<i>" }], "items": [{ "content": [{ "text": "x", "code": true }], "items": [] }] }] } },
            { "id": "c", "type": "code", "data": { "code": "<b>" } },
            { "id": "i", "type": "image", "data": { "media": Uuid::nil(), "caption": [{ "text": "A lamp" }] } },
        ] }))
    }

    #[test]
    fn html_is_written_from_pieces_only() {
        let done = text().deliver(&Value::Null, TextForm::Html, |_| None);
        assert_eq!(
            done["blocks"][0]["data"]["text"],
            "1 &lt; 2 &amp; &quot;x&quot;<br><a href=\"/a?b=1&amp;c=&#39;&quot;\"><b><i>&lt;/b&gt;&lt;img src=x onerror=alert(1)&gt;</i></b></a>"
        );
        let item = &done["blocks"][1]["data"]["items"][0];
        assert_eq!(item["content"], "&lt;i&gt;");
        assert_eq!(item["items"][0]["content"], "<code>x</code>");
        assert_eq!(
            done["blocks"][2]["data"]["code"], "<b>",
            "code is text and no HTML"
        );
        assert_eq!(
            done["blocks"].as_array().unwrap().len(),
            3,
            "no file, no picture"
        );
    }

    #[test]
    fn a_picture_comes_with_its_file() {
        let done = text().deliver(&Value::Null, TextForm::Blocks, |id| {
            Some(json!({ "id": id }))
        });
        let picture = &done["blocks"][3]["data"];
        assert_eq!(
            *picture,
            json!({ "file": { "id": Uuid::nil() }, "caption": [{ "text": "A lamp" }] })
        );
    }
}
