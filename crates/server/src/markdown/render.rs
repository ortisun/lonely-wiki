//! From the tokens of a page to its HTML: `src/renderer.ts` of markdown-it 15.1.0, the rules of
//! markdown-it-footnote 4.1.0, and the rules that `markdown.ts` adds or replaces: the box of
//! a task, the `[[link]]`, the block of code named `mermaid`, the block that is a diagram of
//! another kind, and the link to another site.

use lonely_wiki_core::{extension_of, js};

use super::common::{escape_html, push_escaped, unescape_all};
use super::token::{Meta, Token};
use super::{Find, Still, Target, page_url, slug};

/// What the rules of `markdown.ts` read from `env` while a page is written.
pub(crate) struct Renderer<'a> {
    /// Finds the document that a `[[link]]` names.
    pub find: Find<'a>,
    /// The words of a page that is whole without a script.
    pub still: Option<&'a Still<'a>>,
    /// The name of this text among others on the same screen, for the anchors of its notes.
    pub doc_id: Option<&'a str>,
}

/// Whether a token is a block of code named `mermaid`: `isMermaid` of `markdown.ts`.
pub(crate) fn is_mermaid(token: &Token) -> bool {
    if token.kind != "fence" {
        return false;
    }
    let info = js::trim(&token.info);
    info.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mermaid")) && info[7..].chars().next().is_none_or(js::is_space)
}

/// The language that a block of code names: the first word after the fence, as the rule
/// `fence` of markdown-it reads it. Nothing when the block names none.
pub(crate) fn language(token: &Token) -> String {
    let info = info_of(token);
    info.split(js::is_space).next().unwrap_or_default().to_owned()
}

/// The words after the fence, without their escapes and the white space around them.
fn info_of(token: &Token) -> String {
    if token.info.is_empty() { String::new() } else { js::trim(&unescape_all(&token.info)).to_owned() }
}

/// `renderAttrs`.
fn push_attrs(out: &mut String, attrs: Option<&[(String, String)]>) {
    for (name, value) in attrs.unwrap_or_default() {
        out.push(' ');
        push_escaped(out, name);
        out.push_str("=\"");
        push_escaped(out, value);
        out.push('"');
    }
}

/// `render_attrs` of markdown-it-footnote: the class of the plugin, then what the token has.
fn push_footnote_attrs(out: &mut String, token: &Token, class: &str) {
    let Some(own) = token.attrs.as_ref() else {
        out.push_str(" class=\"");
        out.push_str(class);
        out.push('"');
        return;
    };
    let mut attrs = vec![("class".to_owned(), class.to_owned())];
    for (name, value) in own {
        if name == "class" {
            attrs[0].1.push(' ');
            attrs[0].1.push_str(value);
        } else {
            attrs.push((name.clone(), value.clone()));
        }
    }
    push_attrs(out, Some(&attrs));
}

