//! Case-sensitive CSS custom properties. Resolve them on the element that
//! declares them, before their computed values pass to descendants.
use crate::{
    Properties,
    syntax::{boundary, ident},
};
use std::collections::BTreeSet;
const LIMIT: usize = 256 * 1024;

fn next_var(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut it = text.char_indices();
    let mut word = false;
    while let Some((i, c)) = it.next() {
        if c == '\\' {
            it.next();
            word = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None
            }
            continue;
        }
        if matches!(c, '"' | '\'') {
            quote = Some(c)
        }
        if !word
            && text.as_bytes()[i..]
                .get(..4)
                .is_some_and(|s| s.eq_ignore_ascii_case(b"var("))
        {
            return Some(i);
        }
        word = c.is_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii();
    }
    None
}
pub fn dynamic(s: &str) -> bool {
    next_var(s).is_some()
}

fn references(mut input: &str, depth: usize, keys: &mut Vec<String>) -> Option<()> {
    if depth > 32 {
        return None;
    }
    while let Some(start) = next_var(input) {
        let arg = &input[start + 4..];
        let end = boundary(arg, &[')'])?.0;
        let inner = &arg[..end];
        let comma = boundary(inner, &[',']).map(|x| x.0);
        let id = ident(inner[..comma.unwrap_or(inner.len())].trim())?;
        if !id.starts_with("--") || id.len() == 2 {
            return None;
        }
        keys.push(id);
        if let Some(i) = comma {
            references(&inner[i + 1..], depth + 1, keys)?
        }
        input = &arg[end + 1..];
    }
    Some(())
}

fn replace(mut s: &str, vars: &Properties, depth: usize) -> Option<String> {
    if depth > 32 || s.len() > LIMIT {
        return None;
    }
    let mut out = String::new();
    while let Some(start) = next_var(s) {
        out.push_str(&s[..start]);
        let arg = &s[start + 4..];
        let end = boundary(arg, &[')'])?.0;
        let inner = &arg[..end];
        let comma = boundary(inner, &[',']).map(|x| x.0);
        let id = ident(inner[..comma.unwrap_or(inner.len())].trim())?;
        if !id.starts_with("--") || id.len() == 2 {
            return None;
        }
        if let Some(value) = vars.get(&id) {
            out.push_str(value)
        } else {
            out.push_str(&replace(inner[comma? + 1..].trim(), vars, depth + 1)?)
        }
        s = &arg[end + 1..];
        // A substituted number followed by an identifier must not become a dimension.
        if s.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '%')) {
            out.push(' ')
        }
        if out.len() > LIMIT {
            return None;
        }
    }
    if out.len() + s.len() > LIMIT {
        return None;
    }
    out.push_str(s);
    Some(out)
}
pub fn substitute(text: &str, vars: &Properties) -> Option<String> {
    replace(text, vars, 0)
}

struct Resolver<'a> {
    registry: &'a crate::registration::Registry,
    pending: Properties,
    values: Properties,
    visiting: Vec<String>,
    invalid: BTreeSet<String>,
    bytes: usize,
}
impl Resolver<'_> {
    fn visit(&mut self, name: &str) -> Result<(), String> {
        if let Some(i) = self.visiting.iter().position(|k| k == name) {
            self.invalid.extend(self.visiting[i..].iter().cloned());
            return Ok(());
        }
        let Some(raw) = self.pending.remove(name) else {
            return Ok(());
        };
        if self.visiting.len() >= 64 {
            return Err("custom property dependency depth exceeds 64".into());
        }
        self.visiting.push(name.to_owned());
        let mut keys = Vec::new();
        if references(&raw, 0, &mut keys).is_some() {
            for key in keys {
                self.visit(&key)?
            }
            if !self.invalid.contains(name)
                && let Some(value) = substitute(&raw, &self.values)
                && self.registry.get(name).is_none_or(|d| d.accepts(&value))
            {
                self.bytes += value.len() + name.len();
                if self.bytes > 4 * 1024 * 1024 {
                    return Err("custom properties exceed 4 MiB per element".into());
                }
                self.values.insert(name.to_owned(), value);
            }
        }
        self.visiting.pop();
        Ok(())
    }
}
pub fn resolve(
    mut inherited: Properties,
    mut local: Properties,
    registry: &crate::registration::Registry,
) -> Result<Properties, String> {
    // Invalid typed values fall back to the inherited or initial value.
    // Install those defaults before visiting references to support chains.
    for (name, desc) in registry {
        let keyword = local.get(name).map(|v| v.to_ascii_lowercase());
        let inherit = match keyword.as_deref() {
            Some("inherit") => true,
            Some("initial") => false,
            _ => desc.inherits,
        };
        if !inherit {
            inherited.remove(name);
        }
        if let Some(value) = &desc.initial {
            inherited
                .entry(name.clone())
                .or_insert_with(|| value.clone());
        }
    }
    local.retain(|k, v| {
        if ["inherit", "unset", "revert"]
            .iter()
            .any(|x| v.eq_ignore_ascii_case(x))
        {
            return false;
        }
        if !registry.contains_key(k) {
            inherited.remove(k);
        }
        !v.eq_ignore_ascii_case("initial")
    });
    let mut r = Resolver {
        registry,
        pending: local,
        values: inherited,
        visiting: Vec::new(),
        invalid: BTreeSet::new(),
        bytes: 0,
    };
    while let Some(name) = r.pending.keys().next().cloned() {
        r.visit(&name)?
    }
    Ok(r.values)
}
