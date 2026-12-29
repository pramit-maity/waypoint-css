//! Frozen independent expectations. No browser or Python required to rerun.
use browser_css::{Element, SelectorMode, Stylesheet};
use serde::Deserialize;
#[derive(Deserialize)]
struct Suite {
    file: String,
    nodes: Vec<Element>,
    selectors: Vec<String>,
    expected: Vec<(bool, Vec<usize>)>,
    reference: Vec<Option<Vec<usize>>>,
}
fn fixtures() -> Vec<Suite> {
    serde_json::from_str(include_str!("data/selectors.json")).unwrap()
}
fn check(set: &Suite, s: &str, mode: SelectorMode) -> (bool, Vec<usize>) {
    let sheet = Stylesheet::parse_with_mode(&format!("{s}{{outline-offset:17px!important}}"), mode);
    let valid = !sheet.rules.is_empty();
    let results = sheet.compute(&set.nodes, 1280.).unwrap();
    let hits = results
        .elements
        .iter()
        .filter(|e| {
            e.properties
                .get("outline-offset")
                .is_some_and(|v| v == "17px")
        })
        .map(|e| e.index)
        .collect();
    (valid, hits)
}
#[test]
fn chromium_selectors_and_rejections() {
    let mut count = (0, 0);
    for set in fixtures() {
        assert_eq!(set.selectors.len(), set.expected.len());
        for (s, expected) in set.selectors.iter().zip(&set.expected) {
            assert_eq!(
                &check(&set, s, SelectorMode::Chromium),
                expected,
                "{} {s}",
                set.file
            );
            if expected.0 {
                count.0 += 1
            } else {
                count.1 += 1
            }
        }
    }
    assert_eq!(count, (428, 12));
}
#[test]
fn default_matches_all_accepted_browser_selectors() {
    let mut count = 0;
    for set in fixtures() {
        for (s, expected) in set.selectors.iter().zip(&set.expected) {
            if expected.0 {
                assert_eq!(
                    &check(&set, s, SelectorMode::Web),
                    expected,
                    "{} {s}",
                    set.file
                );
                count += 1;
            }
        }
    }
    assert_eq!(count, 428)
}
#[test]
fn static_library_matches_including_previous_disagreements() {
    let mut count = (0, 0);
    for set in fixtures() {
        assert_eq!(set.selectors.len(), set.reference.len());
        for (s, expected) in set.selectors.iter().zip(&set.reference) {
            if let Some(indices) = expected {
                assert_eq!(
                    &check(&set, s, SelectorMode::CssSelect2).1,
                    indices,
                    "{} {s}",
                    set.file
                );
                count.0 += 1;
            } else {
                count.1 += 1
            }
        }
    }
    assert_eq!(count, (436, 4));
}

#[derive(Deserialize)]
struct StyleCase {
    css: String,
    elements: Vec<Element>,
    expected: browser_css::Properties,
}
#[test]
fn chromium_computed_styles() {
    let cases: Vec<StyleCase> = serde_json::from_str(include_str!("data/styles.json")).unwrap();
    assert_eq!(cases.len(), 28);
    let mut count = 0;
    for case in cases {
        let result = Stylesheet::parse(&case.css)
            .compute(&case.elements, 1280.)
            .unwrap();
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        let map = &result.elements.last().unwrap().properties;
        for (key, v) in case.expected {
            assert_eq!(map.get(&key), Some(&v), "{} {key}", case.css);
            count += 1
        }
    }
    assert_eq!(count, 288);
}

#[test]
fn chromium_controls_and_functional_selectors() {
    #[derive(Deserialize)]
    struct Extra {
        selectors: Vec<String>,
        nodes: Vec<Element>,
        expected: Vec<(bool, Vec<usize>)>,
    }
    let data: Extra = serde_json::from_str(include_str!("data/controls.json")).unwrap();
    let set = Suite {
        file: "controls".into(),
        nodes: data.nodes,
        selectors: data.selectors,
        expected: data.expected,
        reference: Vec::new(),
    };
    assert_eq!(set.selectors.len(), 44);
    assert_eq!(set.expected.len(), 44);
    for (s, expected) in set.selectors.iter().zip(&set.expected) {
        assert_eq!(&check(&set, s, SelectorMode::Chromium), expected, "{s}");
    }
}