impl Renderer<'_> {
    /// `Renderer.render`.
    pub(crate) fn render(&self, tokens: &[Token]) -> String {
        let mut out = String::new();
        for (index, token) in tokens.iter().enumerate() {
            if token.kind == "inline" {
                self.render_inline(token.children.as_deref().unwrap_or_default(), &mut out);
            } else if !self.rule(tokens, index, &mut out) {
                render_token(tokens, index, None, &mut out);
            }
        }
        out
    }

    /// `renderInline`.
    fn render_inline(&self, tokens: &[Token], out: &mut String) {
        for index in 0..tokens.len() {
            if !self.rule(tokens, index, out) {
                render_token(tokens, index, None, out);
            }
        }
    }

    /// Writes a token with the rule of its type. False when the type has no rule, and the
    /// token is then written as a tag.
    fn rule(&self, tokens: &[Token], index: usize, out: &mut String) -> bool {
        let token = &tokens[index];
        match token.kind {
            "text" => push_escaped(out, &token.content),
            "softbreak" => out.push('\n'),
            "hardbreak" => out.push_str("<br>\n"),
            "code_inline" => {
                out.push_str("<code");
                push_attrs(out, token.attrs.as_deref());
                out.push('>');
                push_escaped(out, &token.content);
                out.push_str("</code>");
            }
            "code_block" => {
                out.push_str("<pre");
                push_attrs(out, token.attrs.as_deref());
                out.push_str("><code>");
                push_escaped(out, &token.content);
                out.push_str("</code></pre>\n");
            }
            "fence" => self.fence(token, out),
            "image" => {
                // The description is the text of what is between the brackets.
                let mut attrs = token.attrs.clone().unwrap_or_default();
                if let Some(alt) = attrs.iter_mut().find(|(name, _)| name == "alt") {
                    alt.1 = inline_as_text(token.children.as_deref().unwrap_or_default());
                }
                render_token(tokens, index, Some(&attrs), out);
            }
            "html_block" | "html_inline" => out.push_str(&token.content),
            "link_open" => link_open(tokens, index, out),
            "wikilink" => self.wikilink(token, out),
            "task_box" => out.push_str(if matches!(token.meta, Meta::Task { done: true }) {
                "<input type=\"checkbox\" disabled checked aria-label=\"Done\">"
            } else {
                "<input type=\"checkbox\" disabled aria-label=\"To do\">"
            }),
            // The formula was drawn before the renderer started.
            "math_inline" | "math_block" => out.push_str(token.drawn.as_deref().unwrap_or_default()),
            "footnote_ref" => {
                let id = self.footnote_anchor_name(token);
                let mut ref_id = id.clone();
                let mut caption = format!("[{}", footnote_number(token));
                if let Meta::Footnote { sub_id: Some(sub_id), .. } = &token.meta
                    && *sub_id > 0
                {
                    ref_id.push_str(&format!(":{sub_id}"));
                    caption.push_str(&format!(":{sub_id}"));
                }
                caption.push(']');
                out.push_str("<sup");
                push_footnote_attrs(out, token, "footnote-ref");
                out.push_str(&format!("><a href=\"#fn{id}\" id=\"fnref{ref_id}\">{caption}</a></sup>"));
            }
            "footnote_block_open" => {
                out.push_str("<hr class=\"footnotes-sep\">\n<section class=\"footnotes\">\n<ol class=\"footnotes-list\">\n");
            }
            "footnote_block_close" => out.push_str("</ol>\n</section>\n"),
            "footnote_open" => {
                out.push_str(&format!("<li id=\"fn{}\"", self.footnote_id(token)));
                push_footnote_attrs(out, token, "footnote-item");
                out.push('>');
            }
            "footnote_close" => out.push_str("</li>\n"),
            "footnote_anchor" => {
                out.push_str(&format!(" <a href=\"#fnref{}\"", self.footnote_id(token)));
                push_footnote_attrs(out, token, "footnote-backref");
                // The arrow, and the mark that keeps a phone from drawing it as a picture.
                out.push_str(">\u{21a9}\u{fe0e}</a>");
            }
            _ => return false,
        }
        true
    }

    /// `render_footnote_anchor_name`: the number of a note, after the name of this text when
    /// it has one.
    fn footnote_anchor_name(&self, token: &Token) -> String {
        let number = footnote_number(token);
        match self.doc_id {
            Some(doc_id) => format!("-{doc_id}-{number}"),
            None => number.to_string(),
        }
    }

    /// The anchor of a note or of one of its references: the name, and which reference.
    fn footnote_id(&self, token: &Token) -> String {
        let mut id = self.footnote_anchor_name(token);
        if let Meta::Footnote { sub_id: Some(sub_id), .. } = &token.meta
            && *sub_id > 0
        {
            id.push_str(&format!(":{sub_id}"));
        }
        id
    }

    /// The rule `fence` of `markdown.ts`, and under it the one of markdown-it.
    fn fence(&self, token: &Token, out: &mut String) {
        if is_mermaid(token) {
            // The screens draw the diagram. Without a script its text is shown as written.
            if self.still.is_some() {
                out.push_str("<div class=\"mermaid-block\"><pre><code>");
                push_escaped(out, &token.content);
                out.push_str("</code></pre></div>\n");
            } else {
                out.push_str("<div class=\"mermaid-block\" data-source=\"");
                push_escaped(out, &token.content);
                out.push_str("\"></div>\n");
            }
            return;
        }
        if let Meta::Diagram { kind, block } = &token.meta {
            // A diagram of another kind, which the screens draw too. Without a script the
            // page says which kind is drawn there, and never shows its JSON or its XML.
            match self.still {
                Some(still) => out.push_str(&format!(
                    "<div class=\"diagram-block\"><span class=\"figure\"><span class=\"figure-line\"><span class=\"quiet\">{}</span></span></span></div>\n",
                    escape_html(&(still.kind_name)(*kind))
                )),
                None => {
                    out.push_str(&format!("<div class=\"diagram-block\" data-kind=\"{kind}\" data-block=\"{block}\" data-source=\""));
                    push_escaped(out, &token.content);
                    out.push_str("\"></div>\n");
                }
            }
            return;
        }
        let info = info_of(token);
        let lang_name = info.split(js::is_space).next().unwrap_or_default();
        // The code was colored before the renderer started, when its language is known.
        let colored = token.drawn.as_deref().filter(|colored| !colored.is_empty());
        if let Some(colored) = colored.filter(|colored| colored.starts_with("<pre")) {
            out.push_str(colored);
            out.push('\n');
            return;
        }
        out.push_str("<pre><code");
        if info.is_empty() {
            push_attrs(out, token.attrs.as_deref());
        } else {
            let mut attrs = token.attrs.clone().unwrap_or_default();
            match attrs.iter_mut().find(|(name, _)| name == "class") {
                Some(class) => {
                    class.1.push_str(" language-");
                    class.1.push_str(lang_name);
                }
                None => attrs.push(("class".to_owned(), format!("language-{lang_name}"))),
            }
            push_attrs(out, Some(&attrs));
        }
        out.push('>');
        match colored {
            Some(colored) => out.push_str(colored),
            None => push_escaped(out, &token.content),
        }
        out.push_str("</code></pre>\n");
    }

    /// The rule `wikilink` of `markdown.ts`.
    fn wikilink(&self, token: &Token, out: &mut String) {
        let Meta::Wikilink { target, heading, label, embed } = &token.meta else { return };
        let anchor = if heading.is_empty() { String::new() } else { format!("#{}", slug(heading)) };
        if target.is_empty() {
            out.push_str(&format!("<a href=\"{}\">{}</a>", escape_html(&anchor), escape_html(label)));
            return;
        }
        let Some(found) = (self.find)(target) else {
            // Writing the page that is missing needs the screens, so without a script the
            // words link to nothing.
            if self.still.is_some() {
                out.push_str(&format!("<a class=\"missing\">{}</a>", escape_html(label)));
            } else {
                out.push_str(&format!(
                    "<a class=\"missing\" href=\"/new?path={}\" title=\"No document has this name yet\">{}</a>",
                    js::encode_uri_component(target),
                    escape_html(label)
                ));
            }
            return;
        };
        if *embed {
            match self.still {
                Some(still) => out.push_str(&format!("<span class=\"embed\">{}</span>", embedded(&found, still))),
                None => out.push_str(&format!(
                    "<span class=\"embed\" data-path=\"{}\" data-kind=\"{}\" data-revision=\"{}\" data-title=\"{}\"></span>",
                    escape_html(&found.path),
                    found.kind,
                    found.revision,
                    escape_html(&found.title)
                )),
            }
            return;
        }
        let text = if label == target { &found.title } else { label };
        out.push_str(&format!(
            "<a href=\"{}\" data-kind=\"{}\">{}</a>",
            escape_html(&format!("{}{anchor}", page_url(&found.path))),
            found.kind,
            escape_html(text)
        ));
    }
}

