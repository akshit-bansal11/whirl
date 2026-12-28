//! A small XML reader and writer. It knows no DTD and no entity beyond the built-in ones,
//! so nothing in a file can make it expand or fetch anything.

const MAX_DEPTH: usize = 200;
const MAX_NODES: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Elem(Elem),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Elem {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Elem {
    /// The name without its namespace prefix.
    pub fn local(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or("")
    }

    pub fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some(local))
            .map(|(_, v)| v.as_str())
    }

    pub fn elems(&self) -> impl Iterator<Item = &Elem> {
        self.children.iter().filter_map(|n| match n {
            Node::Elem(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, local: &str) -> Option<&Elem> {
        self.elems().find(|e| e.local() == local)
    }

    /// All text below this element.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut String) {
        for n in &self.children {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Elem(e) => e.collect(out),
            }
        }
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let end = rest
            .find(';')
            .filter(|&e| e <= 12)
            .ok_or("broken XML entity")?;
        let name = &rest[..end];
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = match name.strip_prefix("#x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => name.strip_prefix('#').and_then(|d| d.parse().ok()),
                };
                code.and_then(char::from_u32)
                    .ok_or("unknown XML entity")?
            }
        });
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The root element of a document.
pub fn parse(src: &str) -> Result<Elem, String> {
    let bad = || "broken XML".to_string();
    let mut stack: Vec<Elem> = vec![Elem::default()];
    let mut rest = src.trim_start_matches('\u{feff}');
    let mut nodes = 0usize;
    while !rest.is_empty() {
        nodes += 1;
        if nodes > MAX_NODES {
            return Err("XML is too large".into());
        }
        let top = stack.len() - 1;
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = &r[r.find("-->").ok_or_else(bad)? + 3..];
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").ok_or_else(bad)?;
            stack[top].children.push(Node::Text(r[..end].to_string()));
            rest = &r[end + 3..];
        } else if rest.starts_with("<!") {
            return Err("XML with a DTD is not accepted".into());
        } else if let Some(r) = rest.strip_prefix("<?") {
            rest = &r[r.find("?>").ok_or_else(bad)? + 2..];
        } else if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>').ok_or_else(bad)?;
            let done = stack.pop().ok_or_else(bad)?;
            if stack.is_empty() || done.name != r[..end].trim() {
                return Err(bad());
            }
            let top = stack.len() - 1;
            stack[top].children.push(Node::Elem(done));
            rest = &r[end + 1..];
        } else if let Some(r) = rest.strip_prefix('<') {
            let mut quote = None;
            let end = r
                .char_indices()
                .find(|&(_, c)| {
                    match quote {
                        Some(q) if c == q => quote = None,
                        Some(_) => {}
                        None if c == '"' || c == '\'' => quote = Some(c),
                        None => return c == '>',
                    }
                    false
                })
                .ok_or_else(bad)?
                .0;
            let inner = &r[..end];
            let (inner, empty) = match inner.strip_suffix('/') {
                Some(i) => (i, true),
                None => (inner, false),
            };
            let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
            if name_end == 0 {
                return Err(bad());
            }
            let mut elem = Elem {
                name: inner[..name_end].to_string(),
                ..Elem::default()
            };
            let mut attrs = inner[name_end..].trim_start();
            while !attrs.is_empty() {
                let eq = attrs.find('=').ok_or_else(bad)?;
                let key = attrs[..eq].trim().to_string();
                let value = attrs[eq + 1..].trim_start();
                let q = value.chars().next().ok_or_else(bad)?;
                if q != '"' && q != '\'' {
                    return Err(bad());
                }
                let close = value[1..].find(q).ok_or_else(bad)?;
                elem.attrs.push((key, unescape(&value[1..=close])?));
                attrs = value[close + 2..].trim_start();
            }
            if empty {
                stack[top].children.push(Node::Elem(elem));
            } else {
                if stack.len() > MAX_DEPTH {
                    return Err("XML is nested too deeply".into());
                }
                stack.push(elem);
            }
            rest = &r[end + 1..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            stack[top]
                .children
                .push(Node::Text(unescape(&rest[..end])?));
            rest = &rest[end..];
        }
    }
    if stack.len() != 1 {
        return Err(bad());
    }
    stack
        .pop()
        .and_then(|doc| {
            doc.children.into_iter().find_map(|n| match n {
                Node::Elem(e) => Some(e),
                Node::Text(_) => None,
            })
        })
        .ok_or_else(bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_elements_attributes_and_entities() {
        let root = parse("<?xml version=\"1.0\"?><a x='1 > 0'><b>&lt;&#65;</b><!-- c --><d/></a>")
            .unwrap();
        assert_eq!(root.attr("x"), Some("1 > 0"));
        assert_eq!(root.child("b").unwrap().text(), "<A");
        assert!(root.child("d").is_some());
    }

    #[test]
    fn refuses_dtd_entities_and_broken_input() {
        let bomb = "<!DOCTYPE a [<!ENTITY b SYSTEM \"file:///x\">]><a>&b;</a>";
        assert!(parse(bomb).is_err());
        assert!(parse("<a>&b;</a>").is_err());
        assert!(parse("<a><b></a>").is_err());
        assert!(parse(&"<a>".repeat(1000)).is_err());
    }
}
