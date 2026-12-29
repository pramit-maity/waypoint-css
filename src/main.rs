#![forbid(unsafe_code)]
use browser_css::{
    Element, Environment, SelectorMode, StyleResult, Stylesheet, elements_from_json,
};
use std::{
    env,
    error::Error,
    fs::File,
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP: &str = "\
cssstyle — inspect CSS and compute styles offline

  cssstyle --file examples/demo.css
  cssstyle --file examples/demo.css --elements examples/elements.json --width 480
  cssstyle - --element p --json

Choose --file PATH or - to read CSS from standard input.
Use --element TAG for one element or --elements PATH for a list in JSON.
--elements also accepts a JSON document exported by domparse.
--width and --height set CSS pixels (defaults 1280 and 720).
--dark, --print, --reduced-motion and --dpr NUMBER configure media queries.
--encoding LABEL supplies a CSS character encoding.
--summary reports parsed rule and declaration counts only.
--imports PATH reads a JSON object mapping import specifiers to CSS source strings.
--selector-mode web|chromium|cssselect2 chooses selector behavior (default web).
--moz-document applies legacy @-moz-document url-prefix() rules.
--json writes the parsed rules or computed styles as JSON.";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

enum Source {
    File(PathBuf),
    Stdin,
}
enum Target {
    File(PathBuf),
    Tag(String),
}

struct Args {
    source: Source,
    mode: SelectorMode,
    target: Option<Target>,
    imports: Option<PathBuf>,
    viewport: Environment,
    summary: bool,
    encoding: Option<String>,
    json: bool,
}

fn options() -> Result<Option<Args>> {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_none() {
        return Ok(None);
    }
    let mut source = None;
    let mut mode = SelectorMode::Web;
    let mut target = None;
    let mut imports = None;
    let mut viewport = Environment::default();
    let mut configured = false;
    let mut encoding = None;
    let mut summary = false;
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.to_str().ok_or("invalid argument")? {
            "--help" | "-h" => return Ok(None),
            "--json" => json = true,
            "--imports" if imports.is_none() => {
                imports = Some(args.next().ok_or("missing import map")?.into())
            }
            "--file" | "-" => {
                if source.is_some() {
                    return Err("choose a single CSS source".into());
                }
                source = Some(if arg == "-" {
                    Source::Stdin
                } else {
                    Source::File(args.next().ok_or("missing stylesheet path")?.into())
                });
            }
            "--elements" | "--element" => {
                if target.is_some() {
                    return Err("choose one element input".into());
                }
                let value = args.next().ok_or("missing element argument")?;
                target = Some(if arg == "--elements" {
                    Target::File(value.into())
                } else {
                    let tag = value.into_string().map_err(|_| "invalid element tag")?;
                    if !tag.starts_with(|c: char| c.is_alphabetic())
                        || !tag
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                    {
                        return Err("use a tag name such as p or div with --element".into());
                    }
                    Target::Tag(tag)
                });
            }
            "--width" | "--height" | "--dpr" => {
                let n = args
                    .next()
                    .ok_or("missing viewport value")?
                    .to_str()
                    .ok_or("invalid viewport value")?
                    .parse::<f64>()?;
                configured = true;
                if arg == "--width" {
                    viewport.width = n
                } else if arg == "--height" {
                    viewport.height = n
                } else {
                    viewport.resolution = n
                }
            }
            "--encoding" if encoding.is_none() => {
                encoding = Some(
                    args.next()
                        .ok_or("missing encoding label")?
                        .into_string()
                        .map_err(|_| "invalid label")?,
                )
            }
            "--selector-mode" => {
                mode = match args.next().and_then(|s| s.into_string().ok()).as_deref() {
                    Some("web") => SelectorMode::Web,
                    Some("cssselect2") => SelectorMode::CssSelect2,
                    Some("chromium") => SelectorMode::Chromium,
                    _ => return Err("choose web, chromium or cssselect2".into()),
                }
            }
            "--summary" => summary = true,
            "--moz-document" => {
                configured = true;
                viewport.moz_document = true
            }
            "--print" => {
                configured = true;
                viewport.print = true
            }
            "--dark" => {
                configured = true;
                viewport.dark = true
            }
            "--reduced-motion" => {
                configured = true;
                viewport.reduced_motion = true
            }
            _ => return Err("unknown argument, use --help".into()),
        }
    }
    if summary && target.is_some() {
        return Err("--summary is for stylesheet inspection only".into());
    }
    if configured && target.is_none() {
        return Err("viewport options need element input".into());
    }
    Ok(Some(Args {
        imports,
        mode,
        source: source.ok_or("choose --file PATH or - for standard input")?,
        target,
        viewport,
        encoding,
        summary,
        json,
    }))
}

