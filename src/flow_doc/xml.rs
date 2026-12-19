//! Minimal, resilient, zero-dependency XML/XHTML DOM parser for EPUB metadata,
//! TOC (NCX/NAV), and real-world XHTML chapter documents.

#[derive(Clone, Debug)]
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
}

#[derive(Clone, Debug)]
pub struct XmlElement {
    /// Local tag name (namespace prefix stripped, lowercased).
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
}

impl XmlElement {
    pub fn attr(&self, name: &str) -> Option<&str> {
        let target = name.to_ascii_lowercase();
        self.attrs
            .iter()
            .find(|(k, _)| k == &target || k.rsplit_once(':').is_some_and(|(_, loc)| loc == target))
            .map(|(_, v)| v.as_str())
    }

    pub fn child_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.children.iter().filter_map(|n| match n {
            XmlNode::Element(el) => Some(el),
            XmlNode::Text(_) => None,
        })
    }

    pub fn find_first(&self, tag: &str) -> Option<&XmlElement> {
        let target = tag.to_ascii_lowercase();
        if self.tag == target {
            return Some(self);
        }
        for child in self.child_elements() {
            if let Some(hit) = child.find_first(&target) {
                return Some(hit);
            }
        }
        None
    }

    pub fn collect_all<'a>(&'a self, tag: &str, out: &mut Vec<&'a XmlElement>) {
        let target = tag.to_ascii_lowercase();
        if self.tag == target {
            out.push(self);
        }
        for child in self.child_elements() {
            child.collect_all(&target, out);
        }
    }

    pub fn text_content(&self) -> String {
        let mut out = String::new();
        self.push_text(&mut out);
        out
    }

    fn push_text(&self, out: &mut String) {
        for n in &self.children {
            match n {
                XmlNode::Text(t) => out.push_str(t),
                XmlNode::Element(el) => el.push_text(out),
            }
        }
    }
}

/// Void HTML tags that may appear without `/>` in real-world EPUB XHTML.
fn is_html_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "br" | "hr" | "img" | "meta" | "link" | "input" | "source" | "area" | "base" | "col" | "wbr"
    )
}

/// Parse an XML or XHTML string into a root synthetic `XmlElement` containing all top-level nodes.
pub fn parse_xml(input: &str) -> XmlElement {
    let s = input.strip_prefix('\u{feff}').unwrap_or(input);
    let bytes = s.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<XmlElement> = vec![XmlElement {
        tag: "__root__".into(),
        attrs: Vec::new(),
        children: Vec::new(),
    }];

    while pos < bytes.len() {
        if bytes[pos] == b'<' {
            // Comment <!-- ... -->
            if s[pos..].starts_with("<!--") {
                if let Some(end) = s[pos + 4..].find("-->") {
                    pos = pos + 4 + end + 3;
                } else {
                    break;
                }
                continue;
            }
            // CDATA <![CDATA[ ... ]]>
            if s[pos..].starts_with("<![CDATA[") {
                if let Some(end) = s[pos + 9..].find("]]>") {
                    let txt = &s[pos + 9..pos + 9 + end];
                    if let Some(top) = stack.last_mut() {
                        top.children.push(XmlNode::Text(txt.to_owned()));
                    }
                    pos = pos + 9 + end + 3;
                } else {
                    break;
                }
                continue;
            }
            // Processing instruction <? ... ?> or DOCTYPE <! ... >
            if s[pos..].starts_with("<?") {
                if let Some(end) = s[pos + 2..].find("?>") {
                    pos = pos + 2 + end + 2;
                } else {
                    break;
                }
                continue;
            }
            if s[pos..].starts_with("<!") {
                if let Some(end) = find_tag_close(s, pos + 2) {
                    pos = end + 1;
                } else {
                    break;
                }
                continue;
            }
            // Closing tag </name>
            if s[pos..].starts_with("</") {
                if let Some(end) = find_tag_close(s, pos + 2) {
                    let raw = s[pos + 2..end].trim();
                    let close_tag = local_name(raw);
                    if stack.len() > 1 {
                        // Pop until matching tag if present in stack (resilient against stray unclosed tags)
                        if let Some(match_idx) =
                            stack.iter().rposition(|el| el.tag == close_tag && el.tag != "__root__")
                        {
                            while stack.len() > match_idx {
                                if let Some(finished) = stack.pop()
                                    && let Some(parent) = stack.last_mut()
                                {
                                    parent.children.push(XmlNode::Element(finished));
                                }
                            }
                        }
                    }
                    pos = end + 1;
                } else {
                    break;
                }
                continue;
            }
            // Opening / self-closing tag <name attr="val" ...>
            if let Some(end) = find_tag_close(s, pos + 1) {
                let inside = s[pos + 1..end].trim();
                let (inside_trimmed, self_closing) = if let Some(stripped) = inside.strip_suffix('/') {
                    (stripped.trim(), true)
                } else {
                    (inside, false)
                };
                let (raw_tag, attrs) = parse_tag_and_attrs(inside_trimmed);
                let tag = local_name(&raw_tag);
                if !tag.is_empty() {
                    let el = XmlElement {
                        tag: tag.clone(),
                        attrs,
                        children: Vec::new(),
                    };
                    if self_closing || is_html_void_tag(&tag) {
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(XmlNode::Element(el));
                        }
                    } else if stack.len() < 128 {
                        stack.push(el);
                    }
                }
                pos = end + 1;
                continue;
            } else {
                break;
            }
        }

        // Plain text until next '<'
        let next_lt = s[pos..].find('<').map(|rel| pos + rel).unwrap_or(bytes.len());
        let raw_txt = &s[pos..next_lt];
        if !raw_txt.is_empty() {
            let decoded = decode_entities(raw_txt);
            if !decoded.is_empty()
                && let Some(top) = stack.last_mut()
            {
                top.children.push(XmlNode::Text(decoded));
            }
        }
        pos = next_lt;
    }

    while stack.len() > 1 {
        if let Some(finished) = stack.pop()
            && let Some(parent) = stack.last_mut()
        {
            parent.children.push(XmlNode::Element(finished));
        }
    }
    stack.pop().unwrap()
}

fn find_tag_close(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn local_name(raw: &str) -> String {
    let name = raw.rsplit_once(':').map(|(_, loc)| loc).unwrap_or(raw);
    name.trim().to_ascii_lowercase()
}

fn parse_tag_and_attrs(src: &str) -> (String, Vec<(String, String)>) {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let tag = src[..i].to_owned();
    let mut attrs = Vec::new();

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let k_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = src[k_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let raw_v = &src[v_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                decode_entities(raw_v)
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                decode_entities(&src[v_start..i])
            }
        } else {
            String::new()
        };
        if !key.is_empty() {
            attrs.push((key, val));
        }
    }
    (tag, attrs)
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';').filter(|&idx| idx <= 12) {
            let ent = &after[..semi];
            if let Some(ch) = resolve_entity(ent) {
                out.push_str(&ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn resolve_entity(ent: &str) -> Option<String> {
    if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    if let Some(dec) = ent.strip_prefix('#') {
        let code = dec.parse::<u32>().ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    let s = match ent {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "times" => "×",
        "divide" => "÷",
        "middot" => "·",
        "bull" => "•",
        "ensp" | "emsp" | "thinsp" => " ",
        _ => return None,
    };
    Some(s.to_owned())
}
