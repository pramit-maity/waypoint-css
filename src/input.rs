use crate::{Element, Stylesheet};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use serde::Deserialize;
use std::collections::BTreeMap;

impl Stylesheet {
    pub fn parse_bytes(bytes: &[u8], label: Option<&str>) -> Result<Self, String> {
        Self::parse_bytes_with_mode(bytes, label, crate::SelectorMode::Web)
    }
    pub fn parse_bytes_with_mode(
        bytes: &[u8],
        label: Option<&str>,
        mode: crate::SelectorMode,
    ) -> Result<Self, String> {
        Self::parse_bytes_with_imports(bytes, label, mode, &BTreeMap::new())
    }
    pub fn parse_bytes_with_imports(
        bytes: &[u8],
        label: Option<&str>,
        mode: crate::SelectorMode,
        sources: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        if bytes.len() > 16 * 1024 * 1024 {
            return Err("CSS input exceeds 16 MiB".into());
        }
        let (enc, start) = if let Some(bom) = Encoding::for_bom(bytes) {
            bom
        } else if let Some(value) = label {
            (
                Encoding::for_label_no_replacement(value.as_bytes()).ok_or("unknown encoding")?,
                0,
            )
        } else {
            let enc = bytes[..bytes.len().min(1024)]
                .strip_prefix(b"@charset \"")
                .and_then(|b| {
                    let i = b.windows(2).position(|w| w == b"\";")?;
                    Encoding::for_label_no_replacement(&b[..i])
                })
                .unwrap_or(UTF_8);
            (
                if enc == UTF_16BE || enc == UTF_16LE {
                    UTF_8
                } else {
                    enc
                },
                0,
            )
        };
        let (css, errors) = enc.decode_without_bom_handling(&bytes[start..]);
        if css.len() > 16 * 1024 * 1024 {
            return Err("decoded CSS exceeds 16 MiB".into());
        }
        let mut sheet = Self::parse_with_imports(&css, mode, sources);
        if errors {
            sheet
                .warnings
                .push(format!("Invalid {} byte sequence replaced", enc.name()))
        }
        Ok(sheet)
    }
}

#[derive(Deserialize)]
struct Flat {
    nodes: Vec<Node>,
}
#[derive(Deserialize)]
struct Node {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    children: Vec<usize>,
    #[serde(default)]
    attributes: BTreeMap<String, String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    data: String,
}

/// Accept a standalone element array or a flat DOM export. Traverse the
/// exported child lists, since allocation order can differ from tree order.
pub fn elements_from_json(input: &str) -> Result<Vec<Element>, String> {
    let s = input.trim_start_matches('\u{feff}').trim_start();
    if s.starts_with('[') {
        return serde_json::from_str(s).map_err(|e| e.to_string());
    }
    let Flat { mut nodes } =
        serde_json::from_str(s).map_err(|e| format!("expected element array or DOM JSON: {e}"))?;
    if !nodes.first().is_some_and(|n| n.kind == "document") {
        return Err("missing DOM document root".into());
    }
    let mut stack = vec![(0usize, None::<usize>)];
    let mut seen = vec![false; nodes.len()];
    let mut elements: Vec<Element> = vec![];
    while let Some((i, parent)) = stack.pop() {
        let n = nodes.get_mut(i).ok_or("DOM child index out of range")?;
        if std::mem::replace(&mut seen[i], true) {
            return Err("duplicate or cyclic DOM edge".into());
        }
        let owner = match n.kind.as_str() {
            "document" if i == 0 => None,
            "element" => {
                if elements.len() >= 20_000 {
                    return Err("too many elements".into());
                }
                let mut el = Element::new(std::mem::take(&mut n.name));
                el.attributes = std::mem::take(&mut n.attributes);
                el.parent = parent;
                elements.push(el);
                Some(elements.len() - 1)
            }
            "text" => {
                if let Some(p) = parent {
                    elements[p].text.push_str(&n.data)
                }
                continue;
            }
            "doctype" | "comment" => continue,
            _ => return Err("unknown DOM node kind".into()),
        };
        stack.extend(n.children.iter().rev().map(|&id| (id, owner)));
    }
    Ok(elements)
}
