use crate::{
    Environment, Media, Selector,
    syntax::{boundary, split},
    values,
};
pub fn applies(s: &str, env: &Environment, mode: crate::SelectorMode) -> bool {
    if s == "-moz-document url-prefix()" {
        return env.moz_document;
    }
    if let Some(q) = s.strip_prefix("media ") {
        split(&q.to_ascii_lowercase(), ',').iter().any(|q| {
            let q = q.strip_prefix("only ").unwrap_or(q);
            if let Some(rest) = q.strip_prefix("not ")
                && !rest.trim().starts_with('(')
            {
                !condition(rest, false, env, mode)
            } else {
                condition(q, false, env, mode)
            }
        })
    } else if let Some(q) = s.strip_prefix("supports ") {
        condition(q, true, env, mode)
    } else {
        false
    }
}

fn terms<'a>(mut s: &'a str, keyword: &str) -> Vec<&'a str> {
    let mut result = vec![];
    let mut rest = s;
    while let Some((i, _)) = boundary(rest, &[' ', '\t', '\n', '\r', '\x0c']) {
        let tail = rest[i..].trim_start();
        let token = tail.split_ascii_whitespace().next().unwrap_or_default();
        if token.eq_ignore_ascii_case(keyword) {
            result.push(s[..s.len() - rest.len() + i].trim());
            s = tail[token.len()..].trim_start();
            rest = s;
        } else {
            rest = tail
        }
    }
    result.push(s.trim());
    result
}
fn condition(s: &str, support: bool, e: &Environment, mode: crate::SelectorMode) -> bool {
    let mut s = s.trim();
    let or = terms(s, "or");
    if or.len() > 1 {
        return or.iter().any(|x| condition(x, support, e, mode));
    }
    let and = terms(s, "and");
    if and.len() > 1 {
        return and.iter().all(|x| condition(x, support, e, mode));
    }
    if s.get(..3).is_some_and(|v| v.eq_ignore_ascii_case("not"))
        && s[3..].starts_with(char::is_whitespace)
    {
        let rest = s[3..].trim_start();
        return !rest.starts_with("not ") && !condition(rest, support, e, mode);
    }
    if s.starts_with('(') && s.ends_with(')') {
        s = s[1..s.len() - 1].trim();
        if s.starts_with('(') || s.starts_with("not ") || s.starts_with("selector(") {
            return condition(s, support, e, mode);
        }
    }
    if support {
        if let Some(sel) = s
            .strip_prefix("selector(")
            .and_then(|q| q.strip_suffix(')'))
        {
            return Selector::parse_in(sel, mode).is_some();
        }
        let Some((k, v)) = s.split_once(':') else {
            return false;
        };
        let k = k.trim().to_ascii_lowercase();
        return k.starts_with("--")
            || values::expand(&k, v.trim(), crate::variables::dynamic(v)).is_some();
    }
    match s {
        "screen" => return !e.print,
        "print" => return e.print,
        "all" => return true,
        "width" => return e.width > 0.,
        "height" => return e.height > 0.,
        "color" | "resolution" => return true,
        "hover" | "any-hover" | "pointer" | "any-pointer" => return !e.print,
        "prefers-reduced-motion" => return e.reduced_motion,
        _ => {}
    }
    if let Some((name, value)) = s.split_once(':') {
        let name = name.trim();
        let value = value.trim();
        match name {
            "orientation" => {
                return value
                    == if e.width > e.height {
                        "landscape"
                    } else {
                        "portrait"
                    };
            }
            "prefers-color-scheme" => return value == if e.dark { "dark" } else { "light" },
            "prefers-reduced-motion" => {
                return value
                    == if e.reduced_motion {
                        "reduce"
                    } else {
                        "no-preference"
                    };
            }
            "pointer" | "any-pointer" => return value == if e.print { "none" } else { "fine" },
            "hover" | "any-hover" => return value == if e.print { "none" } else { "hover" },
            "forced-colors" => return value == "none",
            "prefers-contrast" | "prefers-reduced-transparency" | "prefers-reduced-data" => {
                return value == "no-preference";
            }
            "color-gamut" => return value == "srgb",
            "dynamic-range" | "video-dynamic-range" => return value == "standard",
            "scripting" => return value == "none",
            "update" => return value == if e.print { "none" } else { "fast" },
            "overflow-block" => return value == if e.print { "paged" } else { "scroll" },
            "overflow-inline" => return value == if e.print { "none" } else { "scroll" },
            "display-mode" => return value == "browser",
            _ => {}
        }
        let (key, op) = if let Some(k) = name.strip_prefix("min-") {
            (k, ">=")
        } else if let Some(k) = name.strip_prefix("max-") {
            (k, "<=")
        } else {
            (name, "=")
        };
        let Some(a) = feature(key, e) else {
            return false;
        };
        return literal(value, key).is_some_and(|b| compare(a, b, op));
    }
    let mut operands = Vec::new();
    let mut ops = Vec::new();
    while let Some(i) = s.find(['<', '>', '=']) {
        operands.push(s[..i].trim());
        let n = if s[i + 1..].starts_with('=') { 2 } else { 1 };
        ops.push(&s[i..i + n]);
        s = &s[i + n..];
    }
    operands.push(s.trim());
    let Some(&key) = operands.iter().find(|v| feature(v, e).is_some()) else {
        return false;
    };
    let number = |v: &str| feature(v, e).or_else(|| literal(v, key));
    (1..=2).contains(&ops.len())
        && ops.iter().enumerate().all(|(i, op)| {
            number(operands[i])
                .zip(number(operands[i + 1]))
                .is_some_and(|(a, b)| compare(a, b, op))
        })
}
fn compare(a: f64, b: f64, op: &str) -> bool {
    match op {
        "<" => a < b,
        ">" => a > b,
        "<=" => a <= b,
        ">=" => a >= b,
        "=" => (a - b).abs() < 1e-9,
        _ => false,
    }
}
fn feature(s: &str, e: &Environment) -> Option<f64> {
    Some(match s {
        "width" | "device-width" => e.width,
        "height" | "device-height" => e.height,
        "resolution" => e.resolution,
        "aspect-ratio" => e.width / e.height,
        "color" => 8.,
        _ => return None,
    })
}
fn literal(s: &str, key: &str) -> Option<f64> {
    if key == "aspect-ratio"
        && let Some((a, b)) = s.split_once('/')
    {
        return Some(a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?);
    }
    if matches!(key, "color" | "aspect-ratio") || s == "0" {
        return s.parse().ok();
    }
    let units: &[(&str, f64)] = if key == "resolution" {
        &[
            ("dppx", 1.),
            ("dpi", 1. / 96.),
            ("dpcm", 2.54 / 96.),
            ("x", 1.),
        ]
    } else {
        &[
            ("px", 1.),
            ("rem", 16.),
            ("em", 16.),
            ("in", 96.),
            ("pt", 96. / 72.),
            ("cm", 96. / 2.54),
            ("mm", 96. / 25.4),
        ]
    };
    units
        .iter()
        .find_map(|(suffix, k)| Some(s.strip_suffix(suffix)?.parse::<f64>().ok()? * k))
}
pub fn bounds(q: &str, m: &mut Media) {
    let q = q.to_ascii_lowercase();
    if q.contains(',') || q.contains("not ") || q.contains(" or ") {
        return;
    }
    for v in terms(&q, "and") {
        if let Some((k, v)) = v.trim_matches(['(', ')']).split_once(':')
            && let Some(n) = literal(v.trim(), "width")
        {
            match k.trim() {
                "min-width" => m.min_width = m.min_width.max(n),
                "max-width" => m.max_width = Some(m.max_width.map_or(n, |v| v.min(n))),
                _ => {}
            }
        }
    }
}

/// A size query uses the nearest eligible ancestor, never the element itself.
pub fn containers(query: &str, nodes: &[crate::Element], env: &Environment) -> Vec<bool> {
    let Some(pos) = query.find('(') else {
        return vec![false; nodes.len()];
    };
    let name = query[..pos].trim();
    let query = query[pos..]
        .to_ascii_lowercase()
        .replace("inline-size", "width")
        .replace("block-size", "height");
    let need_height =
        query.contains("height") || query.contains("orientation") || query.contains("aspect-ratio");
    let mut mask = vec![false; nodes.len()];
    for (i, e) in nodes.iter().enumerate() {
        if let Some(p) = e.parent {
            if let Some(c) = &nodes[p].container
                && (name.is_empty() || name == c.name)
                && (!need_height || c.height.is_some())
            {
                mask[i] = condition(
                    &query,
                    false,
                    &Environment {
                        width: c.width,
                        height: c.height.unwrap_or(0.),
                        ..*env
                    },
                    crate::SelectorMode::Web,
                );
            } else {
                mask[i] = mask[p];
            }
        }
    }
    mask
}
