# Browser CSS 0.3.0

Component 3 is an offline Rust stylesheet parser and author-style engine. The ZIP includes the Windows x64 command-line program, reusable Rust library, tests and examples. No other browser component is needed to run it.

## Start in PowerShell

Extract the ZIP. Open the folder containing `cssstyle.exe` and run the following.

~~~powershell
.\cssstyle.exe --file .\examples\modern.css --elements .\examples\cards.json --width 480
.\cssstyle.exe --file .\examples\modern.css --elements .\examples\cards.json --width 1280 --dark
~~~

The example uses variables, nested rules, layers, `:has()`, media and container queries. These are the values to look for.

| Value | 480px light | 1280px dark |
| --- | --- | --- |
| Article padding | 16px | 32px |
| Heading font size | 20px | 36px |
| Heading color | `#1469b8` | `#70c6ff` |
| Paragraph max-width | 480px | 480px |

The paragraph uses the sample container's supplied width. Changing the viewport does not change that container measurement.

### Choose a selector mode

Leave the default `web` mode on for browser development. It includes language lists and explicit attribute case flags. The other modes reproduce specific comparison targets. The CLI and library implement all three in Rust.

| CLI setting | Rust API | Behavior |
|---|---|---|
| `--selector-mode web` | `SelectorMode::Web` | HTML matching with extended selector syntax. The host can supply `local-link` state. |
| `--selector-mode chromium` | `SelectorMode::Chromium` | The tested browser grammar rejects explicit `s` flags, quoted or multiple `:lang()` arguments and `:local-link`. |
| `--selector-mode cssselect2` | `SelectorMode::CssSelect2` | Emulates the static library's matching on the namespace-stripped element arrays used by the previous comparison. |

Use `Stylesheet::parse_with_mode(css, mode)` or `Stylesheet::parse_bytes_with_mode(bytes, encoding, mode)`. A mode applies to that stylesheet alone. Chromium and cssselect2 were used for measurements only. Neither is installed or launched by this component.

### Try the new examples

~~~powershell
.\cssstyle.exe --file .\examples\scope.css --elements .\examples\scope.json --selector-mode chromium
.\cssstyle.exe --file .\examples\imports.css --imports .\examples\imports.json --element p --width 800
~~~

The right-to-left article gets 30px of right padding. Its heading is 24px and the heading outside the scope stays 16px. In the second example the paragraph has 24px of horizontal padding. Below 800px it has 6px.

`--imports` accepts a UTF-8 JSON object whose keys are the exact decoded import names and whose values are CSS strings. It resolves leading imports, nested imports, layer order, supports conditions and media conditions. Pass a `BTreeMap<String, String>` by reference as the last argument to `Stylesheet::parse_with_imports(css, mode, &sources)`. The caller controls every source. Relative paths are not rebased. Missing entries are retained with warnings. Cycles stop at the repeated import. The budget is 512 imports, 24 nested levels and 16 MiB of imported source.

### Inspect a CSS file

~~~powershell
.\cssstyle.exe --file .\examples\modern.css --summary
.\cssstyle.exe --file .\examples\modern.css --json
'p { --unit: 8px; padding: calc(2 * var(--unit)); color: hsl(240 100% 50%) }' | .\cssstyle.exe - --element p
~~~

Replace the example path with your stylesheet. With no element input, the program reports parsed rules. Use `--summary` for large sheets. Use `--json` for machine-readable output, including any warnings.

### Examine an element

~~~powershell
$result = .\cssstyle.exe --file .\examples\modern.css --elements .\examples\cards.json --width 1280 --dark --json | ConvertFrom-Json
$result.elements[2].properties
$result.elements[3].pseudo_elements.before
$result.warnings
~~~

| Option | Purpose |
| --- | --- |
| `--file PATH` or `-` | Read a CSS file or standard input |
| `--encoding LABEL` | Supply a character encoding. A byte order mark takes precedence. Without a label the program checks a leading `@charset` and otherwise uses UTF-8. |
| `--element TAG` | Build a one-element sample |
| `--elements PATH` | Read an element array or flat DOM JSON |
| `--width N` and `--height N` | Set viewport size in CSS pixels. Defaults are 1280 by 720. |
| `--dpr N` | Device pixel ratio, default 1 |
| `--print`, `--dark`, `--reduced-motion` | Select media features for this calculation |
| `--summary` | Report rule, selector, declaration, layer and warning counts |
| `--imports PATH` | Supply a JSON map of CSS source strings |
| `--moz-document` | Enable the empty `@-moz-document url-prefix()` condition for style calculation |
| `--selector-mode NAME` | Choose web, chromium or cssselect2 |
| `--json` | Return parsed CSS, counts or calculated styles as JSON |

