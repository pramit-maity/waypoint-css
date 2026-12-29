use browser_css::{Element, Environment, SelectorMode, Stylesheet, elements_from_json};
use std::{collections::BTreeMap, process::Command};

fn matched(css: &str, tree: &str, mode: SelectorMode) -> Vec<usize> {
    Stylesheet::parse_with_mode(css, mode)
        .compute(&elements_from_json(tree).unwrap(), 960.)
        .unwrap()
        .elements
        .into_iter()
        .filter(|e| e.properties["width"] == "12px")
        .map(|e| e.index)
        .collect()
}
#[test]
fn compatible_mode_keeps_differences_local_to_one_sheet() {
    let tree = r#"[{"tag":"main"},{"tag":"a","parent":0,"attributes":{"href":"next","rel":"Help"}},{"tag":"link","parent":0,"attributes":{"href":"theme"}}]"#;
    let rule = ":enabled{width:12px}";
    assert_eq!(matched(rule, tree, SelectorMode::CssSelect2), vec![1, 2]);
    assert!(matched(rule, tree, SelectorMode::Web).is_empty());
    assert_eq!(
        matched("a[rel=help]{width:12px}", tree, SelectorMode::Web),
        vec![1]
    );
    assert!(matched("a[rel=help]{width:12px}", tree, SelectorMode::CssSelect2).is_empty());
    assert_eq!(
        matched("a[rel=help i]{width:12px}", tree, SelectorMode::CssSelect2),
        vec![1]
    );
    assert!(matched(":local-link{width:12px}", tree, SelectorMode::Web).is_empty());
}
#[test]
fn filtered_type_counting_on_interleaved_siblings() {
    let tree = r#"[{"tag":"div"},{"tag":"p","parent":0,"attributes":{"class":"a"}},{"tag":"b","parent":0,"attributes":{"class":"a"}},{"tag":"p","parent":0},{"tag":"p","parent":0,"attributes":{"class":"a"}}]"#;
    let css = ":nth-of-type(2 of .a):nth-last-of-type(1 of .a){width:12px}";
    assert_eq!(matched(css, tree, SelectorMode::CssSelect2), vec![4]);
    assert!(matched(css, tree, SelectorMode::Web).is_empty());
}
#[test]
fn nested_scope_proximity_and_limits() {
    let data = include_str!("../examples/scope.json");
    let sheet = Stylesheet::parse(include_str!("../examples/scope.css"));
    let r = sheet
        .compute(&elements_from_json(data).unwrap(), 1280.)
        .unwrap();
    assert!(r.warnings.is_empty());
    assert_eq!(r.elements[1].properties["padding-right"], "30px");
    assert_eq!(r.elements[1].properties["border-right-color"], "#663399");
    assert_eq!(r.elements[2].properties["font-size"], "24px");
    assert_eq!(r.elements[4].properties["font-size"], "16px");
    assert_eq!(
        matched(
            "@scope (.feed){@scope (article){h2{width:12px}}h2{width:8px}} h2{width:4px}",
            data,
            SelectorMode::Web
        ),
        vec![2]
    );
    assert_eq!(
        matched(
            "@scope (.feed){h2{width:12px}}aside h2{width:3px}",
            data,
            SelectorMode::Web
        ),
        vec![2]
    );
}
#[test]
fn incorrect_registration_and_typed_fallback() {
    let css = r#"@property --x{syntax:"<length>";inherits:false;initial-value:red}
    @property --n{syntax:"<integer>";inherits:false;initial-value:3}
    p{--n:1.2;width:var(--x,42px);padding:calc(var(--n) * 1px)}"#;
    let r = Stylesheet::parse(css)
        .compute(&[Element::new("p")], 1024.)
        .unwrap();
    assert_eq!(r.warnings.len(), 1);
    assert_eq!(r.elements[0].properties["width"], "42px");
    assert_eq!(r.elements[0].properties["padding-left"], "3px");
}
#[test]
fn read_numeric_control_and_radio_state() {
    let tree = r#"[{"tag":"form"},{"tag":"input","parent":0,"attributes":{"type":"number","min":"0","value":"-1"}},{"tag":"input","parent":0,"attributes":{"name":"q","type":"radio"}},{"tag":"input","parent":0,"attributes":{"name":"q","type":"radio","checked":""}},{"tag":"button","parent":0}]"#;
    for (selector, indices) in [
        (":invalid", vec![0, 1]),
        (":out-of-range", vec![1]),
        (":indeterminate", vec![]),
        (":checked", vec![3]),
        (":default", vec![3, 4]),
    ] {
        assert_eq!(
            matched(
                &format!("{selector}{{width:12px}}"),
                tree,
                SelectorMode::Web
            ),
            indices,
            "{selector}"
        )
    }
}
#[test]
fn opt_in_mozilla_rule_and_invalid_width() {
    let s = Stylesheet::parse(
        "input{max-width:100px;max-width:auto}@-moz-document url-prefix(){input{padding:12px}}",
    );
    assert_eq!(s.warnings.len(), 1);
    for (flag, pad) in [(false, "0px"), (true, "12px")] {
        let r = s
            .compute_with(
                &[Element::new("input")],
                Environment {
                    moz_document: flag,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(r.elements[0].properties["padding-top"], pad);
        assert_eq!(r.elements[0].properties["max-width"], "100px");
    }
}
#[test]
fn import_controlled_by_caller_and_bounded() {
    let sources = BTreeMap::from([
        ("a".into(), "@import 'b';p{color:green}".into()),
        ("b".into(), "@import 'a';p{padding:40px}".into()),
    ]);
    let s = Stylesheet::parse_with_imports(
        "@import url(a);@import 'missing';p{width:3px}@import 'b';",
        SelectorMode::Web,
        &sources,
    );
    assert_eq!(s.warnings.len(), 3);
    assert!(s.warnings[0].contains("Cyclic"));
    assert_eq!(s.rules.len(), 3);
    let r = s.compute(&[Element::new("p")], 800.).unwrap();
    assert_eq!(r.elements[0].properties["padding-left"], "40px");
    assert_eq!(r.elements[0].properties["color"], "#008000");
}
#[test]
fn cli_import_layers_and_conditional_rules() {
    for (width, pad) in [("799", "6px"), ("800", "24px")] {
        let output = Command::new(env!("CARGO_BIN_EXE_cssstyle"))
            .args([
                "--file",
                "examples/imports.css",
                "--imports",
                "examples/imports.json",
                "--element",
                "p",
                "--width",
                width,
                "--json",
                "--selector-mode",
                "chromium",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(data["warnings"], serde_json::json!([]));
        assert_eq!(data["elements"][0]["properties"]["padding-right"], pad);
    }
}
#[test]
fn malformed_cli_profiles_and_missing_imports_fail_cleanly() {
    for extra in [
        ["--selector-mode", "typo"],
        ["--imports", "missing.json"],
        ["--selector-mode", ""],
    ] {
        let p = Command::new(env!("CARGO_BIN_EXE_cssstyle"))
            .args(["--file", "examples/demo.css"])
            .args(extra)
            .output()
            .unwrap();
        assert_eq!(p.status.code(), Some(1));
        assert!(p.stdout.is_empty());
    }
}

#[test]
fn pseudo_element_before_a_functional_state() {
    let nodes =
        elements_from_json(r#"[{"tag":"input","attributes":{"type":"file"},"states":["hover"]}]"#)
            .unwrap();
    let css = "input::file-selector-button:is(:hover,:active,:focus){color:green}input::file-selector-button:where(:hover){width:12px}input::file-selector-button:hover{padding:6px}";
    let r = Stylesheet::parse(css).compute(&nodes, 800.).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let pseudo = &r.elements[0].pseudo_elements;
    assert_eq!(pseudo.len(), 1);
    assert_eq!(pseudo["file-selector-button"]["color"], "#008000");
    assert_eq!(pseudo["file-selector-button"]["width"], "12px");
    assert_eq!(pseudo["file-selector-button"]["padding-left"], "6px");
}