/// The number of a note as a person reads it, from one.
fn footnote_number(token: &Token) -> usize {
    match &token.meta {
        Meta::Footnote { id, .. } => id + 1,
        _ => 1,
    }
}

/// `embedded` of `markdown.ts`: what stands in the place of an embed when no script fills
/// it, in the shapes that the screens draw there. An image loads, a file is saved, and a
/// diagram, which a script draws, is a link to its document with its title.
fn embedded(found: &Target, still: &Still<'_>) -> String {
    use lonely_wiki_core::Kind;
    let url = escape_html(&page_url(&found.path));
    let title = escape_html(&found.title);
    match found.kind {
        Kind::Page => format!("<a class=\"embedded-page\" href=\"{url}\">{title}</a>"),
        Kind::Image => format!("<a href=\"{url}\"><img class=\"picture\" alt=\"{title}\" src=\"/raw/{}\"></a>", found.revision),
        Kind::File => {
            let name = escape_html(found.path.rsplit('/').next().unwrap_or_default());
            // The extension without its dot, in capitals, as JavaScript writes capitals.
            let extension = extension_of(&found.path);
            let extension = extension.get(1..).unwrap_or_default().to_uppercase();
            format!(
                "<span class=\"file-card\"><span class=\"file-words\"><a href=\"{url}\">{name}</a><span class=\"quiet\">{}</span></span><a class=\"button\" href=\"/raw/{}\" download=\"{name}\">{}</a></span>",
                escape_html(&extension),
                found.revision,
                escape_html(still.download)
            )
        }
        kind => format!(
            "<span class=\"figure\"><span class=\"figure-line\"><a href=\"{url}\">{title}</a> <span class=\"quiet\">{}</span></span></span>",
            escape_html(&(still.kind_name)(kind))
        ),
    }
}

