//! Register typed variables before applying any author rules. The grammar
//! is parsed once per registration, including unions and list multipliers.
use crate::{AtRule, Environment, SelectorMode, conditions, syntax, variables};
use lightningcss::values::syntax::SyntaxString;
use std::collections::BTreeMap;

pub type Registry = BTreeMap<String, Registration>;
pub struct Registration {
    grammar: SyntaxString,
    pub inherits: bool,
    pub initial: Option<String>,
}
impl Registration {
    pub fn accepts(&self, value: &str) -> bool {
        if matches!(self.grammar, SyntaxString::Universal) {
            return true;
        }
        if !syntax::safe_depth(value, 32) {
            return false;
        }
        let mut s = cssparser::ParserInput::new(value);
        let mut p = cssparser::Parser::new(&mut s);
        self.grammar.parse_value(&mut p).is_ok() && p.expect_exhausted().is_ok()
    }
    fn read(rule: &AtRule) -> Option<(String, Self)> {
        let name = syntax::ident(&rule.prelude)?;
        if !name.starts_with("--") || name == "--" {
            return None;
        }
        let mut inherits = None;
        let mut grammar = None;
        let mut initial = None;
        for field in syntax::split(rule.body.as_deref()?, ';') {
            let Some((key, value)) = field.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "syntax" => {
                    let mut src = cssparser::ParserInput::new(value);
                    let mut p = cssparser::Parser::new(&mut src);
                    let raw = p.expect_string_cloned().ok()?;
                    p.expect_exhausted().ok()?;
                    grammar = SyntaxString::parse_string(&raw).ok()
                }
                "inherits" => inherits = value.to_ascii_lowercase().parse().ok(),
                "initial-value" => initial = Some(value.to_owned()),
                _ => {}
            }
        }
        let r = Self {
            grammar: grammar?,
            inherits: inherits?,
            initial,
        };
        if let Some(v) = &r.initial {
            if variables::dynamic(v) || !r.accepts(v) {
                return None;
            }
        } else if !matches!(r.grammar, SyntaxString::Universal) {
            return None;
        }
        Some((name, r))
    }
}
pub fn collect(
    rules: &[AtRule],
    env: &Environment,
    mode: SelectorMode,
    warnings: &mut Vec<String>,
) -> Registry {
    let mut registry = Registry::new();
    for rule in rules.iter().filter(|r| {
        r.name == "property"
            && r.conditions
                .iter()
                .all(|q| conditions::applies(q, env, mode))
    }) {
        if let Some((name, d)) = Registration::read(rule) {
            registry.insert(name, d);
        } else if warnings.len() < 2000 {
            warnings.push(format!("Invalid @property {}", rule.prelude));
        }
    }
    registry
}
