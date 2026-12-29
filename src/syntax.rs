mod imports;
use crate::{AtRule, Declaration, Media, Rule, Selector, Stylesheet, values, variables};

/// Locate the first top-level separator without splitting strings or functions.
pub(crate) fn boundary(text: &str, separators: &[char]) -> Option<(usize, char)> {
    let mut quote = None;
    let mut nesting = Vec::new();
    let mut chars = text.char_indices();
    while let Some((i, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
            continue;
        }
        if let Some(q) = quote {
            if q == ch || ch == '\n' {
                quote = None;
            }
            continue;
        }
        if nesting.is_empty() && separators.contains(&ch) {
            return Some((i, ch));
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => nesting.push(')'),
            '[' => nesting.push(']'),
            '{' => nesting.push('}'),
            _ if nesting.last() == Some(&ch) => {
                nesting.pop();
            }
            _ => {}
        }
    }
    None
}

pub(crate) fn split(mut input: &str, separator: char) -> Vec<&str> {
    let mut fields = Vec::new();
    while let Some((end, _)) = boundary(input, &[separator]) {
        fields.push(input[..end].trim());
        input = &input[end + 1..];
    }
    fields.push(input.trim());
    fields
}

pub(crate) fn strip_comments(input: &str, warnings: &mut Vec<String>) -> String {
    let mut chars = input.chars().peekable();
    let mut output = String::with_capacity(input.len());
    let mut quote = None;
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            output.push(ch);
            if let Some(next) = chars.next() {
                output.push(next);
            }
            continue;
        }
        if let Some(q) = quote {
            if q == ch || ch == '\n' {
                quote = None;
            }
        } else if matches!(ch, '"' | '\'') {
            quote = Some(ch);
        } else if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            loop {
                match chars.next() {
                    Some('*') if chars.peek() == Some(&'/') => {
                        chars.next();
                        break;
                    }
                    None => {
                        warnings.push("Unclosed CSS comment".into());
                        return output;
                    }
                    _ => {}
                }
            }
            let word = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
            if output.ends_with(word) && chars.peek().is_some_and(|&c| word(c)) {
                output.push(' ')
            }
            continue;
        }
        output.push(ch);
    }
    output
}

pub fn ident(text: &str) -> Option<String> {
    let mut src = cssparser::ParserInput::new(text);
    let mut p = cssparser::Parser::new(&mut src);
    let name = p.expect_ident_cloned().ok()?;
    p.expect_exhausted().ok()?;
    Some(name.to_string())
}
pub fn safe_depth(s: &str, max: usize) -> bool {
    let mut depth = 0usize;
    let mut q = None;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            it.next();
            continue;
        }
        if let Some(quote) = q {
            if c == quote || c == '\n' {
                q = None
            }
            continue;
        }
        match c {
            '"' | '\'' => q = Some(c),
            '(' | '[' | '{' => {
                depth += 1;
                if depth > max {
                    return false;
                }
            }
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}

fn warn(w: &mut Vec<String>, message: String) {
    if w.len() < 2000 {
        w.push(message.chars().take(220).collect())
    } else if w.len() == 2000 {
        w.push("Further warnings omitted".into())
    }
}
fn declaration(field: &str, warnings: &mut Vec<String>) -> Option<Declaration> {
    let (key, raw) = field.split_once(':')?;
    let mut name = ident(key.trim())?;
    let custom = name.starts_with("--");
    if !custom {
        name.make_ascii_lowercase()
    }
    let mut value = raw.trim();
    let mut important = false;
    if let Some((end, _)) = boundary(value, &['!'])
        && value[end + 1..].trim().eq_ignore_ascii_case("important")
    {
        value = value[..end].trim_end();
        important = true;
    }
    if name == "--" || (!custom && value.is_empty()) || !safe_depth(value, 32) {
        return None;
    }
    let dynamic = variables::dynamic(value);
    let longhands = if custom {
        vec![(name.clone(), String::new())]
    } else {
        values::expand(&name, value, dynamic).unwrap_or_else(|| {
            warn(
                warnings,
                format!("Unsupported or invalid declaration {name}: {value}"),
            );
            Vec::new()
        })
    };
    Some(Declaration {
        name,
        value: value.into(),
        important,
        dynamic,
        longhands,
    })
}
pub(crate) fn declarations(block: &str, warnings: &mut Vec<String>) -> Vec<Declaration> {
    let mut result = Vec::new();
    for field in split(block, ';').into_iter().filter(|s| !s.is_empty()) {
        if let Some(d) = declaration(field, warnings) {
            result.push(d)
        } else {
            warn(warnings, format!("Invalid declaration {field}"))
        }
    }
    result
}

