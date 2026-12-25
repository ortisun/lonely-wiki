//! The steps from the text of a page to its tokens: `src/parser_core.ts` and `src/rules_core/`
//! of markdown-it 15.1.0, with the step of the tasks of `markdown.ts` and the step of
//! markdown-it-footnote 4.1.0 that moves the notes to the end, in the order that the
//! JavaScript runs them: `normalize`, `block`, `strip_references`, `inline`, `tasks`,
//! `footnote_tail`, `linkify`, `text_join`. The steps `replacements` and `smartquotes` do
//! nothing unless `typographer` is on, and it is not.

use std::borrow::Cow;
use std::collections::HashMap;

use lonely_wiki_core::js;

use super::block::{self, Env};
use super::token::{Meta, Token};
use super::{inline, linkify, mdurl};

/// `MarkdownIt.parse`: the tokens of a text.
pub(crate) fn parse(src: &str, env: &mut Env) -> Vec<Token> {
    let src = normalize(src);
    let mut tokens = Vec::new();
    block::parse(&src, env, &mut tokens);
    // `strip_references`: a link defined apart writes nothing.
    tokens.retain(|token| token.kind != "reference_definition");
    // `inline`. What the links defined apart may write is bounded by the length of the page.
    if env.references.is_some() {
        env.reference_budget = Some(js::len16(&src).max(100_000));
    }
    for token in &mut tokens {
        if token.kind == "inline" {
            let mut children = token.children.take().unwrap_or_default();
            inline::parse(&token.content, env, &mut children);
            token.children = Some(children);
        }
    }
    tasks(&mut tokens);
    footnote_tail(&mut tokens, env);
    linkify_tokens(&mut tokens);
    text_join(&mut tokens);
    tokens
}

/// `normalize`: one kind of line break, and no character zero.
fn normalize(src: &str) -> Cow<'_, str> {
    if !src.contains(['\r', '\0']) {
        return Cow::Borrowed(src);
    }
    Cow::Owned(src.replace("\r\n", "\n").replace('\r', "\n").replace('\0', "\u{fffd}"))
}

/// The step `tasks` of `markdown.ts`: `- [ ] to do` and `- [x] done` are items with a box.
fn tasks(tokens: &mut [Token]) {
    for index in 2..tokens.len() {
        if tokens[index - 2].kind != "list_item_open" || tokens[index - 1].kind != "paragraph_open" || tokens[index].kind != "inline" {
            continue;
        }
        let Some(first) = tokens[index].children.as_mut().and_then(|children| children.first_mut()) else { continue };
        if first.kind != "text" {
            continue;
        }
        let done = match first.content.as_bytes() {
            [b'[', b' ', b']', b' ', ..] => false,
            [b'[', b'x' | b'X', b']', b' ', ..] => true,
            _ => continue,
        };
        // The space after the box stays in the text.
        first.content.drain(..3);
        let mut task_box = Token::new("task_box", "", 0);
        task_box.meta = Meta::Task { done };
        if let Some(children) = tokens[index].children.as_mut() {
            children.insert(0, task_box);
        }
        tokens[index - 2].attr_join("class", "task");
    }
}

/// `footnote_tail` of markdown-it-footnote: the definitions of the notes leave the text, and
/// the notes that something refers to are written at the end, in the order of their numbers.
fn footnote_tail(tokens: &mut Vec<Token>, env: &mut Env) {
    let Some(footnotes) = env.footnotes.as_mut() else { return };
    // The tokens of each definition, by label, with the turn at which the definition opened:
    // the JavaScript keeps the array of the one that opened last.
    let mut ref_tokens: HashMap<String, (usize, Vec<Token>)> = HashMap::new();
    let mut open: Vec<(String, usize, Vec<Token>)> = Vec::new();
    let mut body = Vec::new();
    let mut turn = 0;
    for token in std::mem::take(tokens) {
        if token.kind == "footnote_reference_open" {
            let label = match token.meta {
                Meta::FootnoteLabel(label) => label,
                _ => String::new(),
            };
            turn += 1;
            open.push((label, turn, Vec::new()));
        } else if token.kind == "footnote_reference_close" {
            if let Some((label, opened, inside)) = open.pop()
                && ref_tokens.get(&label).is_none_or(|(other, _)| *other < opened)
            {
                ref_tokens.insert(label, (opened, inside));
            }
        } else {
            match open.last_mut() {
                Some((_, _, inside)) => inside.push(token),
                None => body.push(token),
            }
        }
    }
    *tokens = body;
    let Some(list) = footnotes.list.as_mut() else { return };
    tokens.push(Token::new("footnote_block_open", "", 1));
    for (id, note) in list.iter_mut().enumerate() {
        let mut open = Token::new("footnote_open", "", 1);
        open.meta = Meta::Footnote { id, sub_id: None, label: note.label.clone() };
        tokens.push(open);
        if let Some(children) = note.tokens.take() {
            // A note written in the line is one paragraph.
            let mut paragraph_open = Token::new("paragraph_open", "p", 1);
            paragraph_open.block = true;
            tokens.push(paragraph_open);
            let mut inline = Token::new("inline", "", 0);
            inline.children = Some(children);
            inline.content.clone_from(&note.content);
            tokens.push(inline);
            let mut paragraph_close = Token::new("paragraph_close", "p", -1);
            paragraph_close.block = true;
            tokens.push(paragraph_close);
        } else if let Some((_, inside)) = note.label.as_ref().and_then(|label| ref_tokens.remove(label)) {
            tokens.extend(inside);
        }
        // The links back to the references go inside the last paragraph of the note.
        let last_paragraph = if tokens.last().is_some_and(|last| last.kind == "paragraph_close") { tokens.pop() } else { None };
        for sub_id in 0..note.count.unwrap_or(0).max(1) {
            let mut anchor = Token::new("footnote_anchor", "", 0);
            anchor.meta = Meta::Footnote { id, sub_id: Some(sub_id), label: note.label.clone() };
            tokens.push(anchor);
        }
        tokens.extend(last_paragraph);
        tokens.push(Token::new("footnote_close", "", -1));
    }
    tokens.push(Token::new("footnote_block_close", "", -1));
}

