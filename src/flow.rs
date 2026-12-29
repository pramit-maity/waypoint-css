//! Map logical properties into the same cascade slots as physical properties.
//! Direction and writing mode must be known before comparing the declarations.
use crate::{Candidates, Properties, variables};

pub fn vertical(map: &Properties) -> bool {
    map.get("writing-mode")
        .is_some_and(|s| s.starts_with("vertical-") || s.starts_with("sideways-"))
}
pub struct Flow {
    vertical: bool,
    inline: [&'static str; 2],
    block: [&'static str; 2],
}

fn axis(
    key: &str,
    list: &Candidates<'_>,
    parent: Option<&Properties>,
    vars: &Properties,
    dir: Option<&str>,
) -> String {
    let initial = if key == "direction" {
        "ltr"
    } else {
        "horizontal-tb"
    };
    let inherited = parent
        .and_then(|p| p.get(key))
        .map_or(initial, String::as_str);
    let mut skip = None;
    for (p, d) in list.iter().rev() {
        if d.name != key && !(key == "writing-mode" && d.name == "all") {
            continue;
        }
        let group = (p.important, p.layer, p.inline);
        if skip == Some(group) {
            continue;
        }
        let Some(v) = variables::substitute(&d.value, vars) else {
            return inherited.to_owned();
        };
        match v.trim().to_ascii_lowercase().as_str() {
            "revert-layer" => skip = Some(group),
            "initial" => return initial.to_owned(),
            "inherit" | "unset" | "revert" => return inherited.to_owned(),
            v => return v.to_owned(),
        }
    }
    dir.unwrap_or(inherited).to_ascii_lowercase()
}
impl Flow {
    pub fn new(
        list: &Candidates<'_>,
        parent: Option<&Properties>,
        vars: &Properties,
        dir: Option<&str>,
    ) -> Self {
        let rtl = axis("direction", list, parent, vars, dir) == "rtl";
        let mode = axis("writing-mode", list, parent, vars, None);
        let vertical = mode.starts_with("vertical-") || mode.starts_with("sideways-");
        let mut inline = if vertical {
            ["top", "bottom"]
        } else {
            ["left", "right"]
        };
        let mut block = if vertical {
            ["left", "right"]
        } else {
            ["top", "bottom"]
        };
        if rtl != (mode == "sideways-lr") {
            inline.reverse()
        }
        if mode.ends_with("-rl") {
            block.reverse()
        }
        Self {
            vertical,
            inline,
            block,
        }
    }

    pub fn physical(&self, name: &str) -> Option<String> {
        if !name.contains("inline") && !name.contains("block") && !name.ends_with("-radius") {
            return None;
        }
        for (axis, sides, is_vertical) in [
            ("inline", self.inline, self.vertical),
            ("block", self.block, !self.vertical),
        ] {
            let size = if is_vertical { "height" } else { "width" };
            for prefix in ["", "min-", "max-"] {
                if name
                    .strip_prefix(prefix)
                    .and_then(|v| v.strip_suffix("-size"))
                    == Some(axis)
                {
                    return Some(format!("{prefix}{size}"));
                }
            }
            if name == format!("overflow-{axis}") {
                return Some(
                    if is_vertical {
                        "overflow-y"
                    } else {
                        "overflow-x"
                    }
                    .into(),
                );
            }
            for (i, edge) in ["start", "end"].iter().enumerate() {
                let middle = format!("{axis}-{edge}");
                let side = sides[i];
                if name.strip_prefix("inset-") == Some(&middle) {
                    return Some(side.into());
                }
                if name.contains(&middle)
                    && [
                        "margin-",
                        "padding-",
                        "scroll-margin-",
                        "scroll-padding-",
                        "border-",
                    ]
                    .iter()
                    .any(|p| name.starts_with(p))
                {
                    return Some(name.replace(&middle, side));
                }
            }
        }
        if name.ends_with("-radius") {
            for (b, first) in ["start", "end"].iter().enumerate() {
                for (i, last) in ["start", "end"].iter().enumerate() {
                    if name == format!("border-{first}-{last}-radius") {
                        let (y, x) = if self.vertical {
                            (self.inline[i], self.block[b])
                        } else {
                            (self.block[b], self.inline[i])
                        };
                        return Some(format!("border-{y}-{x}-radius"));
                    }
                }
            }
        }
        None
    }
}
