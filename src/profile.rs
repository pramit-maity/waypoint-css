//! Selector dialects for interoperability. Web is the normal style engine.
//! Keep the static comparison library's non-browser rules opt-in.
use crate::syntax::boundary;
use lightningcss::selector::{Component as C, Selector as Parsed};
use parcel_selectors::parser::{NthOfSelectorData, NthType};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorMode {
    /// Standards-oriented matching, including explicit case flags and language lists.
    #[default]
    Web,
    /// Web matching restricted to the tested Chromium selector syntax.
    Chromium,
    /// Static matching on HTML arrays without namespace information.
    CssSelect2,
}

impl SelectorMode {
    pub(crate) fn reference(self) -> bool {
        self == Self::CssSelect2
    }
}

/// An unclosed attribute at the end of a standalone selector is closed at EOF
/// by the static parser. Only recover it at a rule boundary in that dialect.
pub fn recover_attribute(s: &str) -> Option<(String, &str)> {
    let (start, _) = boundary(s, &['['])?;
    let rest = &s[start + 1..];
    let (end, ch) = boundary(rest, &[']', '{'])?;
    if ch != '{' {
        return None;
    }
    Some((
        format!("{}]", s[..start + 1 + end].trim_end()),
        &rest[end + 1..],
    ))
}

pub fn has_scheme(url: &str) -> bool {
    let Some((prefix, _)) = url.trim_start().split_once(':') else {
        return false;
    };
    prefix
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        && prefix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
}

// Reject selector features outside the chosen browser syntax. A rejection
// invalidates the rule, even when another member of a strict list is supported.
pub fn chromium_syntax(text: &str) -> bool {
    let mut rest = text;
    while let Some((i, c)) = boundary(rest, &[':', '[', '(']) {
        rest = &rest[i + 1..];
        if c == '[' {
            let Some((end, _)) = boundary(rest, &[']']) else {
                return false;
            };
            let attr = rest[..end].trim_end();
            if attr.ends_with(['s', 'S'])
                && attr[..attr.len() - 1].ends_with(char::is_whitespace)
                && attr[..attr.len() - 1].trim_end().contains('=')
                && !attr[..attr.len() - 1].trim_end().ends_with('=')
            {
                return false;
            }
            rest = &rest[end + 1..];
        } else if c == '(' {
            let Some((end, _)) = boundary(rest, &[')']) else {
                return false;
            };
            if !chromium_syntax(&rest[..end]) {
                return false;
            }
            rest = &rest[end + 1..];
        } else {
            let name = rest
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .next()
                .unwrap_or("");
            if name.eq_ignore_ascii_case("local-link") {
                return false;
            }
            if name.eq_ignore_ascii_case("lang")
                && let Some(arg) = rest[name.len()..].strip_prefix('(')
            {
                let Some((end, _)) = boundary(arg, &[')']) else {
                    return false;
                };
                if crate::syntax::ident(arg[..end].trim()).is_none() {
                    return false;
                }
            }
        }
    }
    true
}

/// Filtered :nth-of-type is an extension of the static parser. Parse the
/// An+B and selector list using the usual nth-child grammar, then restore
/// type grouping on the parsed components. Do not touch quoted attributes.
pub fn typed_filter(text: &str) -> Option<(String, Vec<NthType>)> {
    let mut rest = text;
    let mut out = String::new();
    let mut types = Vec::new();
    while let Some((start, _)) = boundary(rest, &[':']) {
        out.push_str(&rest[..=start]);
        rest = &rest[start + 1..];
        let Some((func, ty, child)) = [
            ("nth-of-type(", NthType::OfType, "nth-child("),
            ("nth-last-of-type(", NthType::LastOfType, "nth-last-child("),
            ("nth-child(", NthType::Child, "nth-child("),
            ("nth-last-child(", NthType::LastChild, "nth-last-child("),
        ]
        .into_iter()
        .find(|(f, _, _)| {
            rest.get(..f.len())
                .is_some_and(|r| r.eq_ignore_ascii_case(f))
        }) else {
            continue;
        };
        let body = &rest[func.len()..];
        let (end, _) = boundary(body, &[')'])?;
        let mut input = cssparser::ParserInput::new(&body[..end]);
        let mut parser = cssparser::Parser::new(&mut input);
        cssparser::parse_nth(&mut parser).ok()?;
        if parser.expect_ident_matching("of").is_ok() {
            types.push(ty);
            out.push_str(child);
            out.push_str(&body[..=end]);
        } else {
            out.push_str(&rest[..func.len() + end + 1]);
        }
        rest = &body[end + 1..];
    }
    out.push_str(rest);
    types.iter().any(|t| t.is_of_type()).then_some((out, types))
}

pub fn restore_types(sel: &mut Parsed<'_>, types: &[NthType]) -> Option<()> {
    // parcel_selectors stores compounds right-to-left but keeps their
    // individual simple selectors in left-to-right order.
    let mut offset = types.len();
    let mut parts = sel.iter_mut_raw_match_order().collect::<Vec<_>>();
    for chunk in parts.split_mut(|c| matches!(c, C::Combinator(_))) {
        let count = chunk.iter().filter(|c| matches!(c, C::NthOf(_))).count();
        offset = offset.checked_sub(count)?;
        let mut kinds = types[offset..].iter();
        for item in chunk {
            if let C::NthOf(data) = item {
                let mut nth = *data.nth_data();
                nth.ty = *kinds.next()?;
                **item = C::NthOf(NthOfSelectorData::new(
                    nth,
                    data.selectors().to_vec().into_boxed_slice(),
                ));
            }
        }
    }
    (offset == 0).then_some(())
}
