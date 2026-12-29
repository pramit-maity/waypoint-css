//! Resolve only strings explicitly provided by the caller. No fetches or file
//! lookups. Each imported sheet has its own parse boundary and initial at-rules.
use super::{Context, Stylesheet, boundary, safe_depth, strip_comments, warn};
use std::collections::BTreeMap;

struct Resolver<'a> {
    sources: &'a BTreeMap<String, String>,
    path: Vec<String>,
    remaining: usize,
    count: usize,
}

fn function<'a>(s: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    if !s.get(..name.len())?.eq_ignore_ascii_case(name) {
        return None;
    }
    let body = s[name.len()..].strip_prefix('(')?;
    let end = boundary(body, &[')'])?.0;
    Some((body[..end].trim(), body[end + 1..].trim_start()))
}

impl Stylesheet {
    /// Map keys are the decoded import specifiers exactly as written in CSS.
    /// A URL supplied in a rule can only select data present in this map.
    pub fn parse_with_imports(
        css: &str,
        mode: crate::SelectorMode,
        sources: &BTreeMap<String, String>,
    ) -> Self {
        if sources.is_empty() || css.len() > 16 * 1024 * 1024 {
            return Self::parse_with_mode(css, mode);
        }
        let mut sheet = Self {
            mode,
            ..Self::default()
        };
        let mut resolver = Resolver {
            sources,
            path: Vec::new(),
            remaining: 16 * 1024 * 1024,
            count: 0,
        };
        sheet.document(css, Context::default(), &mut resolver);
        sheet
    }
    fn document(&mut self, input: &str, ctx: Context, resolver: &mut Resolver<'_>) {
        let css = strip_comments(input.trim_start_matches('\u{feff}'), &mut self.warnings);
        let mut rest = css.trim_start();
        while rest.starts_with('@') {
            let Some((end, ';')) = boundary(rest, &['{', ';', '}']) else {
                break;
            };
            let prelude = rest[..end].trim();
            let name = prelude[1..]
                .split(|c: char| !c.is_ascii_alphabetic() && c != '-')
                .next()
                .unwrap_or_default();
            if name.eq_ignore_ascii_case("import") {
                let args = prelude[name.len() + 1..].trim();
                if !safe_depth(args, 24) || self.import_one(args, &ctx, resolver).is_none() {
                    self.at_rule(prelude, None, &ctx, 0);
                }
            } else if name.eq_ignore_ascii_case("charset") || name.eq_ignore_ascii_case("layer") {
                self.at_rule(prelude, None, &ctx, 0);
            } else {
                break;
            }
            rest = rest[end + 1..].trim_start()
        }
        self.read_block(rest, &ctx, 0);
    }
    fn import_one(&mut self, args: &str, ctx: &Context, resolver: &mut Resolver<'_>) -> Option<()> {
        let mut input = cssparser::ParserInput::new(args);
        let mut parser = cssparser::Parser::new(&mut input);
        let id = parser.expect_url_or_string().ok()?.to_string();
        let data = resolver.sources.get(&id)?;
        if resolver.path.contains(&id) {
            warn(&mut self.warnings, format!("Cyclic import ignored {id}"));
            return Some(());
        }
        if resolver.path.len() >= 24 || data.len() > resolver.remaining || resolver.count >= 512 {
            warn(&mut self.warnings, "Import budget exceeded".into());
            return Some(());
        }
        let mut rest = args[parser.position().byte_index()..].trim_start();
        let mut child = ctx.clone();
        if let Some((layer, tail)) = function(rest, "layer") {
            if layer.is_empty() {
                return None;
            }
            child.layer = Some(self.add_layer(ctx.layer.as_deref(), layer));
            rest = tail;
        } else if rest
            .split_ascii_whitespace()
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("layer"))
        {
            child.layer = Some(self.add_layer(
                ctx.layer.as_deref(),
                &format!("#anonymous-{}", self.layers.len()),
            ));
            rest = rest[5..].trim_start();
        }
        if let Some((supports, tail)) = function(rest, "supports") {
            child.conditions.push(format!("supports ({supports})"));
            rest = tail;
        }
        if !rest.is_empty() {
            crate::conditions::bounds(rest, &mut child.media);
            child.conditions.push(format!("media {rest}"));
        }
        resolver.remaining -= data.len();
        resolver.count += 1;
        resolver.path.push(id);
        self.document(data, child, resolver);
        resolver.path.pop();
        Some(())
    }
}
