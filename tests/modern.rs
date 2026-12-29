use browser_css::{Element, Environment, Properties, StyleResult, Stylesheet, elements_from_json};

const TREE: &str = r#"[
{"tag":"main","attributes":{"id":"page","lang":"en-IN"},"container":{"name":"board","width":670}},
{"tag":"article","parent":0,"attributes":{"class":"card top"}},
{"tag":"h2","parent":1,"text":"Intro"},
{"tag":"p","parent":1,"attributes":{"class":"lead","data-file":"Intro.HTML","id":"p:1"}},
{"tag":"p","parent":1,"attributes":{"class":"lead next"},"states":["hover","focus-visible"]},
{"tag":"p","parent":1,"attributes":{"class":"end"},"text":"text"},
{"tag":"article","parent":0,"attributes":{"class":"card"}},
{"tag":"a","parent":6,"attributes":{"href":"/start"}}
]"#;
fn compute(css: &str, env: Environment) -> StyleResult {
    let sheet = Stylesheet::parse(css);
    assert!(sheet.warnings.is_empty(), "{css} {:?}", sheet.warnings);
    sheet
        .compute_with(&elements_from_json(TREE).unwrap(), env)
        .unwrap()
}
fn hits(selector: &str) -> Vec<usize> {
    let css = format!("{selector}{{width:37px}}");
    compute(&css, Environment::default())
        .elements
        .into_iter()
        .filter(|e| e.properties["width"] == "37px")
        .map(|e| e.index)
        .collect()
}
fn one(s: &str) -> Properties {
    Stylesheet::parse(s)
        .compute(&[Element::new("p")], 800.)
        .unwrap()
        .elements
        .remove(0)
        .properties
}

