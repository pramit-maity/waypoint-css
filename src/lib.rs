#![forbid(unsafe_code)]
//! Standalone CSS parser and author-style cascade.
//!
//! ```
//! use browser_css::{Element, Stylesheet};
//! let css = Stylesheet::parse("p { color: red; padding: 1em 0 }");
//! let styles = css.compute(&[Element::new("p")], 800.0)?;
//! assert_eq!(styles.elements[0].properties["color"], "#ff0000");
//! assert_eq!(styles.elements[0].properties["padding-left"], "0px");
//! # Ok::<(), String>(())
//! ```

mod conditions;
mod flow;
mod forms;
mod input;
mod profile;
mod registration;
mod scope;
mod selector;
pub use profile::SelectorMode;
mod syntax;
mod units;
mod values;
mod variables;
pub use input::elements_from_json;

use selector::Tree;
pub use selector::{Selector, Specificity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Properties = BTreeMap<String, String>;

/// Parents use zero-based indices into the input slice and must come before their children.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub tag: String,
    #[serde(default)]
    pub parent: Option<usize>,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub states: Vec<String>,
    #[serde(default)]
    pub container: Option<Container>,
}

/// Measured size supplied by the caller for size container queries.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Container {
    #[serde(default)]
    pub name: String,
    pub width: f64,
    #[serde(default)]
    pub height: Option<f64>,
}
impl Element {
    fn state(&self, s: &str) -> bool {
        self.states
            .iter()
            .any(|v| v.trim_start_matches(':').eq_ignore_ascii_case(s))
    }
    pub fn new(tag: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            parent: None,
            attributes: BTreeMap::new(),
            text: String::new(),
            states: Vec::new(),
            container: None,
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .get(name)
            .or_else(|| {
                self.attributes
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v)
            })
            .map(String::as_str)
    }
}

#[derive(Debug, Serialize, Default)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
    pub warnings: Vec<String>,
    pub layers: Vec<String>,
    pub at_rules: Vec<AtRule>,
    #[serde(skip)]
    expanded_bytes: usize,
    #[serde(skip)]
    mode: SelectorMode,
}

