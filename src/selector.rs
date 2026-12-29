//! Evaluate complex selectors as masks over a parent-first element array.
//! Normal selectors propagate toward descendants, relative selectors back to anchors.
use crate::{Element, SelectorMode, profile};
use lightningcss::{
    selector::{
        Combinator as Op, Component as C, Direction, PseudoClass as P, PseudoElement as PE,
        Selector as Parsed,
    },
    traits::ParseWithOptions,
};
use parcel_selectors::{
    attr::ParsedAttrSelectorOperation as Attr,
    parser::{NthSelectorData, NthType},
};
use serde::Serialize;
use std::collections::HashMap;

pub type Specificity = [usize; 3];

#[derive(Debug, Serialize, Clone)]
pub struct Selector {
    pub text: String,
    pub specificity: Specificity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pseudo: Option<String>,
}

fn parse(text: &str) -> Option<Parsed<'_>> {
    let mut input = cssparser::ParserInput::new(text);
    let mut p = cssparser::Parser::new(&mut input);
    let sel = Parsed::parse_with_options(&mut p, &Default::default()).ok()?;
    p.expect_exhausted().ok()?;
    Some(sel)
}

fn using_selector<R>(
    text: &str,
    mode: SelectorMode,
    f: impl FnOnce(&Parsed<'_>) -> R,
) -> Option<R> {
    if mode == SelectorMode::Chromium && !profile::chromium_syntax(text) {
        return None;
    }
    if let Some(mut sel) = parse(text) {
        if !validate_list(&mut sel, false) {
            return None;
        }
        return Some(f(&sel));
    }
    if !mode.reference() {
        return None;
    }
    let (source, types) = profile::typed_filter(text)?;
    let mut sel = parse(&source)?;
    profile::restore_types(&mut sel, &types)?;
    Some(f(&sel))
}

// An argument of a functional pseudo-class can inherit the parser's
// pseudo-element flag from an outer selector. Inspect actual components.
fn direct_pseudo<'a, 'i>(s: &'a Parsed<'i>) -> Option<&'a PE<'i>> {
    s.iter_raw_match_order().find_map(|c| {
        if let C::PseudoElement(p) = c {
            Some(p)
        } else {
            None
        }
    })
}

// :is and :where discard unsupported branches before matching and
// calculating specificity. Other functional lists are strict.
fn validate_list(sel: &mut Parsed<'_>, in_has: bool) -> bool {
    for c in sel.iter_mut_raw_match_order() {
        match c {
            C::Is(v) | C::Where(v) | C::Any(_, v) => {
                let mut options = std::mem::take(v).into_vec();
                options.retain_mut(|s| {
                    direct_pseudo(s).is_none()
                        && validate_list(s, in_has)
                        && specificity(s, false).is_some()
                });
                *v = options.into_boxed_slice();
            }
            C::Has(v) => {
                if in_has
                    || v.is_empty()
                    || !v
                        .iter_mut()
                        .all(|s| direct_pseudo(s).is_none() && validate_list(s, true))
                {
                    return false;
                }
            }
            C::Negation(v) => {
                if v.is_empty()
                    || !v
                        .iter_mut()
                        .all(|s| direct_pseudo(s).is_none() && validate_list(s, in_has))
                {
                    return false;
                }
            }
            C::NthOf(v) => {
                let mut children = v.clone_selectors();
                if !children.iter_mut().all(|s| validate_list(s, in_has)) {
                    return false;
                }
                *v = parcel_selectors::parser::NthOfSelectorData::new(*v.nth_data(), children);
            }
            _ => {}
        }
    }
    true
}

fn max_spec(list: &[Parsed<'_>], relative: bool) -> Option<Specificity> {
    let mut best = [0; 3];
    for s in list {
        best = best.max(specificity(s, relative)?)
    }
    Some(best)
}

fn specificity(sel: &Parsed<'_>, relative: bool) -> Option<Specificity> {
    let mut score = [0; 3];
    let mut it = sel.iter_raw_match_order().peekable();
    while let Some(c) = it.next() {
        let add = match c {
            C::ID(_) => [1, 0, 0],
            C::LocalName(_) | C::PseudoElement(_) => [0, 0, 1],
            C::Negation(list) | C::Is(list) | C::Any(_, list) => max_spec(list, false)?,
            C::Has(list) => max_spec(list, true)?,
            C::NthOf(t) if t.selectors().is_empty() => return None,
            C::NthOf(t) => {
                let mut v = max_spec(t.selectors(), false)?;
                v[1] += 1;
                v
            }
            C::Scope if relative && it.peek().is_none() => [0; 3],
            C::Where(_)
            | C::Combinator(_)
            | C::ExplicitAnyNamespace
            | C::ExplicitUniversalType
            | C::ExplicitNoNamespace
            | C::DefaultNamespace(_) => [0; 3],
            C::Nesting | C::Namespace(_, _) => return None,
            C::NonTSPseudoClass(P::Custom { name })
                if matches!(
                    name.as_ref(),
                    "-moz-focusring" | "-moz-placeholder-shown" | "-moz-ui-invalid" | "-o-prefocus"
                ) =>
            {
                [0, 1, 0]
            }
            C::NonTSPseudoClass(P::Custom { .. } | P::CustomFunction { .. }) => return None,
            _ => [0, 1, 0],
        };
        for i in 0..3 {
            score[i] += add[i];
        }
    }
    Some(score)
}

impl Selector {
    pub(crate) fn parse_in(text: &str, mode: SelectorMode) -> Option<Self> {
        let text = text.trim();
        if text.len() > 32_768 || !crate::syntax::safe_depth(text, 24) {
            return None;
        }
        using_selector(text, mode, |sel| {
            if text.is_empty()
                || sel.iter_raw_match_order().any(
                    |c| matches!(c,C::PseudoElement(PE::Custom{name}) if !name.starts_with('-')),
                )
            {
                return None;
            }
            let specificity = specificity(sel, false)?;
            let pseudo = match direct_pseudo(sel) {
                None => None,
                Some(PE::Before) => Some("before".into()),
                Some(PE::After) => Some("after".into()),
                Some(pe) => Some(
                    cssparser::ToCss::to_css_string(pe)
                        .trim_start_matches(':')
                        .to_owned(),
                ),
            };
            Some(Self {
                text: text.into(),
                specificity,
                pseudo,
            })
        })?
    }
    pub(crate) fn matches(&self, tree: &Tree<'_>) -> Vec<bool> {
        using_selector(&self.text, tree.mode, |s| tree.eval(s, false))
            .unwrap_or_else(|| vec![false; tree.nodes.len()])
    }
}

pub(crate) struct Tree<'a> {
    pub scope: Option<Vec<bool>>,
    forms: Vec<crate::forms::State>,
    editable: Vec<bool>,
    targeted: Vec<bool>,
    mode: SelectorMode,
    nodes: &'a [Element],
    previous: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    language: Vec<&'a str>,
    direction: Vec<&'a str>,
    hover: Vec<bool>,
    focus: Vec<bool>,
    disabled: Vec<bool>,
}
impl<'a> Tree<'a> {
    pub(crate) fn new(nodes: &'a [Element], mode: SelectorMode) -> Result<Self, String> {
        let n = nodes.len();
        let mut tree = Self {
            scope: None,
            forms: vec![],
            editable: vec![false; n],
            targeted: vec![false; n],
            mode,
            nodes,
            previous: vec![None; n],
            children: vec![vec![]; n],
            language: vec![""; n],
            direction: vec!["ltr"; n],
            hover: vec![false; n],
            focus: vec![false; n],
            disabled: vec![false; n],
        };
        for (i, node) in nodes.iter().enumerate() {
            if node.container.as_ref().is_some_and(|c| {
                !c.width.is_finite()
                    || c.width < 0.
                    || c.height.is_some_and(|h| h < 0. || !h.is_finite())
            }) {
                return Err("invalid container size".into());
            }
            if node.tag.trim().is_empty() || node.tag.contains(char::is_whitespace) {
                return Err(format!("element {i} needs a single tag name"));
            }
            if let Some(parent) = node.parent {
                if parent >= i {
                    return Err(format!("element {i} must refer to an earlier parent"));
                }
                tree.previous[i] = tree.children[parent].last().copied();
                tree.children[parent].push(i);
                tree.language[i] = tree.language[parent];
                tree.direction[i] = tree.direction[parent];
                tree.editable[i] = tree.editable[parent];
            }
            if let Some(v) = node.attr("lang") {
                tree.language[i] = v
            }
            if let Some(v) = node.attr("dir") {
                tree.direction[i] = v
            }
            if let Some(m) = node.attr("contenteditable") {
                match m.to_ascii_lowercase().as_str() {
                    "" | "true" | "plaintext-only" => tree.editable[i] = true,
                    "false" => tree.editable[i] = false,
                    _ => {}
                }
            }
            tree.targeted[i] = node.state("target");
            tree.hover[i] = node.state("hover");
            tree.focus[i] = node.state("focus") || node.state("focus-visible");
        }
        let mut blocked = vec![false; n];
        let mut first_legend = vec![None; n];
        for (i, node) in nodes.iter().enumerate() {
            if let Some(p) = node.parent {
                let group = &nodes[p];
                if node.tag.eq_ignore_ascii_case("legend") && first_legend[p].is_none() {
                    first_legend[p] = Some(i)
                }
                blocked[i] = blocked[p]
                    || (group.tag.eq_ignore_ascii_case("fieldset")
                        && group.attr("disabled").is_some()
                        && first_legend[p] != Some(i));
                let option = node.tag.eq_ignore_ascii_case("option");
                tree.disabled[i] = !mode.reference()
                    && ((blocked[i] && !option && !node.tag.eq_ignore_ascii_case("optgroup"))
                        || (option
                            && group.tag.eq_ignore_ascii_case("optgroup")
                            && group.attr("disabled").is_some()));
            }
            tree.disabled[i] |= node.attr("disabled").is_some()
        }
        for i in (0..n).rev() {
            if let Some(p) = nodes[i].parent {
                tree.targeted[p] |= tree.targeted[i];
                tree.hover[p] |= tree.hover[i];
                tree.focus[p] |= tree.focus[i];
            }
        }
        tree.forms = crate::forms::initial(nodes, &tree.disabled);
        Ok(tree)
    }
    fn any(&self, list: &[Parsed<'_>], relative: bool) -> Vec<bool> {
        let mut out = vec![false; self.nodes.len()];
        for s in list {
            for (x, v) in out.iter_mut().zip(self.eval(s, relative)) {
                *x |= v
            }
        }
        out
    }
    fn move_mask(&self, mask: &mut Vec<bool>, op: Op, reverse: bool) {
        if op == Op::PseudoElement {
            return;
        }
        let wide = matches!(op, Op::Descendant | Op::LaterSibling);
        let mut out = vec![false; mask.len()];
        for j in 0..mask.len() {
            let i = if reverse { mask.len() - 1 - j } else { j };
            let neighbor = match op {
                Op::Descendant | Op::Child => self.nodes[i].parent,
                Op::NextSibling | Op::LaterSibling => self.previous[i],
                _ => None,
            };
            if let Some(p) = neighbor {
                if reverse {
                    out[p] |= mask[i] || (wide && out[i]);
                } else {
                    out[i] = mask[p] || (wide && out[p]);
                }
            }
        }
        *mask = out
    }
    fn nth(&self, data: &NthSelectorData, filter: Option<Vec<bool>>) -> Vec<bool> {
        let mut result = vec![false; self.nodes.len()];
        if matches!(data.ty, NthType::Col | NthType::LastCol) {
            return result;
        }
        let f = |i: usize| filter.as_ref().is_none_or(|v| v[i]);
        let (a, b) = (i64::from(data.a), i64::from(data.b));
        let test = |x: i64| {
            if a == 0 {
                x == b
            } else {
                (x - b) % a == 0 && (x - b) / a >= 0
            }
        };
        for (i, n) in self.nodes.iter().enumerate() {
            if n.parent.is_none() {
                result[i] = f(i) && (data.ty.is_only() || test(1));
            }
            let siblings = &self.children[i];
            if siblings.is_empty() {
                continue;
            }
            let mut counts = HashMap::<String, i64>::new();
            let key = |k: usize| {
                if data.ty.is_of_type() {
                    self.nodes[k].tag.to_ascii_lowercase()
                } else {
                    String::new()
                }
            };
            for j in 0..siblings.len() {
                let k = siblings[if data.ty.is_from_end() {
                    siblings.len() - 1 - j
                } else {
                    j
                }];
                if !f(k) {
                    continue;
                }
                let count = counts.entry(key(k)).or_default();
                *count += 1;
                result[k] = test(*count);
            }
            if data.ty.is_only() {
                for &k in siblings {
                    result[k] = f(k) && counts.get(&key(k)) == Some(&1)
                }
            }
        }
        result
    }
    fn eval(&self, s: &Parsed<'_>, relative: bool) -> Vec<bool> {
        let parts = s.iter_raw_match_order().collect::<Vec<_>>();
        // Static selector engines test the complex selector on each
        // candidate in the leading relation. Browser :has() anchors the
        // complete relative selector to the subject instead.
        if relative && self.mode.reference() {
            let (body, relation) = match parts.as_slice() {
                [body @ .., C::Combinator(op), C::Scope] => (body, *op),
                all => (all, Op::Descendant),
            };
            let mut m = self.evaluate_parts(body, false);
            self.move_mask(&mut m, relation, true);
            return m;
        }
        self.evaluate_parts(&parts, relative)
    }
    fn evaluate_parts(&self, parts: &[&C<'_>], relative: bool) -> Vec<bool> {
        let mut mask = vec![true; self.nodes.len()];
        let mut anchored = false;
        for j in 0..parts.len() {
            let c = parts[if relative { j } else { parts.len() - 1 - j }];
            let mut inverse = false;
            let extra = match c {
                C::Scope if relative && j + 1 == parts.len() => {
                    anchored = true;
                    continue;
                }
                C::Combinator(op) => {
                    self.move_mask(&mut mask, *op, relative);
                    continue;
                }
                C::Is(v) | C::Where(v) | C::Any(_, v) => Some(self.any(v, false)),
                C::Negation(v) => {
                    inverse = true;
                    Some(self.any(v, false))
                }
                C::Has(v) => Some(self.any(v, true)),
                C::Nth(t) => Some(self.nth(t, None)),
                C::NthOf(t) => Some(self.nth(t.nth_data(), Some(self.any(t.selectors(), false)))),
                _ => None,
            };
            if let Some(other) = extra {
                for (m, x) in mask.iter_mut().zip(other) {
                    *m &= x != inverse
                }
            } else {
                for (i, m) in mask.iter_mut().enumerate() {
                    if *m {
                        *m = self.simple(i, c)
                    }
                }
            }
        }
        if relative && !anchored {
            self.move_mask(&mut mask, Op::Descendant, true)
        }
        mask
    }
    fn simple(&self, i: usize, c: &C<'_>) -> bool {
        let e = &self.nodes[i];
        match c {
            C::ExplicitUniversalType | C::ExplicitAnyNamespace | C::PseudoElement(_) => true,
            C::LocalName(t) => e.tag.eq_ignore_ascii_case(&t.name.0),
            C::ID(id) => e.attr("id") == Some(&id.0),
            C::Class(name) => e
                .attr("class")
                .is_some_and(|v| v.split_ascii_whitespace().any(|k| k == name.0.as_ref())),
            C::Root => e.parent.is_none(),
            C::Scope => self
                .scope
                .as_ref()
                .map_or_else(|| e.parent.is_none(), |s| s[i]),
            C::Empty => self.children[i].is_empty() && e.text.is_empty(),
            C::AttributeInNoNamespaceExists { local_name, .. } => e.attr(&local_name.0).is_some(),
            C::AttributeInNoNamespace {
                local_name,
                operator,
                value,
                case_sensitivity,
                never_matches,
            } => {
                !*never_matches
                    && e.attr(&local_name.0).is_some_and(|v| {
                        operator.eval_str(
                            v,
                            &value.0,
                            case_sensitivity.to_unconditional(!self.mode.reference()),
                        )
                    })
            }
            C::AttributeOther(a) => {
                !a.never_matches
                    && e.attr(&a.local_name.0).is_some_and(|v| match &a.operation {
                        Attr::Exists => true,
                        Attr::WithValue {
                            operator,
                            case_sensitivity,
                            expected_value,
                        } => operator.eval_str(
                            v,
                            &expected_value.0,
                            case_sensitivity.to_unconditional(!self.mode.reference()),
                        ),
                    })
            }
            C::NonTSPseudoClass(p) => self.pseudo(i, p),
            _ => false,
        }
    }
    fn pseudo(&self, i: usize, p: &P<'_>) -> bool {
        let e = &self.nodes[i];
        let tag = e.tag.to_ascii_lowercase();
        let tag = tag.as_str();
        let has = |a: &str| e.attr(a).is_some();
        let field = matches!(tag, "input" | "textarea" | "select");
        let state = &self.forms[i];
        let control = field || matches!(tag, "button" | "option" | "optgroup" | "fieldset");
        let link = has("href")
            && (matches!(tag, "a" | "area") || (self.mode.reference() && tag == "link"));
        let kind = e.attr("type").unwrap_or("text").to_ascii_lowercase();
        let textlike = tag == "textarea"
            || (tag == "input"
                && !matches!(
                    kind.as_str(),
                    "hidden"
                        | "checkbox"
                        | "radio"
                        | "file"
                        | "submit"
                        | "button"
                        | "reset"
                        | "image"
                        | "color"
                        | "range"
                ));
        let requires = field
            && !(tag == "input"
                && matches!(
                    kind.as_str(),
                    "hidden" | "submit" | "image" | "button" | "reset" | "color" | "range"
                ));
        let editable = if control {
            textlike && !has("readonly") && !self.disabled[i]
        } else {
            self.editable[i]
        };
        match p {
            P::Lang { languages } => languages.iter().any(|l| {
                let lang = self.language[i].to_ascii_lowercase();
                let l = l.to_ascii_lowercase();
                lang == l || lang.starts_with(&(l + "-"))
            }),
            P::Dir { direction } => {
                self.direction[i].eq_ignore_ascii_case(if matches!(direction, Direction::Rtl) {
                    "rtl"
                } else {
                    "ltr"
                })
            }
            P::Link | P::AnyLink(_) => link,
            P::Enabled => (control && !self.disabled[i]) || (self.mode.reference() && link),
            P::Disabled => control && self.disabled[i],
            P::Checked => {
                if self.mode.reference() {
                    (tag == "option" && has("selected"))
                        || (tag == "input"
                            && matches!(kind.as_str(), "checkbox" | "radio")
                            && has("checked"))
                } else {
                    state.selected
                        || (tag == "input"
                            && kind == "checkbox"
                            && !e.state("indeterminate")
                            && !e.state("unchecked")
                            && (has("checked") || e.state("checked")))
                }
            }
            P::Required => requires && has("required"),
            P::Optional => (field || tag == "button") && !(requires && has("required")),
            P::ReadOnly(_) => !editable,
            P::ReadWrite(_) => editable,
            P::PlaceholderShown(_) => {
                e.state("placeholder-shown")
                    || (textlike
                        && has("placeholder")
                        && if tag == "textarea" {
                            e.text.is_empty()
                        } else {
                            e.attr("value").unwrap_or_default().is_empty()
                        })
            }
            P::Open => (matches!(tag, "dialog" | "details") && has("open")) || e.state("open"),
            P::Modal => e.state("modal"),
            P::PopoverOpen => e.state("popover-open"),
            P::PictureInPicture => e.state("picture-in-picture"),
            P::TargetWithin => self.targeted[i],
            P::Playing => e.state("playing"),
            P::Paused => e.state("paused"),
            P::Muted => e.state("muted") || (matches!(tag, "audio" | "video") && has("muted")),
            P::Buffering => e.state("buffering"),
            P::Stalled => e.state("stalled"),
            P::Seeking => e.state("seeking"),
            P::VolumeLocked => e.state("volume-locked"),
            P::Current => e.state("current"),
            P::Future => e.state("future"),
            P::Past => e.state("past"),
            P::InRange => {
                e.state("in-range") || (state.range == Some(true) && !e.state("out-of-range"))
            }
            P::OutOfRange => {
                e.state("out-of-range") || (state.range == Some(false) && !e.state("in-range"))
            }
            P::Closed => matches!(tag, "details" | "dialog") && !has("open"),
            P::Hover => self.hover[i],
            P::Focus => e.state("focus") || e.state("focus-visible"),
            P::FocusWithin => self.focus[i],
            P::Custom { name } if name.as_ref() == "-moz-focusring" => e.state("focus-visible"),
            P::Custom { name } if name.as_ref() == "-moz-placeholder-shown" => self.pseudo(
                i,
                &P::PlaceholderShown(lightningcss::vendor_prefix::VendorPrefix::None),
            ),
            P::Custom { name } if name.as_ref() == "-moz-ui-invalid" => e.state("user-invalid"),
            P::Custom { name } if name.as_ref() == "-o-prefocus" => e.state("prefocus"),
            P::UserInvalid => e.state("user-invalid"),
            P::UserValid => e.state("user-valid"),
            P::State { state } => e.state(&state.0),
            P::FocusVisible => e.state("focus-visible"),
            P::Active => e.state("active"),
            P::Target => e.state("target"),
            P::LocalLink => {
                link && if self.mode.reference() {
                    !profile::has_scheme(e.attr("href").unwrap_or_default())
                } else {
                    e.state("local-link")
                }
            }
            P::Valid => state.valid == Some(true),
            P::Invalid => state.valid == Some(false),
            P::Indeterminate => {
                state.mixed || e.state("indeterminate") || (tag == "progress" && !has("value"))
            }
            P::Defined => !tag.contains('-') || e.state("defined"),
            P::Default => {
                state.default_button
                    || e.state("default")
                    || (tag == "option" && has("selected"))
                    || (tag == "input"
                        && matches!(kind.as_str(), "radio" | "checkbox")
                        && has("checked"))
            }
            P::Fullscreen(_) => e.state("fullscreen"),
            P::Autofill(_) => e.state("autofill"),
            _ => false,
        }
    }
}
