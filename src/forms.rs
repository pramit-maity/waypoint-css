//! Infer initial control states from the input tree. Live states supplied
//! by a future DOM host take precedence over these static defaults.
use crate::Element;
use std::collections::HashMap;

#[derive(Default, Clone, Copy)]
pub struct State {
    pub selected: bool,
    pub mixed: bool,
    pub default_button: bool,
    pub valid: Option<bool>,
    pub range: Option<bool>,
}
#[derive(Default)]
struct Options {
    first: Option<usize>,
    current: Option<usize>,
    has_value: bool,
}
#[derive(Default)]
struct Radio {
    checked: Option<usize>,
    required: bool,
}

fn numeric(e: &Element, k: &str) -> Option<f64> {
    e.attr(k)?.parse::<f64>().ok().filter(|n| n.is_finite())
}
pub fn initial(nodes: &[Element], disabled: &[bool]) -> Vec<State> {
    let n = nodes.len();
    let mut states = vec![State::default(); n];
    let mut forms = vec![None; n];
    let mut owners = vec![None; n];
    let mut roots = vec![0; n];
    let mut submit = vec![false; n];
    let mut choices = HashMap::<usize, Options>::new();
    let mut groups = HashMap::<(usize, &str), Radio>::new();
    let mut radios = vec![None; n];
    for (i, e) in nodes.iter().enumerate() {
        let tag = e.tag.to_ascii_lowercase();
        let kind = e.attr("type").unwrap_or_default().to_ascii_lowercase();
        let has = |k| e.attr(k).is_some();
        roots[i] = e.parent.map_or(i, |p| roots[p]);
        forms[i] = if tag == "form" {
            Some(i)
        } else {
            e.parent.and_then(|p| forms[p])
        };
        owners[i] = if tag == "select" {
            Some(i)
        } else {
            e.parent.and_then(|p| owners[p])
        };
        if let Some(f) = forms[i]
            && !submit[f]
            && ((tag == "button" && !matches!(kind.as_str(), "button" | "reset"))
                || (tag == "input" && matches!(kind.as_str(), "submit" | "image")))
        {
            submit[f] = true;
            states[i].default_button = true;
        }
        if tag == "option" {
            states[i].selected = e.state("checked") || (has("selected") && !e.state("unchecked"));
            if let Some(s) = owners[i] {
                let opts = choices.entry(s).or_default();
                if !disabled[i] && opts.first.is_none() {
                    opts.first = Some(i)
                }
                if states[i].selected {
                    if let Some(old) = opts.current.replace(i)
                        && nodes[s].attr("multiple").is_none()
                    {
                        states[old].selected = false;
                        opts.has_value = false;
                    }
                    opts.has_value |= !e.attr("value").unwrap_or(&e.text).is_empty()
                }
            }
        }
        if tag == "input" && kind == "radio" {
            let name = e.attr("name").unwrap_or_default();
            let key = (
                if name.is_empty() {
                    i
                } else {
                    forms[i].unwrap_or(roots[i])
                },
                name,
            );
            radios[i] = Some(key);
            let radio = groups.entry(key).or_default();
            radio.required |= has("required");
            if e.state("checked") || (has("checked") && !e.state("unchecked")) {
                radio.checked = Some(i)
            }
        }
    }
    for (&s, opts) in &mut choices {
        if opts.current.is_none()
            && nodes[s].attr("multiple").is_none()
            && numeric(&nodes[s], "size").unwrap_or(1.) <= 1.
            && let Some(k) = opts.first
        {
            states[k].selected = true;
            opts.has_value = !nodes[k].attr("value").unwrap_or(&nodes[k].text).is_empty();
        }
    }
    for (i, e) in nodes.iter().enumerate() {
        let tag = e.tag.to_ascii_lowercase();
        let kind = e.attr("type").unwrap_or_default().to_ascii_lowercase();
        let value = e
            .attr("value")
            .unwrap_or(if tag == "textarea" { &e.text } else { "" });
        let required = e.attr("required").is_some();
        let s = &mut states[i];
        if let Some(key) = radios[i] {
            s.selected = groups[&key].checked == Some(i);
            s.mixed = groups[&key].checked.is_none();
        }
        if matches!(tag.as_str(), "form" | "fieldset") {
            s.valid = Some(true)
        } else if !disabled[i] {
            s.valid = match tag.as_str() {
                "input" if matches!(kind.as_str(), "hidden" | "reset" | "button") => None,
                "input" if kind == "checkbox" => Some(
                    !required
                        || e.state("checked")
                        || (e.attr("checked").is_some() && !e.state("unchecked")),
                ),
                "input" if kind == "radio" => {
                    Some(!groups[&radios[i].unwrap()].required || !s.mixed)
                }
                "select" => Some(!required || choices.get(&i).is_some_and(|o| o.has_value)),
                "button" if !matches!(kind.as_str(), "button" | "reset") => Some(true),
                "input" | "textarea" if e.attr("readonly").is_none() => {
                    let min = numeric(e, "min");
                    let max = numeric(e, "max");
                    if kind == "range" {
                        s.range = Some(true)
                    } else if kind == "number" && (min.is_some() || max.is_some()) {
                        s.range = Some(numeric(e, "value").is_none_or(|v| {
                            min.is_none_or(|x| v >= x) && max.is_none_or(|x| v <= x)
                        }));
                    }
                    let present = !value.is_empty() || matches!(kind.as_str(), "range" | "color");
                    Some((!required || present) && s.range != Some(false))
                }
                _ => None,
            }
        }
        if e.state("invalid") {
            s.valid = Some(false)
        } else if e.state("valid") {
            s.valid = Some(true)
        }
    }
    let mut bad = vec![false; n];
    for i in (0..n).rev() {
        bad[i] |= states[i].valid == Some(false);
        if bad[i] {
            if nodes[i].tag.eq_ignore_ascii_case("form")
                || nodes[i].tag.eq_ignore_ascii_case("fieldset")
            {
                states[i].valid = Some(false)
            }
            if let Some(p) = nodes[i].parent {
                bad[p] = true
            }
        }
    }
    states
}
