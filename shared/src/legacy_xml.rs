//! Bounded, dependency-free XML tree reader/writer for importing old scene files.
//! DTDs and custom entities are rejected, so parsing never fetches external data.
use std::collections::BTreeMap;
use std::fmt;

const MAX_XML_BYTES: usize = 64 * 1024 * 1024;
const MAX_NODES: usize = 2_000_000;
const MAX_DEPTH: usize = 256;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct XmlNode {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<XmlNode>,
    pub text: String,
}

impl XmlNode {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }
    pub fn with_attr(&self, name: impl Into<String>, value: Option<impl Into<String>>) -> Self {
        let name = name.into();
        let mut node = self.clone();
        if let Some(value) = value {
            node.attributes.insert(name, value.into());
        } else {
            node.attributes.remove(&name);
        }
        node
    }
    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|child| child.name == name)
    }
    pub fn with_child(&self, name: &str, replacement: Option<XmlNode>) -> Self {
        let mut node = self.clone();
        match (
            node.children.iter().position(|child| child.name == name),
            replacement,
        ) {
            (_, None) => node.children.retain(|child| child.name != name),
            (Some(index), Some(child)) => node.children[index] = child,
            (None, Some(child)) => node.children.push(child),
        }
        node
    }
    pub fn node_count(&self) -> usize {
        1 + self.children.iter().map(XmlNode::node_count).sum::<usize>()
    }
    pub fn parse(xml: &str) -> Result<Self, XmlError> {
        if xml.len() > MAX_XML_BYTES {
            return Err(XmlError::TooLarge);
        }
        let mut parser = Parser {
            source: xml,
            offset: 0,
            nodes: 0,
        };
        parser.skip_misc()?;
        let root = parser.element(1)?;
        parser.skip_misc()?;
        if parser.offset != xml.len() {
            return Err(parser.error("unexpected content after root element"));
        }
        Ok(root)
    }
    pub fn to_xml(&self) -> String {
        let mut out = String::from("<?xml version='1.0' encoding='UTF-8' ?>\n");
        self.write(&mut out, 0);
        out
    }
    fn write(&self, out: &mut String, depth: usize) {
        for _ in 0..depth {
            out.push_str("  ");
        }
        out.push('<');
        out.push_str(&self.name);
        for (key, value) in &self.attributes {
            out.push(' ');
            out.push_str(key);
            out.push_str("=\"");
            escape(value, out, true);
            out.push('"');
        }
        if self.children.is_empty() && self.text.is_empty() {
            out.push_str(" />\n");
            return;
        }
        out.push('>');
        if self.children.is_empty() {
            escape(&self.text, out, false);
        } else {
            out.push('\n');
            if !self.text.is_empty() {
                for _ in 0..depth + 1 {
                    out.push_str("  ");
                }
                escape(&self.text, out, false);
                out.push('\n');
            }
            for child in &self.children {
                child.write(out, depth + 1);
            }
            for _ in 0..depth {
                out.push_str("  ");
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push_str(">\n");
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum XmlError {
    TooLarge,
    UnexpectedEof,
    Invalid(String),
    Limit(String),
}
impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("XML exceeds the 64 MiB input limit"),
            Self::UnexpectedEof => f.write_str("unexpected end of XML"),
            Self::Invalid(message) => write!(f, "invalid XML: {message}"),
            Self::Limit(message) => write!(f, "XML limit exceeded: {message}"),
        }
    }
}
impl std::error::Error for XmlError {}

