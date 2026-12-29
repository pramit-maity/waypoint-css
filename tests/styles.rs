use browser_css::{Element, Properties, Stylesheet};

fn node(tag: &str, parent: Option<usize>, attrs: &[(&str, &str)]) -> Element {
    let mut el = Element::new(tag);
    el.parent = parent;
    for &(key, value) in attrs {
        el.attributes.insert(key.into(), value.into());
    }
    el
}

fn single(css: &str) -> Properties {
    let result = Stylesheet::parse(css)
        .compute(
            &[node("p", None, &[("id", "news"), ("class", "lead extra")])],
            800.0,
        )
        .unwrap();
    result.elements.into_iter().next().unwrap().properties
}

#[test]
fn parses_groups_and_specificity() {
    let sheet = Stylesheet::parse("div#main p.lead[data-kind]:first-child, .note { color: green }");
    let rule = &sheet.rules[0];
    assert_eq!(rule.selectors[0].specificity, [1, 3, 2]);
    assert_eq!(rule.selectors[1].specificity, [0, 1, 0]);
}

#[test]
fn semicolons_braces_and_comments_inside_quotes_are_preserved() {
    let sheet =
        Stylesheet::parse(r#"/* hi */ p{ font-family: "A;}/*keep*/!", serif; color: /*ok*/red }"#);
    assert!(sheet.warnings.is_empty());
    assert_eq!(
        sheet.rules[0].declarations[0].value,
        r#""A;}/*keep*/!", serif"#
    );
    assert_eq!(sheet.rules[0].declarations[1].value, "red");
}

#[test]
fn escaped_quotes_do_not_end_a_string() {
    let sheet = Stylesheet::parse(r#"p{font-family:"hi\";there";color:blue}"#);
    assert_eq!(sheet.rules[0].declarations.len(), 2);
}

#[test]
fn id_class_and_tag_order() {
    let p = single("#news{color:red} p.lead.extra{color:blue} p{color:green} *{color:gold}");
    assert_eq!(p["color"], "#ff0000");
}

#[test]
fn only_the_matching_member_of_a_group_contributes_specificity() {
    let p = single(".lead {color:blue} #other, p{color:red}");
    assert_eq!(p["color"], "#0000ff");
}

#[test]
fn ties_use_last_source_declaration() {
    let p = single(".lead{color:blue} .extra{color:red; color:teal}");
    assert_eq!(p["color"], "#008080");
}

#[test]
fn importance_beats_specificity() {
    let p = single("p {color: orange ! IMPORTANT} #news {color:green}");
    assert_eq!(p["color"], "#ffa500");
}

#[test]
fn important_and_normal_inline_styles() {
    let el = node(
        "p",
        None,
        &[
            ("id", "a"),
            ("style", "color:red; padding:2em !important; width: 12px"),
        ],
    );
    let styles = Stylesheet::parse("#a{color:blue!important; padding:6px!important; width: 4px}")
        .compute(&[el], 900.0)
        .unwrap();
    let p = &styles.elements[0].properties;
    assert_eq!(p["color"], "#0000ff");
    assert_eq!(p["padding-top"], "32px");
    assert_eq!(p["width"], "12px");
}

#[test]
fn selector_combinators_and_attribute_values() {
    let els = [
        Element::new("article"),
        node("div", Some(0), &[]),
        node(
            "P",
            Some(1),
            &[("class", "other lead"), ("data-title", "a,b]c")],
        ),
    ];
    let css = r#"article p.lead{color:green} article > p{color:red} div > p[data-title="a,b]c"] {display:block}"#;
    let result = Stylesheet::parse(css).compute(&els, 700.0).unwrap();
    assert!(result.warnings.is_empty());
    assert_eq!(result.elements[2].properties["display"], "block");
    assert_eq!(result.elements[2].properties["color"], "#008000");
}

#[test]
fn nested_repeated_ancestors_do_not_hide_a_valid_match() {
    let els = [
        Element::new("article"),
        node("div", Some(0), &[]),
        node("div", Some(1), &[]),
        node("p", Some(2), &[]),
    ];
    let result = Stylesheet::parse("article > div p {color:blue}")
        .compute(&els, 1280.0)
        .unwrap();
    assert_eq!(result.elements[3].properties["color"], "#0000ff");
}

#[test]
fn child_pseudos_use_element_siblings() {
    let els = [
        Element::new("ul"),
        node("li", Some(0), &[]),
        node("b", Some(1), &[]),
        node("li", Some(0), &[]),
    ];
    let result = Stylesheet::parse("li:first-child {color:red} li:last-child{color:green}")
        .compute(&els, 800.0)
        .unwrap();
    assert_eq!(result.elements[1].properties["color"], "#ff0000");
    assert_eq!(result.elements[3].properties["color"], "#008000");
}

#[test]
fn unicode_classes_and_cases() {
    let el = node("P", None, &[("CLASS", "বাংলা"), ("id", "a")]);
    let result = Stylesheet::parse("p.বাংলা { color: RED } #A { color: blue }")
        .compute(&[el], 800.0)
        .unwrap();
    assert_eq!(result.elements[0].properties["color"], "#ff0000");
}

#[test]
fn inherit_initial_and_unset() {
    let nodes = [Element::new("main"), node("p", Some(0), &[])];
    let css = "main {color:green; padding: 3px; width:10px; font-size:20px; font-weight:bold} p{ color:unset; width:inherit; padding:unset; font-size:initial }";
    let result = Stylesheet::parse(css).compute(&nodes, 1280.0).unwrap();
    let p = &result.elements[1].properties;
    assert_eq!(p["color"], "#008000");
    assert_eq!(p["width"], "10px");
    assert_eq!(p["padding-left"], "0px");
    assert_eq!(p["font-size"], "16px");
    assert_eq!(p["font-weight"], "700");
}

#[test]
fn applies_relative_lengths_in_the_correct_order() {
    let els = [
        Element::new("main"),
        node("div", Some(0), &[]),
        node("p", Some(1), &[]),
    ];
    let css = ":root { font-size:1.25rem; padding:1rem } div{font-size: 150%} p {padding: .5em 2rem; font-size:2em; width:50%; height:10vw}";
    let r = Stylesheet::parse(css).compute(&els, 960.0).unwrap();
    assert_eq!(r.elements[0].properties["padding-top"], "20px");
    let p = &r.elements[2].properties;
    assert_eq!(p["font-size"], "60px");
    assert_eq!(p["padding-left"], "40px");
    assert_eq!(p["padding-top"], "30px");
    assert_eq!(p["width"], "50%");
    assert_eq!(p["height"], "96px");
}

#[test]
fn separate_roots_keep_their_own_rem_sizes() {
    let els = [
        Element::new("main"),
        Element::new("aside"),
        node("p", Some(0), &[]),
        node("p", Some(1), &[]),
    ];
    let r = Stylesheet::parse("main{font-size:20px} aside{font-size:12px} p{width:2rem}")
        .compute(&els, 320.0)
        .unwrap();
    assert_eq!(r.elements[2].properties["width"], "40px");
    assert_eq!(r.elements[3].properties["width"], "24px");
}

#[test]
fn resolves_all_shorthand_forms_in_side_order() {
    for (s, expected) in [
        ("1px", ["1px"; 4]),
        ("1px 2px", ["1px", "2px", "1px", "2px"]),
        ("1px 2px 3px", ["1px", "2px", "3px", "2px"]),
        ("1px 2px 3px 4px", ["1px", "2px", "3px", "4px"]),
    ] {
        let p = single(&format!("p{{margin:{s}}}"));
        for (side, expected) in ["top", "right", "bottom", "left"].iter().zip(expected) {
            assert_eq!(p[&format!("margin-{side}")], expected);
        }
    }
}

#[test]
fn shorthand_vs_important_longhand() {
    let p = single("p { margin-left:-10px!important; margin:auto 12px 2px; padding:2px -2px }");
    assert_eq!(p["margin-left"], "-10px");
    assert_eq!(p["margin-top"], "auto");
    assert_eq!(p["margin-bottom"], "2px");
    assert_eq!(p["padding-top"], "0px");
}

#[test]
fn invalid_values_cannot_override_good_values() {
    let p = single(
        "p{color:red;color:#ab; width:5px;width:-7px; font-size:12px;font-size:NaNpx; padding:2px;padding:initial 1px}",
    );
    assert_eq!(p["color"], "#ff0000");
    assert_eq!(p["width"], "5px");
    assert_eq!(p["font-size"], "12px");
    assert_eq!(p["padding-right"], "2px");
}

#[test]
fn css_colors_and_current_color() {
    for (input, expected) in [
        ("#0AF", "#00aaff"),
        ("#fb02", "#ffbb0022"),
        ("#ABC123", "#abc123"),
        ("rgba(255,0,0,0.5)", "#ff000080"),
        ("rgb(100% 50% 0% / 75%)", "#ff8000bf"),
        ("rgb(300, -80, 1)", "#ff0001"),
        ("transparent", "#00000000"),
    ] {
        let p = single(&format!("p{{background:currentColor;color:{input}}}"));
        assert_eq!(p["color"], expected);
        assert_eq!(p["background-color"], expected);
    }
}

#[test]
fn media_query_boundaries_and_nesting() {
    let css = "p{color:red}@media screen and (min-width: 400px){@media (max-width:600px){p{color:green}}}";
    let sheet = Stylesheet::parse(css);
    for (width, expected) in [
        (399.0, "#ff0000"),
        (400.0, "#008000"),
        (600.0, "#008000"),
        (601.0, "#ff0000"),
    ] {
        let result = sheet.compute(&[Element::new("p")], width).unwrap();
        assert_eq!(result.elements[0].properties["color"], expected);
    }
}

#[test]
fn supports_and_dynamic_selectors_are_evaluated_imports_remain_offline() {
    let css = "@import 'a.css'; @media print{p{color:red}} p, div:hover{color:blue} @supports (display:grid){p{color:gold}}p{display:block}";
    let sheet = Stylesheet::parse(css);
    assert_eq!(sheet.warnings.len(), 1);
    assert!(sheet.warnings[0].contains("import"));
    assert_eq!(single(css)["color"], "#ffd700");
    assert_eq!(single("p, div:hover{color:blue}")["color"], "#0000ff");
    assert_eq!(
        single(
            "@media print{p{color:red}} @supports (display:invalid){p{color:blue}} div:hover{color:gold}"
        )["color"],
        "#000000"
    );
    assert_eq!(single(css)["display"], "block");
}

#[test]
fn invalid_parent_and_viewport_are_rejected() {
    let sheet = Stylesheet::parse("");
    for parent in [0, 1, usize::MAX] {
        assert!(
            sheet
                .compute(&[node("p", Some(parent), &[])], 800.0)
                .is_err()
        );
    }
    assert!(sheet.compute(&[], f64::NAN).is_err());
    assert!(sheet.compute(&[], -1.0).is_err());
}

#[test]
fn recovers_from_simple_syntax_errors() {
    let css = "p { typo; color: red; invalid: fn(1;2); display:block; /* comment";
    let sheet = Stylesheet::parse(css);
    assert!(!sheet.warnings.is_empty());
    assert_eq!(single(css)["display"], "block");
    assert_eq!(single(css)["color"], "#ff0000");
}

#[test]
fn mixed_malformed_inputs_always_make_progress() {
    let tokens = [
        "p",
        ".foo",
        "[",
        "]",
        ">",
        "(",
        ")",
        ",",
        ":",
        "!important",
        "-",
        "",
        "α",
        "\0",
        "বাংলা",
        "#",
        "\"",
        "/*",
        "*/",
        "\\",
        ";",
        "{",
        "}",
        " ",
        "color",
        "red",
    ];
    let mut state = 132482u32;
    for _ in 0..1500 {
        let mut css = String::new();
        for _ in 0..48 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            css.push_str(tokens[state as usize % tokens.len()]);
        }
        assert_eq!(single(&css).len(), 19);
    }
}