/// The step `linkify`: an address written in the text, with no mark around it, is a link.
fn linkify_tokens(block_tokens: &mut [Token]) {
    for block_token in block_tokens {
        if block_token.kind != "inline" || !linkify::test(&block_token.content) {
            continue;
        }
        let Some(tokens) = block_token.children.as_mut() else { continue };
        // What takes the place of a token of text, from the last token to the first.
        let mut replacements: Vec<(usize, Vec<Token>)> = Vec::new();
        let mut index = tokens.len();
        while index > 0 {
            index -= 1;
            let current = &tokens[index];
            // The text of a link is left alone: back to the token that opens it.
            if current.kind == "link_close" {
                let level = current.level;
                index = index.saturating_sub(1);
                while index > 0 && tokens[index].level != level && tokens[index].kind != "link_open" {
                    index -= 1;
                }
                continue;
            }
            if current.kind != "text" || !linkify::test(&current.content) {
                continue;
            }
            let text = &current.content;
            let mut links = linkify::matches(text);
            let mut nodes = Vec::new();
            let mut level = current.level;
            let mut last_pos = 0;
            // An address right after an escaped character is not one: `\http://example.com`.
            if links.first().is_some_and(|first| first.index == 0) && index > 0 && tokens[index - 1].kind == "text_special" {
                links.remove(0);
            }
            for link in links {
                let full_url = mdurl::normalize_link(&link.url);
                if !mdurl::validate_link(&full_url) {
                    continue;
                }
                // The words of the link are the address as a person reads it. An address
                // found without its scheme is shown without one.
                let url_text = if link.schema.is_empty() {
                    let shown = mdurl::normalize_link_text(&format!("http://{}", link.text));
                    shown.strip_prefix("http://").map(str::to_owned).unwrap_or(shown)
                } else if link.schema == "mailto:" && !link.text.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) {
                    let shown = mdurl::normalize_link_text(&format!("mailto:{}", link.text));
                    shown.strip_prefix("mailto:").map(str::to_owned).unwrap_or(shown)
                } else {
                    mdurl::normalize_link_text(&link.text)
                };
                if link.index > last_pos {
                    let mut token = Token::new("text", "", 0);
                    token.content = text[last_pos..link.index].to_owned();
                    token.level = level;
                    nodes.push(token);
                }
                let mut open = Token::new("link_open", "a", 1);
                open.attrs = Some(vec![("href".to_owned(), full_url)]);
                open.level = level;
                level += 1;
                open.markup = "linkify".to_owned();
                open.info = "auto".to_owned();
                nodes.push(open);
                let mut words = Token::new("text", "", 0);
                words.content = url_text;
                words.level = level;
                nodes.push(words);
                let mut close = Token::new("link_close", "a", -1);
                level -= 1;
                close.level = level;
                close.markup = "linkify".to_owned();
                close.info = "auto".to_owned();
                nodes.push(close);
                last_pos = link.last_index;
            }
            if last_pos < text.len() {
                let mut token = Token::new("text", "", 0);
                token.content = text[last_pos..].to_owned();
                token.level = level;
                nodes.push(token);
            }
            replacements.push((index, nodes));
        }
        // The replacements were found from the end, so the first to apply is the last found.
        if replacements.is_empty() {
            continue;
        }
        let mut next = replacements.pop();
        let mut replaced = Vec::with_capacity(tokens.len());
        for (index, token) in std::mem::take(tokens).into_iter().enumerate() {
            match next.take_if(|(at, _)| *at == index) {
                Some((_, nodes)) => {
                    replaced.extend(nodes);
                    next = replacements.pop();
                }
                None => replaced.push(token),
            }
        }
        *tokens = replaced;
    }
}

/// The texts that stand side by side as one, after the escaped characters and the entities
/// became text.
fn join(tokens: &mut Vec<Token>) {
    let mut joined: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut waiting: Option<String> = None;
    let mut iter = std::mem::take(tokens).into_iter().peekable();
    while let Some(mut token) = iter.next() {
        if let Some(mut before) = waiting.take() {
            // The text that waits takes the next one at its end, so that a long run of texts
            // is copied once.
            before.push_str(&token.content);
            token.content = before;
        }
        if token.kind == "text" && iter.peek().is_some_and(|next| next.kind == "text") {
            waiting = Some(token.content);
        } else {
            joined.push(token);
        }
    }
    *tokens = joined;
}

/// `text_join`: an escaped character and an entity are text from here on, joined with the
/// text around them. The description of an image is joined too, but not the description of
/// an image inside it, as in the JavaScript.
fn text_join(block_tokens: &mut [Token]) {
    for block_token in block_tokens {
        if block_token.kind != "inline" {
            continue;
        }
        let Some(tokens) = block_token.children.as_mut() else { continue };
        for token in tokens.iter_mut() {
            if token.kind == "text_special" {
                token.kind = "text";
            }
            if let Some(children) = token.children.as_mut() {
                for child in children.iter_mut() {
                    if child.kind == "text_special" {
                        child.kind = "text";
                    }
                }
                join(children);
            }
        }
        join(tokens);
    }
}