#[test]
fn structural_and_relative_selectors() {
    for (sel, expected) in [
        ("p + p", vec![4, 5]),
        ("h2 ~ p:last-child", vec![5]),
        ("article:has(> h2 + p.lead)", vec![1]),
        ("main:has(> article > p)", vec![0]),
        ("main:has(> p)", vec![]),
        ("p:has(~ .end)", vec![3, 4]),
        (".card:has(+ article a[href])", vec![1]),
        ("article:not(:has(p))", vec![6]),
        (":is(h2,p):not(.lead)", vec![2, 5]),
        ("article > :where(p, h2):nth-child(even)", vec![3, 5]),
        ("p:nth-last-child(2)", vec![4]),
        ("p:first-of-type", vec![3]),
        ("p:nth-child(2 of .lead)", vec![4]),
        ("p:nth-child(-n+2 of p)", vec![3, 4]),
        ("p:nth-last-of-type(odd)", vec![3, 5]),
        (":only-child", vec![0, 7]),
        ("p:empty", vec![3, 4]),
        ("p:not(:empty)", vec![5]),
        ("article:focus-within", vec![1]),
        (":hover", vec![0, 1, 4]),
        (":focus-visible", vec![4]),
        ("p:lang(en)", vec![3, 4, 5]),
        (
            "[data-file^=int i][data-file$='.html' i][data-file*=ro]",
            vec![3],
        ),
        ("[class~=lead][class~=next]", vec![4]),
        ("[lang|='en']", vec![0]),
        (r"#p\:1", vec![3]),
        (r".\6c ead", vec![3, 4]),
        ("p/**/.lead", vec![3, 4]),
    ] {
        assert_eq!(hits(sel), expected, "{sel}")
    }
}
#[test]
fn functional_specificity() {
    for (s, expected) in [
        (":where(#page, .a)", [0, 0, 0]),
        ("article:has(> #p)", [1, 0, 1]),
        (":is(p,#p):not(.a)", [1, 1, 0]),
        ("li:nth-child(3 of #x,.other)", [1, 1, 1]),
        ("p:first-child::before", [0, 1, 2]),
        ("a:has(+ p, ~ div.active)", [0, 1, 2]),
    ] {
        let css = Stylesheet::parse(&format!("{s}{{color:red}}"));
        assert_eq!(css.rules[0].selectors[0].specificity, expected, "{s}");
    }
}
#[test]
fn nesting_and_pseudo_elements() {
    let r = compute(
        r#".card{color:navy; & > .lead{color:red; & + p{font-weight:bold}} h2::before{content:"!";color:green} @media (width >= 960px){&.top{padding:2rem}}}"#,
        Environment::default(),
    );
    assert_eq!(r.elements[2].pseudo_elements["before"]["content"], "\"!\"");
    assert_eq!(r.elements[2].properties["color"], "#000080");
    assert_eq!(r.elements[2].pseudo_elements["before"]["color"], "#008000");
    assert_eq!(r.elements[4].properties["font-weight"], "700");
    assert_eq!(r.elements[3].properties["color"], "#ff0000");
    assert_eq!(r.elements[1].properties["padding-left"], "32px");
}
#[test]
fn cascade_layers_reverse_for_important() {
    let s = "@layer reset,theme;@layer theme{p{color:blue!important;width:50px}}@layer reset{p{color:red!important;width:20px}}p{color:lime!important}";
    let v = one(s);
    assert_eq!(v["color"], "#ff0000");
    assert_eq!(v["width"], "50px");
    assert_eq!(
        one("@layer a{p{color:red}}@layer b{p{color:blue;color:revert-layer}}")["color"],
        "#ff0000"
    );
    assert_eq!(one("@layer a{p{width:5px}}p{width:20px}")["width"], "20px");
    assert_eq!(
        one("p{color:blue;width:50px;all:initial;color:red}")["width"],
        "auto"
    );
}
#[test]
fn custom_properties_are_resolved_before_inheritance() {
    let s = ":root{--Unit:8px;--unit:3px;--double:calc(var(--Unit) * 2);--fg:green}article{--Unit:20px}p{padding:var(--double) var(--unit);margin:var(--missing, var(--Unit));color:var(--fg)}";
    let r = compute(s, Environment::default());
    let p = &r.elements[3].properties;
    assert_eq!(p["padding-top"], "16px");
    assert_eq!(p["padding-left"], "3px");
    assert_eq!(p["margin-left"], "20px");
    assert_eq!(p["color"], "#008000");
}
#[test]
fn variable_cycles_missing_references_and_important() {
    let p = one(
        "p{--a:var(--b);--b:var(--a,2px);--s:8px!important;--s:4px;width:var(--a,12px);margin:var(--s);color:red;color:var(--none);padding:2px;padding:var(--bad)}",
    );
    assert_eq!(p["width"], "12px");
    assert_eq!(p["margin-top"], "8px");
    assert_eq!(p["color"], "#000000");
    assert_eq!(p["padding-right"], "0px");
    assert!(!p.contains_key("--a"));
    assert_eq!(one("p{--n:20;width:var(--n)px}")["width"], "auto");
}
#[test]
fn length_and_math() {
    let env = Environment {
        width: 1000.,
        height: 600.,
        ..Default::default()
    };
    let r = compute(
        ":root{font-size:20px}p{font-size:clamp(14px,2vw,26px);height:min(50vh, 24rem);width:calc(70vw - 2rem);margin:1in 72pt 2.54cm 25.4mm;padding:max(1em, 3vmin) 10dvh}",
        env,
    );
    let p = &r.elements[3].properties;
    assert_eq!(p["font-size"], "20px");
    assert_eq!(p["height"], "300px");
    assert_eq!(p["width"], "660px");
    assert_eq!(p["padding-left"], "60px");
    assert_eq!(p["padding-top"], "20px");
    for k in ["top", "left", "right", "bottom"] {
        assert_eq!(p[&format!("margin-{k}")], "96px")
    }
    assert_eq!(
        one("p{width:calc(100% - 2rem)}")["width"],
        "calc(100% - 32px)"
    );
}
#[test]
fn feature_queries_media_and_containers() {
    let s = "@supports (display:grid) and selector(.card:has(>p)){.card{display:grid}}@media screen and (40em <= width < 1000px) and (prefers-color-scheme:dark){p{color:white}}@media print, (prefers-reduced-motion:reduce){p{height:12px}} @container board (inline-size >= 600px){p{width:321px}}";
    let r = compute(
        s,
        Environment {
            width: 800.,
            dark: true,
            reduced_motion: true,
            ..Default::default()
        },
    );
    assert_eq!(r.elements[1].properties["display"], "grid");
    assert_eq!(r.elements[3].properties["color"], "#ffffff");
    assert_eq!(r.elements[3].properties["width"], "321px");
    assert_eq!(r.elements[3].properties["height"], "12px");
    assert_eq!(
        compute(s, Environment::default()).elements[3].properties["height"],
        "auto"
    );
}
#[test]
fn colors_flex_grid_and_borders() {
    let p = one(
        "p{color:hsl(240 100% 50%);background:color-mix(in srgb,red 50%,blue);border:2px solid currentColor;flex:1 0 30%;gap:1rem 2em;grid-template-columns:repeat(2,1fr);opacity:140%;position:sticky;top:0}",
    );
    assert_eq!(p["color"], "#0000ff");
    assert_eq!(p["background-color"], "#800080");
    assert_eq!(p["border-left-color"], "#0000ff");
    assert_eq!(p["border-bottom-width"], "2px");
    assert_eq!(p["flex-grow"], "1");
    assert_eq!(p["flex-basis"], "30%");
    assert_eq!(p["row-gap"], "16px");
    assert_eq!(p["column-gap"], "32px");
    assert_eq!(p["position"], "sticky");
    assert_eq!(p["top"], "0px");
    assert_eq!(p["opacity"], "1");
}
#[test]
fn disabled_fieldsets_and_input_types() {
    let els=elements_from_json(r#"[{"tag":"fieldset","attributes":{"disabled":""}},{"tag":"legend","parent":0},{"tag":"input","parent":1},{"tag":"input","parent":0,"attributes":{"type":"text","checked":""}},{"tag":"input","attributes":{"type":"checkbox","checked":""}}]"#).unwrap();
    let r = Stylesheet::parse("input:disabled{height:5px}input:checked{width:10px}")
        .compute(&els, 800.)
        .unwrap();
    assert_eq!(r.elements[2].properties["height"], "auto");
    assert_eq!(r.elements[3].properties["height"], "5px");
    assert_eq!(r.elements[3].properties["width"], "auto");
    assert_eq!(r.elements[4].properties["width"], "10px");
}
#[test]
fn retained_assets_and_bom() {
    let sheet = Stylesheet::parse(
        "@font-face{font-family:Demo;src:url(x.woff2)}@keyframes fade{0%{opacity:0}100%{opacity:1}}",
    );
    assert_eq!(sheet.at_rules.len(), 2);
    assert!(sheet.rules.is_empty());
    let css =
        Stylesheet::parse_bytes(b"@charset \"windows-1252\";.caf\xe9{color:red}", None).unwrap();
    assert_eq!(css.rules[0].selectors[0].text, ".café");
    let bytes: Vec<_> = "\u{feff}p{color:blue}"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(
        Stylesheet::parse_bytes(&bytes, Some("windows-1252"))
            .unwrap()
            .rules
            .len(),
        1
    );
}
#[test]
fn flat_dom_uses_child_order_and_keeps_template_content_inert() {
    let raw = r#"{"nodes":[{"type":"document","children":[2]},{"type":"element","name":"p"},{"type":"element","name":"article","children":[3,1]},{"type":"element","name":"h1","children":[4]},{"type":"text","data":"Hi"},{"type":"element","name":"i"}]}"#;
    let nodes = elements_from_json(raw).unwrap();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[1].text, "Hi");
    let result = Stylesheet::parse("article>h1+p{color:teal}")
        .compute(&nodes, 800.)
        .unwrap();
    assert_eq!(result.elements[2].properties["color"], "#008080");
    assert!(elements_from_json(r#"{"nodes":[{"type":"document","children":[0]}]}"#).is_err());
}
#[test]
fn bounded_input_and_recursion() {
    let text = format!(
        "p{{width:{}1px{}}}p{{color:blue}}",
        "calc(".repeat(1024),
        ")".repeat(1024)
    );
    assert_eq!(one(&text)["color"], "#0000ff");
    let text = format!(
        "{}p{}{{color:red}} p{{margin:10px}}",
        ":is(".repeat(200),
        ")".repeat(200)
    );
    assert_eq!(one(&text)["margin-left"], "10px");
}

#[test]
fn relational_specificity_beats_a_later_class() {
    let r = compute(
        ".card:has(> h2){padding:1rem}.card{padding:2rem}",
        Environment::default(),
    );
    assert_eq!(r.elements[1].properties["padding-left"], "16px");
    assert_eq!(r.elements[6].properties["padding-left"], "32px");
}
