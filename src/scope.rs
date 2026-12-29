//! Scope boundaries and cascade proximity for element trees in parent order.
use crate::{
    Element, Selector, SelectorMode,
    selector::Tree,
    syntax::{boundary, split},
};

fn group(s: &str) -> Option<(&str, &str)> {
    let inside = s.trim_start().strip_prefix('(')?;
    let end = boundary(inside, &[')'])?.0;
    Some((inside[..end].trim(), inside[end + 1..].trim_start()))
}

fn selectors(s: &str, mode: SelectorMode) -> Option<Vec<Selector>> {
    split(s, ',')
        .into_iter()
        .map(|x| {
            let sel = Selector::parse_in(x, mode)?;
            sel.pseudo.is_none().then_some(sel)
        })
        .collect()
}

pub struct Scope {
    start: Vec<Selector>,
    end: Vec<Selector>,
}
impl Scope {
    pub fn parse(args: &str, mode: SelectorMode) -> Option<Self> {
        let (root, rest) = if args.starts_with('(') {
            group(args)?
        } else {
            (":scope", args)
        };
        let start = selectors(root, mode)?;
        let end = if rest.is_empty() {
            vec![]
        } else {
            if !rest.get(..2)?.eq_ignore_ascii_case("to") {
                return None;
            }
            let (limit, tail) = group(&rest[2..])?;
            if !tail.is_empty() {
                return None;
            }
            selectors(limit, mode)?
        };
        Some(Self { start, end })
    }

    pub fn distances(
        &self,
        nodes: &[Element],
        tree: &mut Tree<'_>,
        outer: Option<&[Option<usize>]>,
    ) -> Vec<Option<usize>> {
        let mask = |selectors: &[Selector], tree: &Tree<'_>| {
            let mut mask = vec![false; nodes.len()];
            for s in selectors {
                for (flag, hit) in mask.iter_mut().zip(s.matches(tree)) {
                    *flag |= hit
                }
            }
            mask
        };
        let mut roots = mask(&self.start, tree);
        if let Some(outer) = outer {
            for (root, parent_scope) in roots.iter_mut().zip(outer) {
                *root &= parent_scope.is_some();
            }
        }
        tree.scope = Some(roots);
        let limits = mask(&self.end, tree);
        let mut distance = vec![None; nodes.len()];
        for (i, e) in nodes.iter().enumerate() {
            if outer.is_some_and(|v| v[i].is_none()) {
                continue;
            }
            if tree.scope.as_ref().is_some_and(|r| r[i]) {
                distance[i] = Some(0);
            } else if !limits[i]
                && let Some(p) = e.parent
            {
                distance[i] = distance[p].map(|d| d + 1)
            }
        }
        distance
    }
}
