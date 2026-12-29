use crate::{
    Environment, Properties, syntax,
    units::{Metrics, px},
};
use lightningcss::{
    properties::{Property, PropertyId},
    traits::Parse,
    values::color::CssColor,
};
// Supported longhands, initial values and inheritance flags.
const PROPERTIES: &[(&str, &str, bool)] = &[
    ("color", "#000000", true),
    ("background-color", "#00000000", false),
    ("display", "inline", false),
    ("visibility", "visible", true),
    ("font-size", "16px", true),
    ("font-family", "serif", true),
    ("font-weight", "400", true),
    ("font-style", "normal", true),
    ("text-align", "start", true),
    ("width", "auto", false),
    ("height", "auto", false),
    ("margin-top", "0px", false),
    ("margin-right", "0px", false),
    ("margin-bottom", "0px", false),
    ("margin-left", "0px", false),
    ("padding-top", "0px", false),
    ("padding-right", "0px", false),
    ("padding-bottom", "0px", false),
    ("padding-left", "0px", false),
];

fn number(s: &str) -> Option<f64> {
    if s.ends_with('.')
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'E' | b'e'))
    {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) fn font_size(properties: &Properties) -> f64 {
    properties
        .get("font-size")
        .and_then(|v| v.strip_suffix("px"))
        .and_then(number)
        .unwrap_or(16.0)
}

fn nonnegative(k: &str) -> bool {
    matches!(
        k,
        "width"
            | "height"
            | "min-width"
            | "min-height"
            | "max-width"
            | "max-height"
            | "font-size"
            | "line-height"
            | "row-gap"
            | "column-gap"
            | "flex-grow"
            | "flex-shrink"
            | "flex-basis"
            | "outline-width"
    ) || k.starts_with("padding-")
        || k.ends_with("-radius")
        || (k.starts_with("border-") && k.ends_with("-width"))
}
fn invalid_negative(k: &str, v: &str) -> bool {
    nonnegative(k)
        && v.starts_with('-')
        && v.as_bytes()
            .get(1)
            .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
        && v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%')
            .parse::<f64>()
            .is_ok_and(|n| n < 0.)
}