/// An address as people write it in a sentence: without `https://` and without the last slash.
fn bare(address: &str) -> &str {
    let address = ["https://", "http://"]
        .iter()
        .find_map(|scheme| address.get(..scheme.len()).filter(|start| start.eq_ignore_ascii_case(scheme)).map(|_| &address[scheme.len()..]))
        .unwrap_or(address);
    address.strip_suffix('/').unwrap_or(address)
}

/// The rule `link_open` of `markdown.ts`: a link to another site tells the browser to say
/// nothing of this one, and a link whose words are its own address is marked, so that paper
/// does not print the address twice.
fn link_open(tokens: &[Token], index: usize, out: &mut String) {
    let token = &tokens[index];
    let href = token.attr_get("href").unwrap_or_default();
    let outside = ["https:", "http:"].iter().any(|scheme| href.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)));
    if !outside {
        render_token(tokens, index, None, out);
        return;
    }
    let mut changed = token.clone();
    changed.attr_set("rel", "noopener noreferrer".to_owned());
    let words = tokens.get(index + 1);
    let end = tokens.get(index + 2);
    if let (Some(words), Some(end)) = (words, end)
        && words.kind == "text"
        && end.kind == "link_close"
        && bare(href) == bare(&words.content)
    {
        changed.attr_join("class", "bare");
    }
    render_token(tokens, index, changed.attrs.as_deref(), out);
}

/// `renderInlineAsText`: the text of the tokens, for the description of an image.
fn inline_as_text(tokens: &[Token]) -> String {
    let mut out = String::new();
    for token in tokens {
        match token.kind {
            "text" | "code_inline" | "html_inline" | "html_block" => out.push_str(&token.content),
            "image" => out.push_str(&inline_as_text(token.children.as_deref().unwrap_or_default())),
            "softbreak" | "hardbreak" => out.push('\n'),
            _ => {}
        }
    }
    out
}

/// `renderToken`: a token as its tag, with the line breaks that keep the HTML readable.
/// `attrs` takes the place of the attributes of the token when a rule changed them.
fn render_token(tokens: &[Token], index: usize, attrs: Option<&[(String, String)]>, out: &mut String) {
    let token = &tokens[index];
    // The paragraph of an item of a tight list.
    if token.hidden {
        return;
    }
    // A block after a hidden paragraph starts its own line: `<li>text\n<ul>`.
    let previous = tokens[..index].iter().rev().find(|before| !(before.hidden && before.nesting == 0));
    if token.block && token.nesting != -1 && previous.is_some_and(|before| before.hidden && before.nesting == -1) {
        out.push('\n');
    }
    out.push_str(if token.nesting == -1 { "</" } else { "<" });
    out.push_str(token.tag);
    push_attrs(out, attrs.or(token.attrs.as_deref()));
    let mut need_lf = false;
    if token.block {
        need_lf = true;
        if token.nesting == 1 {
            let next = tokens[index + 1..].iter().find(|after| !(after.hidden && after.nesting == 0));
            if let Some(next) = next {
                if next.kind == "inline" || next.hidden {
                    // A block that holds text, or a tight list: `<p>text</p>`, `<li>text`.
                    need_lf = false;
                } else if next.nesting == -1 && next.tag == token.tag {
                    // An empty block: `<blockquote></blockquote>`.
                    need_lf = false;
                }
            }
        }
    }
    out.push_str(if need_lf { ">\n" } else { ">" });
}