#[derive(Clone, Default)]
struct Context {
    selector: Option<String>,
    conditions: Vec<String>,
    layer: Option<String>,
    media: Media,
}

fn nest(parent: &str, child: &str) -> Option<String> {
    let base = format!(":is({parent})");
    let mut q = None;
    let mut text = String::new();
    let mut it = child.chars();
    let mut included = false;
    while let Some(ch) = it.next() {
        if text.len() > 32768 {
            return None;
        }
        match ch {
            '\\' => {
                text.push(ch);
                if let Some(c) = it.next() {
                    text.push(c)
                }
                continue;
            }
            c if Some(c) == q => q = None,
            '\'' | '"' if q.is_none() => q = Some(ch),
            '&' if q.is_none() => {
                included = true;
                text.push_str(&base);
                continue;
            }
            _ => {}
        }
        text.push(ch)
    }
    Some(if included {
        text
    } else {
        format!("{base} {child}")
    })
}

impl Stylesheet {
    pub fn parse(css: &str) -> Self {
        Self::parse_with_mode(css, crate::SelectorMode::Web)
    }
    pub fn parse_with_mode(css: &str, mode: crate::SelectorMode) -> Self {
        let mut sheet = Self {
            mode,
            ..Self::default()
        };
        if css.len() > 16 * 1024 * 1024 {
            sheet.warnings.push("Stylesheet exceeds 16 MiB".into());
            return sheet;
        }
        let cleaned = strip_comments(css.trim_start_matches('\u{feff}'), &mut sheet.warnings);
        sheet.read_block(&cleaned, &Context::default(), 0);
        sheet
    }
    fn add_layer(&mut self, parent: Option<&str>, name: &str) -> String {
        let layer = if let Some(p) = parent {
            format!("{p}.{name}")
        } else {
            name.to_string()
        };
        if !self.layers.contains(&layer) {
            let pos = parent
                .and_then(|p| self.layers.iter().position(|n| n == p))
                .unwrap_or(self.layers.len());
            self.layers.insert(pos, layer.clone());
        }
        layer
    }
    fn record(&mut self, ctx: &Context, decls: &mut Vec<Declaration>, empty: bool) {
        let Some(s) = ctx.selector.as_ref() else {
            return;
        };
        if decls.is_empty() && !empty {
            return;
        }
        let declarations = std::mem::take(decls);
        self.expanded_bytes += s.len();
        if self.expanded_bytes > 32 * 1024 * 1024 {
            warn(&mut self.warnings, "CSS nesting expansion limit".into());
            return;
        }
        let Some(selectors) = split(s, ',')
            .into_iter()
            .map(|s| Selector::parse_in(s, self.mode))
            .collect::<Option<Vec<_>>>()
        else {
            warn(
                &mut self.warnings,
                format!("Unsupported or invalid selector list {s}"),
            );
            return;
        };
        self.rules.push(Rule {
            selectors,
            declarations,
            media: ctx.media,
            conditions: ctx.conditions.clone(),
            layer: ctx.layer.clone(),
        });
    }
    fn at_rule(&mut self, prelude: &str, body: Option<&str>, ctx: &Context, depth: usize) {
        let end = prelude
            .find(|c: char| c.is_ascii_whitespace() || c == '(' || c == '\'' || c == '"')
            .unwrap_or(prelude.len());
        let name = prelude[1..end].to_ascii_lowercase();
        let args = prelude[end..].trim();
        let mut child = ctx.clone();
        match name.as_str() {
            "-moz-document"
                if body.is_some()
                    && args
                        .split_ascii_whitespace()
                        .collect::<String>()
                        .eq_ignore_ascii_case("url-prefix()") =>
            {
                child.conditions.push("-moz-document url-prefix()".into());
                self.read_block(body.unwrap_or_default(), &child, depth + 1);
                return;
            }
            "layer" => {
                if let Some(body) = body {
                    let id = if args.is_empty() {
                        format!("#anonymous-{}", self.layers.len())
                    } else {
                        args.to_owned()
                    };
                    child.layer = Some(self.add_layer(ctx.layer.as_deref(), &id));
                    self.read_block(body, &child, depth + 1);
                } else {
                    for key in split(args, ',') {
                        self.add_layer(ctx.layer.as_deref(), key);
                    }
                }
                return;
            }
            "media" | "supports" | "container" | "scope" if body.is_some() => {
                if !safe_depth(args, 24) {
                    warn(&mut self.warnings, "Condition nesting limit".into());
                    return;
                }
                if name == "scope" && crate::scope::Scope::parse(args, self.mode).is_none() {
                    warn(&mut self.warnings, format!("Invalid scope {args}"));
                    return;
                }
                if name == "media" {
                    crate::conditions::bounds(args, &mut child.media);
                }
                child.conditions.push(format!("{name} {args}"));
                self.read_block(body.unwrap_or_default(), &child, depth + 1);
                return;
            }
            "charset"
            | "font-face"
            | "keyframes"
            | "-webkit-keyframes"
            | "-moz-keyframes"
            | "property"
            | "counter-style"
            | "page"
            | "font-feature-values"
            | "font-palette-values"
            | "namespace" => {}
            "import" => warn(
                &mut self.warnings,
                format!("External import retained without loading {args}"),
            ),
            _ => warn(
                &mut self.warnings,
                format!("At-rule preserved without evaluation {prelude}"),
            ),
        }
        self.at_rules.push(AtRule {
            name,
            prelude: args.into(),
            body: body.map(String::from),
            conditions: ctx.conditions.clone(),
            layer: ctx.layer.clone(),
        });
    }
    fn read_block(&mut self, mut text: &str, ctx: &Context, depth: usize) {
        if depth > 32 {
            warn(&mut self.warnings, "Nested rule limit exceeded".into());
            return;
        }
        let mut decls = Vec::new();
        let mut nested = false;
        while !text.trim_start().is_empty() {
            if self.expanded_bytes > 32 * 1024 * 1024
                || self.rules.len() > 150_000
                || self.layers.len() > 4096
            {
                warn(&mut self.warnings, "Stylesheet rule budget exceeded".into());
                return;
            }
            text = text.trim_start();
            if let Some(v) = text
                .strip_prefix("<!--")
                .or_else(|| text.strip_prefix("-->"))
            {
                text = v;
                continue;
            }
            let custom = text.starts_with("--") && ctx.selector.is_some();
            let (end, delim) = boundary(
                text,
                if custom {
                    &[';', '}']
                } else {
                    &['{', ';', '}']
                },
            )
            .unwrap_or((text.len(), '\0'));
            let repaired;
            let (part, delim) = if self.mode.reference()
                && delim == '\0'
                && ctx.selector.is_none()
                && let Some((selector, body)) = crate::profile::recover_attribute(text)
            {
                repaired = selector;
                text = body;
                (repaired.as_str(), '{')
            } else {
                let part = text[..end].trim();
                text = &text[(end + 1).min(text.len())..];
                (part, delim)
            };
            if delim != '{' {
                if part.starts_with('@') {
                    self.at_rule(part, None, ctx, depth)
                } else if !part.is_empty() {
                    if ctx.selector.is_some()
                        && let Some(d) = declaration(part, &mut self.warnings)
                    {
                        decls.push(d)
                    } else {
                        warn(
                            &mut self.warnings,
                            format!("Invalid or incomplete CSS {part}"),
                        )
                    }
                }
                continue;
            }
            let body = if let Some((end, _)) = boundary(text, &['}']) {
                let body = &text[..end];
                text = &text[end + 1..];
                body
            } else {
                warn(
                    &mut self.warnings,
                    format!("Missing closing brace after {part}"),
                );
                std::mem::take(&mut text)
            };
            if part.is_empty() {
                warn(&mut self.warnings, "A rule requires a selector".into());
                continue;
            }
            self.record(ctx, &mut decls, false);
            nested = true;
            if part.starts_with('@') {
                self.at_rule(part, Some(body), ctx, depth);
                continue;
            }
            let mut child = ctx.clone();
            child.selector = Some(if let Some(parent) = ctx.selector.as_ref() {
                let mut combined = String::new();
                for s in split(part, ',') {
                    let Some(v) = nest(parent, s) else {
                        warn(&mut self.warnings, "Selector expansion limit".into());
                        return;
                    };
                    if !combined.is_empty() {
                        combined.push(',')
                    }
                    combined.push_str(&v);
                    if combined.len() > 131072 {
                        warn(&mut self.warnings, "Selector group too long".into());
                        return;
                    }
                }
                combined
            } else {
                if ctx.conditions.iter().any(|q| q.starts_with("scope ")) {
                    let mut selectors = Vec::new();
                    for x in split(part, ',') {
                        if x.starts_with(['>', '+', '~']) || x.contains('&') {
                            let Some(v) = nest(":where(:scope)", x) else {
                                return;
                            };
                            selectors.push(v)
                        } else {
                            selectors.push(x.to_owned())
                        }
                    }
                    selectors.join(",")
                } else {
                    part.to_owned()
                }
            });
            self.read_block(body, &child, depth + 1);
        }
        self.record(ctx, &mut decls, !nested);
    }
}