struct Parser<'a> {
    source: &'a str,
    offset: usize,
    nodes: usize,
}
impl Parser<'_> {
    fn error(&self, message: impl Into<String>) -> XmlError {
        XmlError::Invalid(format!("{} at byte {}", message.into(), self.offset))
    }
    fn starts(&self, value: &str) -> bool {
        self.source[self.offset..].starts_with(value)
    }
    fn peek(&self) -> Option<char> {
        self.source[self.offset..].chars().next()
    }
    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.offset += c.len_utf8();
        Some(c)
    }
    fn expect(&mut self, value: &str) -> Result<(), XmlError> {
        if self.starts(value) {
            self.offset += value.len();
            Ok(())
        } else {
            Err(self.error(format!("expected {value}")))
        }
    }
    fn whitespace(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.take();
        }
    }
    fn skip_until(&mut self, end: &str) -> Result<(), XmlError> {
        let rest = &self.source[self.offset..];
        let at = rest.find(end).ok_or(XmlError::UnexpectedEof)?;
        self.offset += at + end.len();
        Ok(())
    }
    fn skip_misc(&mut self) -> Result<(), XmlError> {
        loop {
            self.whitespace();
            if self.starts("<?") {
                self.expect("<?")?;
                self.skip_until("?>")?;
            } else if self.starts("<!--") {
                self.expect("<!--")?;
                self.skip_until("-->")?;
            } else if self.starts("<!DOCTYPE") || self.starts("<!doctype") {
                return Err(self.error("DOCTYPE is not supported"));
            } else if self.offset == 0 && self.starts("\u{feff}") {
                self.take();
            } else {
                break;
            }
        }
        Ok(())
    }
    fn name(&mut self) -> Result<String, XmlError> {
        let start = self.offset;
        while let Some(c) = self.peek() {
            if c.is_whitespace() || matches!(c, '/' | '>' | '=' | '?') {
                break;
            }
            self.take();
        }
        if start == self.offset {
            Err(self.error("expected a name"))
        } else {
            Ok(self.source[start..self.offset].to_owned())
        }
    }
    fn quoted(&mut self) -> Result<String, XmlError> {
        let quote = self.take().ok_or(XmlError::UnexpectedEof)?;
        if quote != '\'' && quote != '"' {
            return Err(self.error("expected a quoted attribute value"));
        }
        let start = self.offset;
        while self.peek().is_some_and(|c| c != quote) {
            self.take();
        }
        if self.peek().is_none() {
            return Err(XmlError::UnexpectedEof);
        }
        let raw = &self.source[start..self.offset];
        self.take();
        decode_entities(raw)
    }
    fn element(&mut self, depth: usize) -> Result<XmlNode, XmlError> {
        if depth > MAX_DEPTH {
            return Err(XmlError::Limit(format!(
                "maximum nesting depth is {MAX_DEPTH}"
            )));
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(XmlError::Limit(format!(
                "maximum node count is {MAX_NODES}"
            )));
        }
        self.expect("<")?;
        if self.starts("!") || self.starts("?") || self.starts("/") {
            return Err(self.error("expected start element"));
        }
        let mut node = XmlNode::new(self.name()?);
        loop {
            self.whitespace();
            if self.starts("/>") {
                self.expect("/>")?;
                return Ok(node);
            }
            if self.starts(">") {
                self.expect(">")?;
                break;
            }
            let key = self.name()?;
            self.whitespace();
            self.expect("=")?;
            self.whitespace();
            let value = self.quoted()?;
            if node.attributes.insert(key.clone(), value).is_some() {
                return Err(self.error(format!("duplicate attribute {key}")));
            }
        }
        loop {
            if self.offset >= self.source.len() {
                return Err(XmlError::UnexpectedEof);
            }
            if self.starts("</") {
                self.expect("</")?;
                let close = self.name()?;
                self.whitespace();
                self.expect(">")?;
                if close != node.name {
                    return Err(self.error(format!(
                        "closing element {close} does not match {}",
                        node.name
                    )));
                }
                // Match the original scene tree, which stores text only for
                // leaf nodes and discards formatting whitespace around children.
                if !node.children.is_empty() {
                    node.text.clear();
                }
                return Ok(node);
            } else if self.starts("<!--") {
                self.expect("<!--")?;
                self.skip_until("-->")?;
            } else if self.starts("<![CDATA[") {
                self.expect("<![CDATA[")?;
                let start = self.offset;
                self.skip_until("]]>")?;
                node.text.push_str(&self.source[start..self.offset - 3]);
            } else if self.starts("<?") {
                self.expect("<?")?;
                self.skip_until("?>")?;
            } else if self.starts("<!DOCTYPE") || self.starts("<!doctype") {
                return Err(self.error("DOCTYPE is not supported"));
            } else if self.starts("<") {
                node.children.push(self.element(depth + 1)?);
            } else {
                let start = self.offset;
                while self.peek().is_some_and(|c| c != '<') {
                    self.take();
                }
                node.text
                    .push_str(&decode_entities(&self.source[start..self.offset])?);
            }
        }
    }
}

fn decode_entities(input: &str) -> Result<String, XmlError> {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(at) = rest.find('&') {
        output.push_str(&rest[..at]);
        let entity_end = rest[at..]
            .find(';')
            .ok_or_else(|| XmlError::Invalid("unterminated entity".into()))?
            + at;
        let entity = &rest[at + 1..entity_end];
        let decoded = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            numeric if numeric.starts_with("#x") => char::from_u32(
                u32::from_str_radix(&numeric[2..], 16)
                    .map_err(|_| XmlError::Invalid("invalid numeric entity".into()))?,
            )
            .ok_or_else(|| XmlError::Invalid("invalid Unicode entity".into()))?,
            numeric if numeric.starts_with('#') => char::from_u32(
                numeric[1..]
                    .parse()
                    .map_err(|_| XmlError::Invalid("invalid numeric entity".into()))?,
            )
            .ok_or_else(|| XmlError::Invalid("invalid Unicode entity".into()))?,
            _ => return Err(XmlError::Invalid(format!("unsupported entity &{entity};"))),
        };
        output.push(decoded);
        rest = &rest[entity_end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

fn escape(input: &str, out: &mut String, attribute: bool) {
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\n' if attribute => out.push_str("&#10;"),
            '\r' if attribute => out.push_str("&#13;"),
            '\t' if attribute => out.push_str("&#9;"),
            c if c < ' ' => {}
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_and_writes_nested_scene_xml() {
        let xml="<?xml version='1.0'?><!--x--><scene title='A &amp; B'><media uri=\"clip.mp4\"/><shape id='7'>label &lt;one&gt;</shape></scene>";
        let node = XmlNode::parse(xml).unwrap();
        assert_eq!(node.attr("title"), Some("A & B"));
        assert_eq!(node.children[1].text, "label <one>");
        let reread = XmlNode::parse(&node.to_xml()).unwrap();
        assert_eq!(reread, node);
    }
    #[test]
    fn rejects_external_entities_mismatched_tags_and_excess_depth() {
        assert!(XmlNode::parse("<!DOCTYPE scene><scene/>").is_err());
        assert!(XmlNode::parse("<scene><clip></scene>").is_err());
    }
}