#[derive(Debug, Serialize)]
pub struct AtRule {
    pub name: String,
    pub prelude: String,
    pub body: Option<String>,
    pub conditions: Vec<String>,
    pub layer: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
    pub media: Media,
    pub conditions: Vec<String>,
    pub layer: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct Media {
    pub min_width: f64,
    pub max_width: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Environment {
    pub width: f64,
    pub height: f64,
    pub dark: bool,
    pub reduced_motion: bool,
    pub print: bool,
    pub resolution: f64,
    pub moz_document: bool,
}
impl Default for Environment {
    fn default() -> Self {
        Self {
            width: 1280.,
            height: 720.,
            dark: false,
            reduced_motion: false,
            print: false,
            resolution: 1.,
            moz_document: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Declaration {
    pub name: String,
    pub value: String,
    pub important: bool,
    #[serde(skip)]
    longhands: Vec<(String, String)>,
    #[serde(skip)]
    dynamic: bool,
}
impl Declaration {
    pub fn supported(&self) -> bool {
        !self.longhands.is_empty()
    }
}

#[derive(Debug, Serialize)]
pub struct StyleResult {
    pub elements: Vec<ComputedStyle>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ComputedStyle {
    pub index: usize,
    pub tag: String,
    pub properties: Properties,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pseudo_elements: BTreeMap<String, Properties>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Priority {
    important: bool,
    inline: bool,
    layer: usize,
    specificity: Specificity,
    proximity: std::cmp::Reverse<usize>,
}
type Candidates<'a> = Vec<(Priority, &'a Declaration)>;

fn apply<'a>(
    out: &mut Candidates<'a>,
    decls: &'a [Declaration],
    spec: Specificity,
    layer: usize,
    inline: bool,
    distance: usize,
) {
    for d in decls.iter().filter(|d| d.supported()) {
        let layer = if d.important {
            usize::MAX - layer
        } else {
            layer
        };
        out.push((
            Priority {
                important: d.important,
                inline,
                layer,
                specificity: spec,
                proximity: std::cmp::Reverse(distance),
            },
            d,
        ));
    }
}

fn cascade(
    mut list: Candidates<'_>,
    parent: Option<&Properties>,
    root: f64,
    env: &Environment,
    query: units::QuerySize,
    dir: Option<&str>,
    registry: &registration::Registry,
) -> Result<Properties, String> {
    list.sort_by_key(|(p, _)| *p);
    let mut raw = Properties::new();
    if let Some(p) = parent {
        raw.extend(
            p.iter()
                .filter(|(k, _)| k.starts_with("--"))
                .map(|(k, v)| (k.clone(), v.clone())),
        );
    }
    let mut blocked = BTreeMap::new();
    let mut custom = Properties::new();
    for (priority, d) in list.iter().rev().filter(|(_, d)| d.name.starts_with("--")) {
        let key = d.name.as_str();
        let group = (priority.inline, priority.layer, priority.important);
        if blocked.get(key) == Some(&group) || custom.contains_key(key) {
            continue;
        }
        if d.value.eq_ignore_ascii_case("revert-layer") {
            blocked.insert(key, group);
            continue;
        }
        custom.insert(d.name.clone(), d.value.clone());
    }
    let vars = variables::resolve(raw, custom, registry)?;
    let flow = flow::Flow::new(&list, parent, &vars, dir);
    let mut aliases = Properties::new();
    let mut winning = Properties::new();
    let mut skipped = BTreeMap::<String, _>::new();
    let mut all: Vec<((bool, usize, bool), String)> = Vec::new();
    let mut bytes = 0usize;
    for (priority, d) in list.iter().rev() {
        if d.name.starts_with("--") {
            continue;
        }
        let group = (priority.inline, priority.layer, priority.important);
        let computed;
        let props = if d.dynamic {
            computed = variables::substitute(&d.value, &vars)
                .and_then(|s| values::expand(&d.name, &s, false))
                .unwrap_or_else(|| {
                    d.longhands
                        .iter()
                        .map(|(k, _)| (k.clone(), "unset".to_owned()))
                        .collect()
                });
            &computed
        } else {
            &d.longhands
        };
        for (original, value) in props {
            let name = if let Some(physical) = flow.physical(original) {
                &*aliases.entry(original.clone()).or_insert(physical)
            } else {
                original
            };
            if name == "all" {
                all.push((group, value.clone()));
                continue;
            }
            if winning.contains_key(name) || skipped.get(name) == Some(&group) {
                continue;
            }
            if !matches!(name.as_str(), "direction" | "unicode-bidi")
                && let Some((_, global)) = all.iter().find(|(_, v)| v != "revert-layer")
            {
                winning.insert(name.clone(), global.clone());
                continue;
            }
            if value.eq_ignore_ascii_case("revert-layer")
                || all.iter().any(|(g, v)| *g == group && v == "revert-layer")
            {
                skipped.insert(name.clone(), group);
                continue;
            }
            bytes += name.len() + value.len();
            if bytes > 8 * 1024 * 1024 {
                return Err("expanded style exceeds 8 MiB".into());
            }
            winning.insert(name.clone(), value.clone());
        }
    }
    if let Some((_, v)) = all.iter().find(|(_, v)| v != "revert-layer") {
        winning.insert("all".into(), v.clone());
    }
    if let Some(direction) = dir {
        winning
            .entry("direction".into())
            .or_insert_with(|| direction.to_ascii_lowercase());
    }
    let mut result = values::compute(&winning, parent, root, env, query);
    for (alias, key) in aliases {
        if let Some(v) = result.get(&key) {
            result.insert(alias, v.clone());
        }
    }
    result.extend(vars);
    Ok(result)
}

impl Stylesheet {
    pub fn compute(
        &self,
        elements: &[Element],
        viewport_width: f64,
    ) -> Result<StyleResult, String> {
        self.compute_with(
            elements,
            Environment {
                width: viewport_width,
                ..Default::default()
            },
        )
    }
    pub fn compute_with(
        &self,
        elements: &[Element],
        env: Environment,
    ) -> Result<StyleResult, String> {
        if ![env.width, env.height, env.resolution]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
            || env.resolution == 0.
        {
            return Err("invalid viewport size or resolution".into());
        }
        if elements.len() > 20_000 {
            return Err("too many elements, limit is 20000".into());
        }
        let mut tree = Tree::new(elements, self.mode)?;
        let mut warnings = self.warnings.clone();
        let registry = registration::collect(&self.at_rules, &env, self.mode, &mut warnings);
        let mut matches: Vec<BTreeMap<&str, Candidates>> =
            (0..elements.len()).map(|_| BTreeMap::new()).collect();
        let mut operations = 0usize;
        let mut assignments = 0usize;
        for rule in &self.rules {
            if !rule.conditions.iter().all(|q| {
                q.starts_with("scope ")
                    || q.starts_with("container ")
                    || conditions::applies(q, &env, self.mode)
            }) {
                continue;
            }
            tree.scope = None;
            let mut proximity: Option<Vec<Option<usize>>> = None;
            for args in rule
                .conditions
                .iter()
                .filter_map(|q| q.strip_prefix("scope "))
            {
                let scope = scope::Scope::parse(args, self.mode).ok_or("invalid scope")?;
                proximity = Some(scope.distances(elements, &mut tree, proximity.as_deref()));
            }
            let mut eligible: Option<Vec<bool>> = None;
            for q in rule
                .conditions
                .iter()
                .filter_map(|q| q.strip_prefix("container "))
            {
                let allowed = conditions::containers(q, elements, &env);
                if let Some(mask) = &mut eligible {
                    for (v, a) in mask.iter_mut().zip(allowed) {
                        *v &= a
                    }
                } else {
                    eligible = Some(allowed)
                }
            }
            let layer = rule
                .layer
                .as_ref()
                .and_then(|key| self.layers.iter().position(|n| n == key))
                .unwrap_or(self.layers.len());
            for selector in &rule.selectors {
                operations = operations.saturating_add(elements.len());
                if operations > 100_000_000 {
                    return Err("selector work limit exceeded, use a smaller element sample".into());
                }
                let pseudo = selector.pseudo.as_deref().unwrap_or("");
                for (index, (node, matched)) in
                    matches.iter_mut().zip(selector.matches(&tree)).enumerate()
                {
                    let Some(distance) = proximity.as_ref().map_or(Some(usize::MAX), |v| v[index])
                    else {
                        continue;
                    };
                    if matched && eligible.as_ref().is_none_or(|mask| mask[index]) {
                        assignments += rule.declarations.len();
                        if assignments > 2_000_000 {
                            return Err("cascade work limit exceeded".into());
                        }
                        apply(
                            node.entry(pseudo).or_default(),
                            &rule.declarations,
                            selector.specificity,
                            layer,
                            false,
                            distance,
                        );
                    }
                }
            }
        }
        let mut computed: Vec<ComputedStyle> = Vec::with_capacity(elements.len());
        let mut sizes = Vec::with_capacity(elements.len());
        let mut queries = Vec::with_capacity(elements.len());
        let mut bytes = 0usize;
        for (index, (e, mut selected)) in elements.iter().zip(matches).enumerate() {
            let parent = e.parent.map(|p| &computed[p].properties);
            let root = e.parent.map_or(16., |p| sizes[p]);
            let mut base = selected.remove("").unwrap_or_default();
            let inline = syntax::declarations(
                &syntax::strip_comments(e.attr("style").unwrap_or(""), &mut warnings),
                &mut warnings,
            );
            apply(&mut base, &inline, [0; 3], 0, true, usize::MAX);
            let query = e
                .parent
                .map_or_else(|| units::QuerySize::viewport(&env), |p| queries[p]);
            let dir = e
                .attr("dir")
                .filter(|d| d.eq_ignore_ascii_case("ltr") || d.eq_ignore_ascii_case("rtl"));
            let properties = cascade(base, parent, root, &env, query, dir, &registry)?;
            let child_query = query.descend(e.container.as_ref(), flow::vertical(&properties));
            queries.push(child_query);
            let root = if parent.is_none() {
                values::font_size(&properties)
            } else {
                root
            };
            sizes.push(root);
            let mut pseudo_elements = BTreeMap::new();
            for (name, styles) in selected {
                pseudo_elements.insert(
                    name.to_owned(),
                    cascade(
                        styles,
                        Some(&properties),
                        root,
                        &env,
                        child_query,
                        None,
                        &registry,
                    )?,
                );
            }
            for map in std::iter::once(&properties).chain(pseudo_elements.values()) {
                bytes += map
                    .iter()
                    .map(|(k, v)| k.len() + v.len() + 64)
                    .sum::<usize>();
            }
            if bytes > 128 * 1024 * 1024 {
                return Err("computed styles exceed output limit".into());
            }
            computed.push(ComputedStyle {
                index,
                tag: e.tag.clone(),
                properties,
                pseudo_elements,
            });
        }
        Ok(StyleResult {
            elements: computed,
            warnings,
        })
    }
}
