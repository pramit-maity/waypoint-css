use serde_json::Value;
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cssstyle"))
}

fn pipe(css: &str, args: &[&str]) -> Output {
    let mut child = command()
        .arg("-")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(css.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn parse_json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn piping_css_yields_parsed_rules() {
    let result = parse_json(pipe("\u{feff}p.note{color:blue!important}", &["--json"]));
    assert_eq!(
        result["rules"][0]["selectors"][0]["specificity"],
        serde_json::json!([0, 1, 1])
    );
    assert_eq!(result["rules"][0]["declarations"][0]["important"], true);
}

#[test]
fn one_element_shortcut() {
    let result = parse_json(pipe(
        "p{color:#12f; padding: 2em;}",
        &["--element", "p", "--json"],
    ));
    assert_eq!(result["elements"][0]["properties"]["color"], "#1122ff");
    assert_eq!(result["elements"][0]["properties"]["padding-top"], "32px");
}

#[test]
fn demo_changes_at_breakpoint() {
    for (width, heading, padding) in [("480", "24px", "12px"), ("1280", "32px", "32px")] {
        let result = parse_json(
            command()
                .args([
                    "--file",
                    "examples/demo.css",
                    "--elements",
                    "examples/elements.json",
                    "--width",
                    width,
                    "--json",
                ])
                .output()
                .unwrap(),
        );
        assert_eq!(result["warnings"], serde_json::json!([]));
        let styles = &result["elements"];
        assert_eq!(styles[2]["properties"]["font-size"], heading);
        assert_eq!(styles[1]["properties"]["padding-left"], padding);
        assert_eq!(styles[3]["properties"]["color"], "#7c3aed");
        assert_eq!(styles[4]["properties"]["color"], "#0369a1");
    }
}

#[test]
fn errors_are_separate_from_valid_output() {
    let result = parse_json(pipe(
        "@import 'some.css'; p {bad: x; color: red}",
        &["--element", "p", "--json"],
    ));
    assert_eq!(result["warnings"].as_array().unwrap().len(), 2);
    assert_eq!(result["elements"][0]["properties"]["color"], "#ff0000");
}

#[test]
fn rejects_missing_sources_files_and_bad_options() {
    for args in [
        vec!["--file"],
        vec!["https://example.com"],
        vec!["--file", "missing.css"],
        vec!["--element", "p"],
        vec!["-", "--width", "10"],
        vec!["-", "--element", "p", "--width", "NaN"],
        vec!["-", "--element", "p", "--elements", "file.json"],
        vec!["-", "--file", "p.css"],
    ] {
        let output = command().args(&args).output().unwrap();
        assert!(!output.status.success(), "{args:?}");
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn quoted_font_names_and_invalid_fallbacks() {
    let result = parse_json(pipe(
        r#"p {font-family:"A;B (UI)", Arial, sans-serif; font-family:Arial,;}"#,
        &["--element", "p", "--json"],
    ));
    assert_eq!(
        result["elements"][0]["properties"]["font-family"],
        r#""A;B (UI)", Arial, sans-serif"#
    );
    assert_eq!(result["warnings"].as_array().unwrap().len(), 1);
}

#[test]
fn summary_encoding_and_media_switches() {
    let v = parse_json(pipe(
        "@layer a{p{color:red}}@font-face{font-family:Demo;src:url(x)}",
        &["--summary", "--json"],
    ));
    assert_eq!(v["rules"], 1);
    assert_eq!(v["layers"], 1);
    assert_eq!(v["retained_at_rules"], 1);
    let v = parse_json(pipe(
        "@media print and (orientation:portrait) and (resolution >= 2dppx){p{color:red}} @media (prefers-reduced-motion:reduce){p{width:20px}}",
        &[
            "--element",
            "p",
            "--width",
            "500",
            "--height",
            "800",
            "--print",
            "--dpr",
            "2",
            "--reduced-motion",
            "--encoding",
            "utf-8",
            "--json",
        ],
    ));
    assert_eq!(v["elements"][0]["properties"]["color"], "#ff0000");
    assert_eq!(v["elements"][0]["properties"]["width"], "20px");
    for args in [
        &["--element", "p", "--height", "-10"][..],
        &["--element", "p", "--dpr", "0"],
        &["--dark"],
        &["--summary", "--element", "p"],
        &["--encoding", "bogus"],
    ] {
        // Option validation can exit before reading stdin. Give it EOF directly.
        let output = command().arg("-").args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).starts_with("cssstyle: "),
            "{args:?}"
        );
    }
}
#[test]
fn sample_card_changes_with_viewport_and_scheme() {
    for (width, dark, size, pad, color) in [
        ("480", false, "20px", "16px", "#1469b8"),
        ("1280", true, "36px", "32px", "#70c6ff"),
    ] {
        let mut run = command();
        run.args([
            "--file",
            "examples/modern.css",
            "--elements",
            "examples/cards.json",
            "--width",
            width,
            "--json",
        ]);
        if dark {
            run.arg("--dark");
        }
        let v = parse_json(run.output().unwrap());
        assert_eq!(v["warnings"], serde_json::json!([]));
        let elements = &v["elements"];
        assert_eq!(elements[1]["properties"]["padding-left"], pad);
        assert_eq!(elements[2]["properties"]["font-size"], size);
        assert_eq!(elements[2]["properties"]["color"], color);
        assert_eq!(elements[3]["properties"]["max-width"], "480px");
        assert_eq!(
            elements[3]["pseudo_elements"]["before"]["font-weight"],
            "700"
        );
    }
}