pub fn expand(name: &str, raw: &str, dynamic: bool) -> Option<Vec<(String, String)>> {
    let name = match name {
        "grid-row-gap" => "row-gap",
        "grid-column-gap" => "column-gap",
        "grid-gap" => "gap",
        n => n,
    };
    let raw = raw.trim();
    if raw.is_empty() || !syntax::safe_depth(raw, 32) {
        return None;
    }
    if !dynamic
        && !matches!(
            raw.to_ascii_lowercase().as_str(),
            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        )
    {
        let value = raw.to_ascii_lowercase();
        if (name == "direction" && !matches!(value.as_str(), "ltr" | "rtl"))
            || (name == "writing-mode"
                && !matches!(
                    value.as_str(),
                    "horizontal-tb" | "vertical-rl" | "vertical-lr" | "sideways-rl" | "sideways-lr"
                ))
        {
            return None;
        }
    }
    let id = PropertyId::from(name);
    let vendor = name.starts_with('-');
    if name == "columns"
        && !dynamic
        && !raw.contains(char::is_whitespace)
        && !matches!(
            raw,
            "initial" | "unset" | "inherit" | "revert" | "revert-layer"
        )
    {
        let (width, count) = if raw.parse::<u32>().is_ok_and(|x| x > 0) {
            ("auto", raw)
        } else if raw == "auto" || lightningcss::values::length::Length::parse_string(raw).is_ok() {
            (raw, "auto")
        } else {
            return None;
        };
        return Some(vec![
            ("column-width".into(), width.into()),
            ("column-count".into(), count.into()),
        ]);
    }
    let extra = matches!(
        name,
        "cursor"
            | "columns"
            | "content"
            | "background-blend-mode"
            | "outline-offset"
            | "float"
            | "clear"
            | "clip"
            | "border-collapse"
            | "border-spacing"
            | "font-variant-numeric"
            | "font-variant"
            | "font-variant-ligatures"
            | "font-variant-east-asian"
            | "font-variant-position"
            | "font-size-adjust"
            | "font-synthesis"
            | "color-adjust"
            | "vertical-align"
            | "text-overflow"
            | "text-emphasis"
            | "touch-action"
            | "pointer-events"
            | "user-select"
            | "will-change"
            | "appearance"
            | "content-visibility"
            | "contain-intrinsic-size"
            | "isolation"
            | "text-wrap"
            | "text-wrap-mode"
            | "text-wrap-style"
            | "text-size-adjust"
            | "text-decoration-skip-ink"
            | "scrollbar-width"
            | "scrollbar-color"
            | "scrollbar-gutter"
            | "accent-color"
            | "caret-color"
            | "color-scheme"
            | "forced-color-adjust"
            | "print-color-adjust"
            | "backface-visibility"
            | "overscroll-behavior"
            | "overscroll-behavior-x"
            | "overscroll-behavior-y"
            | "shape-outside"
            | "scroll-behavior"
            | "fill"
            | "stroke"
            | "stroke-width"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "fill-rule"
            | "fill-opacity"
            | "stroke-opacity"
            | "paint-order"
            | "clip-rule"
            | "vector-effect"
            | "text-rendering"
            | "offset-path"
            | "font-optical-sizing"
            | "font-variation-settings"
            | "font-feature-settings"
            | "font-kerning"
            | "speak"
            | "hyphens"
            | "unicode-bidi"
            | "direction"
            | "overflow-wrap"
            | "word-break"
            | "overflow-anchor"
            | "object-fit"
            | "object-position"
            | "mix-blend-mode"
            | "box-decoration-break"
            | "field-sizing"
            | "resize"
            | "caption-side"
            | "empty-cells"
            | "table-layout"
            | "quotes"
            | "orphans"
            | "widows"
            | "speak-as"
            | "tab-size"
            | "zoom"
            | "interpolate-size"
            | "view-transition-name"
            | "container-type"
            | "container-name"
            | "contain"
            | "writing-mode"
            | "text-orientation"
            | "text-underline-offset"
            | "text-underline-position"
            | "text-shadow"
            | "list-style-position"
            | "image-rendering"
            | "shape-rendering"
            | "counter-reset"
            | "counter-increment"
            | "counter-set"
            | "text-indent"
            | "animation-timeline"
            | "animation-range"
            | "animation-composition"
            | "timeline-scope"
            | "scroll-timeline"
            | "scroll-snap-type"
            | "scroll-snap-align"
            | "scroll-snap-stop"
            | "break-inside"
            | "break-before"
            | "break-after"
            | "page-break-before"
            | "page-break-after"
            | "page-break-inside"
            | "line-clamp"
    );
    if matches!(id, PropertyId::Custom(_)) && !extra && !vendor {
        return None;
    }
    let wide = matches!(
        raw.to_ascii_lowercase().as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    );
    if dynamic || wide {
        let v = if dynamic {
            String::new()
        } else {
            raw.to_ascii_lowercase()
        };
        if !vendor && let Some(keys) = id.longhands() {
            return Some(
                keys.into_iter()
                    .map(|k| (k.name().to_owned(), v.clone()))
                    .collect(),
            );
        }
        return Some(vec![(name.into(), v)]);
    }
    if vendor || matches!(id, PropertyId::Custom(_)) {
        return Some(vec![(name.into(), raw.into())]);
    }
    if (matches!(name, "text-shadow" | "box-shadow") && raw.eq_ignore_ascii_case("none"))
        || (name == "text-align" && raw == "-webkit-match-parent")
    {
        return Some(vec![(name.into(), raw.into())]);
    }
    let parsed = Property::parse_string(id.clone(), raw, Default::default()).ok()?;
    if matches!(parsed, Property::Unparsed(_)) {
        if !(raw.contains("env(")
            || raw.contains("attr(")
            || matches!(
                name,
                "content"
                    | "cursor"
                    | "filter"
                    | "font-variation-settings"
                    | "font-feature-settings"
                    | "transition-timing-function"
                    | "animation-timing-function"
            )
            || name.starts_with("grid-")
            || name == "background-image" && raw.contains("gradient("))
        {
            return None;
        }
        return Some(vec![(name.into(), raw.into())]);
    }
    if invalid_negative(name, raw) {
        return None;
    }
    if name == "font-weight" && number(raw).is_some_and(|n| !(1.0..=1000.0).contains(&n)) {
        return None;
    }
    if let Some(keys) = id.longhands() {
        let mut out = Vec::new();
        for key in keys {
            let Some(p) = parsed.longhand(&key) else {
                continue;
            };
            let value = p.value_to_css_string(Default::default()).ok()?;
            if invalid_negative(key.name(), &value) && !raw.contains("calc(") {
                return None;
            }
            out.push((key.name().to_owned(), value));
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    Some(vec![(name.into(), raw.into())])
}

fn inherited(k: &str) -> bool {
    matches!(
        k,
        "color"
            | "visibility"
            | "direction"
            | "line-height"
            | "letter-spacing"
            | "word-spacing"
            | "white-space"
            | "text-align"
            | "text-indent"
            | "text-transform"
            | "text-shadow"
            | "text-rendering"
            | "overflow-wrap"
            | "word-wrap"
            | "word-break"
            | "hyphens"
            | "writing-mode"
            | "cursor"
            | "pointer-events"
            | "list-style-type"
            | "list-style-position"
            | "list-style-image"
            | "quotes"
            | "tab-size"
            | "border-collapse"
            | "border-spacing"
            | "caption-side"
            | "empty-cells"
            | "fill"
            | "fill-opacity"
            | "fill-rule"
            | "stroke"
            | "stroke-width"
            | "stroke-opacity"
            | "color-scheme"
            | "accent-color"
            | "caret-color"
            | "text-wrap-mode"
            | "text-wrap-style"
    ) || k.starts_with("font-")
}
fn initial(k: &str) -> &'static str {
    if let Some((_, v, _)) = PROPERTIES.iter().find(|(key, _, _)| *key == k) {
        return v;
    }
    match k {
        "opacity" | "flex-shrink" | "fill-opacity" | "stroke-opacity" => "1",
        "position" => "static",
        "content-visibility" => "visible",
        "box-sizing" => "content-box",
        "overflow-x" | "overflow-y" => "visible",
        "direction" => "ltr",
        "writing-mode" => "horizontal-tb",
        "flex-direction" => "row",
        "flex-wrap" => "nowrap",
        "flex-grow" | "order" => "0",
        "background-image"
        | "float"
        | "clear"
        | "text-decoration-line"
        | "transform"
        | "box-shadow"
        | "max-width"
        | "max-height"
        | "text-transform"
        | "stroke"
        | "outline-style" => "none",
        "background-repeat" => "repeat",
        "background-attachment" => "scroll",
        "background-origin" => "padding-box",
        "background-clip" => "border-box",
        "background-position-x" | "background-position-y" => "0%",
        "line-height" | "letter-spacing" | "word-spacing" | "white-space" | "font-stretch"
        | "justify-content" | "align-items" | "align-content" | "column-gap" | "row-gap"
        | "content" => "normal",
        "text-indent" => "0px",
        "fill" => "#000000",
        _ if k.ends_with("-color") => "currentcolor",
        _ if k.ends_with("-radius") => "0px",
        _ if k.starts_with("border-") && k.ends_with("-style") => "none",
        _ if k.starts_with("border-") && k.ends_with("-width") => "medium",
        _ => "auto",
    }
}
fn color(v: &str, dark: bool, current: &str) -> Option<String> {
    let mut c = CssColor::parse_string(v).ok()?;
    while let CssColor::LightDark(light, night) = c {
        c = if dark { *night } else { *light }
    }
    if matches!(c, CssColor::CurrentColor) {
        return Some(current.into());
    }
    let CssColor::RGBA(rgba) = c.to_rgb().ok()? else {
        return None;
    };
    let mut hex = format!("#{:02x}{:02x}{:02x}", rgba.red, rgba.green, rgba.blue);
    if rgba.alpha != 255 {
        hex.push_str(&format!("{:02x}", rgba.alpha))
    }
    Some(hex)
}
fn resolve(
    name: &str,
    v: &str,
    metrics: &Metrics<'_>,
    current: &str,
    parent: &Properties,
) -> String {
    if name == "color" || name.ends_with("-color") || matches!(name, "fill" | "stroke") {
        return color(v, metrics.env.dark, current).unwrap_or_else(|| v.to_owned());
    }
    if name == "font-weight" {
        let w = parent.get(name).and_then(|v| number(v)).unwrap_or(400.);
        return match v.to_ascii_lowercase().as_str() {
            "normal" => "400",
            "bold" => "700",
            "bolder" if w < 350. => "400",
            "bolder" if w < 550. => "700",
            "bolder" => "900",
            "lighter" if w < 550. => "100",
            "lighter" if w < 750. => "400",
            "lighter" => "700",
            _ => v,
        }
        .into();
    }
    if name == "font-size" {
        let f = match v.to_ascii_lowercase().as_str() {
            "xx-small" => Some(9.),
            "x-small" => Some(10.),
            "small" => Some(13.),
            "medium" => Some(16.),
            "large" => Some(18.),
            "x-large" => Some(24.),
            "xx-large" => Some(32.),
            "xxx-large" => Some(48.),
            "smaller" => Some(metrics.em / 1.2),
            "larger" => Some(metrics.em * 1.2),
            _ => None,
        };
        if let Some(value) = f {
            return px(value);
        }
    }
    if matches!(name, "opacity" | "stroke-opacity" | "fill-opacity") {
        let alpha = if let Some(n) = v.strip_suffix('%') {
            number(n).map(|v| v / 100.)
        } else {
            number(v)
        };
        if let Some(n) = alpha {
            return n.clamp(0., 1.).to_string();
        }
    }
    if matches!(
        name,
        "font-family"
            | "content"
            | "animation-name"
            | "transition-property"
            | "counter-reset"
            | "counter-increment"
    ) {
        return v.into();
    }
    let mut out = metrics.convert(name, v);
    if invalid_negative(name, &out) {
        out = "0px".into()
    }
    if number(&out) == Some(0.)
        && (nonnegative(name)
            || name.starts_with("margin-")
            || matches!(
                name,
                "top"
                    | "right"
                    | "bottom"
                    | "left"
                    | "letter-spacing"
                    | "word-spacing"
                    | "text-indent"
            ))
        && !matches!(name, "flex-grow" | "flex-shrink" | "line-height")
    {
        return "0px".into();
    }
    if matches!(
        name,
        "display"
            | "position"
            | "direction"
            | "writing-mode"
            | "font-style"
            | "visibility"
            | "box-sizing"
            | "text-align"
            | "text-transform"
            | "float"
            | "clear"
    ) {
        out.make_ascii_lowercase()
    }
    out
}

pub(crate) fn compute(
    winning: &Properties,
    parent: Option<&Properties>,
    root: f64,
    env: &Environment,
    query: crate::units::QuerySize,
) -> Properties {
    let is_root = parent.is_none();
    let empty = Properties::new();
    let parent = parent.unwrap_or(&empty);
    let mut metrics = Metrics {
        em: font_size(parent),
        rem: root,
        query,
        env,
    };
    let mut out = Properties::new();
    let current = parent.get("color").map_or("#000000", String::as_str);
    let mut keys = vec!["font-size", "color"];
    keys.extend(PROPERTIES.iter().map(|v| v.0));
    keys.extend(parent.keys().filter(|k| inherited(k)).map(String::as_str));
    keys.extend(winning.keys().filter(|k| *k != "all").map(String::as_str));
    for k in keys {
        if out.contains_key(k) {
            continue;
        }
        let specified = winning
            .get(k)
            .or_else(|| {
                if k != "unicode-bidi" && k != "direction" {
                    winning.get("all")
                } else {
                    None
                }
            })
            .map(String::as_str)
            .unwrap_or("unset");
        let inherit =
            specified == "inherit" || matches!(specified, "unset" | "revert") && inherited(k);
        let value = if inherit && let Some(v) = parent.get(k) {
            v.clone()
        } else {
            let v = if matches!(specified, "initial" | "inherit" | "unset" | "revert") {
                initial(k)
            } else {
                specified
            };
            let current = out.get("color").map_or(current, String::as_str);
            resolve(k, v, &metrics, current, parent)
        };
        out.insert(k.to_string(), value);
        if k == "font-size" {
            metrics.em = font_size(&out);
            if is_root {
                metrics.rem = metrics.em
            }
        }
    }
    out
}