### Standalone element format

~~~json
[
  {"tag":"article","attributes":{"class":"story"},"container":{"name":"feed","width":640}},
  {"tag":"p","parent":0,"text":"A story","states":["hover"],"attributes":{"class":"lead","style":"color: navy"}}
]
~~~

Each parent index refers to an earlier array entry. Siblings follow array order. The optional `text` field is direct text for `:empty`. The `states` list supplies interactive states such as hover, focus-visible, active, target, checked or invalid. Optional `container` measurements supply size queries. For queries involving height, include `height` as well.

### Exchange files with the HTML component

If you already have a JSON export from `domparse --json`, pass it to `--elements`. This is optional. For example, when both executables are available in the working folder, you can run the following commands.

~~~powershell
.\domparse.exe --file .\page.html --json | Set-Content -Encoding utf8 .\page.json
.\cssstyle.exe --file .\site.css --elements .\page.json --width 1280 --json
~~~

The converter walks the document's child lists in tree order, excluding detached template and shadow content. It maps elements to contiguous zero-based indices. The CSS file must be supplied separately. Inline style attributes are included. The program does not fetch linked files or extract style blocks.

## Embed the library

Place a Rust application beside the extracted `browser-css-v3` directory. Add this entry to its manifest.

~~~toml
[dependencies]
browser-css = { path = "../browser-css-v3" }
~~~

~~~rust
use browser_css::{Element, Stylesheet};

fn main() -> Result<(), String> {
    let sheet = Stylesheet::parse(
        "article { --gap: 8px } article > p { padding: calc(2 * var(--gap)); color: navy }"
    );
    let article = Element::new("article");
    let mut paragraph = Element::new("p");
    paragraph.parent = Some(0);
    let result = sheet.compute(&[article, paragraph], 1280.0)?;
    let p = &result.elements[1].properties;
    assert_eq!(p["padding-left"], "16px");
    assert_eq!(p["color"], "#000080");
    println!("{}", p["padding-left"]);
    Ok(())
}
~~~

`Stylesheet::parse` and `compute` retain the earlier calling pattern. For byte input, use `Stylesheet::parse_bytes(bytes, charset)`. For media settings, use `compute_with(elements, Environment { dark: true, ..Default::default() })`. Prefer `Element::new` when migrating from 0.1. Direct Rust struct literals now need the additional fields. Old JSON arrays still work. When constructing Environment directly, include `..Environment::default()` for the new optional settings.

## Coverage and limits

- Selectors include sibling and descendant relationships, attribute operators, escaped names, structural pseudo-classes, `:is()`, `:not()`, `:where()` and `:has()`. Pseudo-element declarations are returned separately.
- The author cascade handles source order, specificity, important declarations, inline styles, inheritance, layers, custom properties, fallback values, nested rules and common conditional rules.
- `@scope` tracks roots, descendant limits and cascade proximity. `@property` supports common typed syntax, initial values and inheritance. Unsupported or invalid registrations can produce warnings. Some relative values remain symbolic until used.
- Logical margins, borders, padding, sizes and insets use direction and writing mode. Container lengths use supplied ancestor sizes. Unmeasured axes fall back to the viewport. Interactive and form state is inferred from the document snapshot or supplied states. Live browser validation, text editing and layout measurements require a host.
- Supported calculations cover common colors, font and viewport units, absolute lengths, CSS math and shorthand expansion. The output starts with 19 core defaults and adds applicable properties. Some newer or vendor-specific values are passed through after substitution. A property appearing in output does not imply a complete implementation of its grammar or visual effect.
- Layout-dependent percentages, font-metric units and some expressions can stay symbolic. Grid, flex, transform, gradient and transition declarations provide style data to later stages. This component does not perform layout, paint, play animations, load fonts or execute scripts. Keyframes and font-face blocks are retained. Imports use only the sources supplied by the caller. Shadow styling, live CSSOM updates, some registered value conversions, complex overlapping scope limits and many vendor-specific conditions remain incomplete.
- The CLI caps each input at 16 MiB and the element list at 20,000. Additional limits bound selector work, nesting, expanded values and output. Use a representative element sample when combining a large framework with a large document. Inspect warnings to identify skipped content.
- See `TESTING.md` for recorded comparisons, known differences and build details.

## Rebuild and test

Use current stable Rust, Cargo and an appropriate platform linker. The first source build may download the locked dependencies. Running the included Windows executable requires no Rust installation.

~~~powershell
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
cargo build --release --locked
~~~