fn read(reader: impl Read) -> Result<Vec<u8>> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut data = vec![];
    reader.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err("input exceeds 16 MiB".into());
    }
    Ok(data)
}
fn file(path: &Path) -> Result<Vec<u8>> {
    read(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?)
}
fn json_file(path: &Path) -> Result<String> {
    let data = file(path)?;
    let (enc, n) = encoding_rs::Encoding::for_bom(&data).unwrap_or((encoding_rs::UTF_8, 0));
    let (value, errors) = enc.decode_without_bom_handling(&data[n..]);
    if errors {
        return Err("invalid JSON encoding".into());
    }
    Ok(value.into_owned())
}
fn safe(s: &str) -> String {
    s.replace(char::is_control, " ")
}

fn warnings(messages: &[String]) {
    for message in messages.iter().take(20) {
        eprintln!("warning: {}", safe(message));
    }
    if messages.len() > 20 {
        eprintln!("{} additional warnings", messages.len() - 20);
    }
}

fn show_rules(out: &mut impl Write, sheet: &Stylesheet) -> io::Result<()> {
    writeln!(out, "Rules: {}", sheet.rules.len())?;
    for at in &sheet.at_rules {
        writeln!(out, "@{} {} (retained)", safe(&at.name), safe(&at.prelude))?;
    }
    for rule in &sheet.rules {
        if let Some(layer) = &rule.layer {
            writeln!(out, "@layer {}", safe(layer))?;
        }
        for cond in &rule.conditions {
            writeln!(out, "@{}", safe(cond))?;
        }
        let selectors = rule
            .selectors
            .iter()
            .map(|s| safe(&s.text))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(out, "{selectors} {{")?;
        for d in &rule.declarations {
            let priority = if d.important { " !important" } else { "" };
            let note = if d.supported() { "" } else { " /* ignored */" };
            writeln!(
                out,
                "  {}: {}{priority};{note}",
                safe(&d.name),
                safe(&d.value)
            )?;
        }
        writeln!(out, "}}")?;
    }
    warnings(&sheet.warnings);
    Ok(())
}

fn show_styles(out: &mut impl Write, result: &StyleResult) -> io::Result<()> {
    for element in &result.elements {
        writeln!(out, "[{}] <{}>", element.index, safe(&element.tag))?;
        for (key, value) in &element.properties {
            writeln!(out, "  {}: {}", safe(key), safe(value))?;
        }
        for (name, properties) in &element.pseudo_elements {
            writeln!(out, "  ::{}", safe(name))?;
            for (k, v) in properties {
                writeln!(out, "    {}: {}", safe(k), safe(v))?;
            }
        }
    }
    warnings(&result.warnings);
    Ok(())
}

fn run() -> Result<()> {
    let Some(args) = options()? else {
        println!("{HELP}");
        return Ok(());
    };
    let css = match args.source {
        Source::File(path) => file(&path)?,
        Source::Stdin => read(io::stdin().lock())?,
    };
    let sources = if let Some(path) = args.imports {
        serde_json::from_str(&json_file(&path)?)?
    } else {
        std::collections::BTreeMap::new()
    };
    let sheet =
        Stylesheet::parse_bytes_with_imports(&css, args.encoding.as_deref(), args.mode, &sources)?;
    let mut out = BufWriter::new(io::stdout().lock());
    if args.summary {
        let declarations = sheet.rules.iter().flat_map(|r| r.declarations.iter());
        let stats = serde_json::json!({
            "rules":sheet.rules.len(),"selectors":sheet.rules.iter().map(|r|r.selectors.len()).sum::<usize>(),
            "declarations":declarations.clone().count(),"ignored_declarations":declarations.filter(|v|!v.supported()).count(),
            "retained_at_rules":sheet.at_rules.len(),"layers":sheet.layers.len(),"warnings":sheet.warnings.len()
        });
        if args.json {
            serde_json::to_writer(&mut out, &stats)?;
            writeln!(out)?;
        } else {
            for (k, v) in stats.as_object().unwrap() {
                writeln!(out, "{k:<24} {v}")?
            }
            warnings(&sheet.warnings)
        }
    } else if let Some(target) = args.target {
        let nodes: Vec<Element> = match target {
            Target::Tag(name) => vec![Element::new(name)],
            Target::File(path) => elements_from_json(&json_file(&path)?)?,
        };
        if nodes.len() > 20_000 {
            return Err("too many elements, limit is 20000".into());
        }
        let result = sheet.compute_with(&nodes, args.viewport)?;
        if args.json {
            serde_json::to_writer(&mut out, &result)?;
            writeln!(out)?;
        } else {
            show_styles(&mut out, &result)?;
        }
    } else if args.json {
        serde_json::to_writer(&mut out, &sheet)?;
        writeln!(out)?;
    } else {
        show_rules(&mut out, &sheet)?;
    }
    out.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("cssstyle: {err}");
            ExitCode::FAILURE
        }
    }
}
