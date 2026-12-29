# CSS 0.3.0 verification

## Build and scope

The library and CLI are written in Rust. Lightning CSS 1.0.0-alpha.72, parcel_selectors, cssparser and encoding_rs provide parsing primitives. The selector evaluator, author cascade, variable resolution, media handling and file interface live in `src`. Cargo.lock pins the dependencies. The licenses directory lists versions, public source locations and notices. Neither of the other browser components is linked into this program.

The project was built with Rust 1.100.1. Runtime checks used Linux x64 in debug mode and an optimized build from an extracted copy of this ZIP. The Windows x64 GNU target produced a PE32+ console executable and compiled the test binaries. Wine failed to initialize, so Windows runtime behavior was not verified.

## How to reproduce the comparisons

Run `cargo test --locked` and `cargo test --locked --release` from the extracted project. The two runs each contain 62 Rust tests including a documentation example. `cargo test --locked --test comparisons` replays the independent results saved in `tests/data`. No network requests are made by these tests. The first Cargo build may download Rust crates.

The executable and tests contain Rust code only. External validation used Chromium 158.0.8127.0, Python automation and cssselect2 0.10.1. Those tools produced reference data and are absent from the executable. The binary uses normal Windows runtime libraries. The comparison data adapts cssselect2 and Web Platform Tests fixtures. Their notices are in `tests/data`.

| Comparison | Result | What was measured |
|---|---:|---|
| Previous static comparison in `cssselect2` mode | 436/436 | Same matched element indices. The reference declined four other inputs. |
| Original set in `chromium` mode | 440/440 | Same acceptance and same element indices, including 12 rejected selectors |
| Default `web` mode on Chromium's accepted cases | 428/428 | All accepted cases matched. Eight of the 12 rejected inputs are supported extensions here. |
| Additional control and functional selector checks in `chromium` mode | 44/44 | Includes nested `:has`, forgiving branches, radio groups, required fields and default selection |
| Computed values in `web` mode | 288/288 | 28 examples covering logical properties, writing modes, query units, scopes and typed properties |
| Earlier independent checks | 133/133 | 33 selector cases and 100 generated cascade cases |

These groups overlap. Do not combine the counts into a compatibility percentage. Inputs include repeated selectors and malformed CSS. The checks cover only a sample of the platform.

For the original selector cases, the same three parent-first HTML trees were recreated in Chromium with node creation APIs. The browser parsed a separate rule per selector. CSSOM rule counts determined acceptance. A non-inherited outline offset marked matching elements. The Rust tests compare element indices and rule acceptance to these saved results. A second check repeated the static comparison with its original width marker. The 28 style cases used the browser's computed style values at a 1280 by 720 viewport.

## All 11 earlier differences

The browser and static library make different choices on these inputs. The default keeps HTML selector behavior. The optional static profile supplies interoperability for prior tests on unnamespaced input.

| Inputs | Count | Difference |
|---|---:|---|
| Unclosed `[align="center"` | 1 | The static parser completes the last bracket at a standalone selector boundary. A browser drops the malformed stylesheet rule. |
| `a[rel="tAg"]`, `*[lang\|="en"]` and `[lang\|="en-US"]` | 3 | HTML compares these attribute values without ASCII case distinctions. Static matching keeps the original case unless flagged. |
| Filtered `:nth-of-type` and `:nth-last-of-type` | 2 | The static profile accepts the extra filter. Use `:nth-child(1 of .e)` or `:nth-last-child(1 of .e)` for a standard filtered sibling count. |
| `#pseudo-link :enabled`, `:enabled` and `:disabled` | 3 | Browser matching uses eligible form controls and disabled fieldsets including the first legend exception. The static dataset includes links and drops fieldset namespace information. |
| `:local-link` | 1 | The static profile checks for an absent URL scheme. Web mode uses explicit state. The tested Chromium build rejected the selector. |
| `div:has(> div > p)` | 1 | Browser matching anchors the complete chain. The static library restricts the candidate set before checking the complex selector. |

A separate DOM export from component 2 produced the expected link color and paragraph margin when passed as a JSON file. A focused sample produced the expected blue color and 16px padding. Other regression tests cover 1,500 generated malformed stylesheets, import cycles, disabled controls, query units, priority, invalid CSS declarations and pseudo-elements followed by functional state selectors.

## Real stylesheet checks

The same captured CSS bytes were tested in both rounds. Each file was parsed and applied to an eight-element sample at 480px and 1280px. Additional assertions checked Bootstrap button display, Bulma button display, Tailwind display and padding. A successful run means the stylesheet could be processed. It does not verify every property's semantics or visual appearance.

| Sample | Style rules | Declarations | Warnings |
| --- | ---: | ---: | ---: |
| Animate.css 4.1.1 | 114 | 344 | 0 |
| Bootstrap 5.3.3 | 2,556 | 5,534 | 0 |
| Bulma 1.0.2 | 4,206 | 10,225 | 0 |
| Font Awesome 6.5.2 | 1,939 | 2,078 | 0 |
| Google Fonts Roboto | 0 | 0 | 0 |
| GitHub Markdown 5.5.1 | 186 | 518 | 1 |
| Highlight.js 11.9.0 | 17 | 25 | 0 |
| Normalize.css 8.0.1 | 34 | 57 | 0 |
| Pico CSS 2 | 377 | 1,338 | 0 |
| Pure 3.0.0 | 170 | 346 | 0 |
| Tailwind 2.2.19 | 39,105 | 58,258 | 0 |
| W3C TR 2021 base | 221 | 668 | 0 |
| **Total** | **48,925** | **79,391** | **1** |

The Roboto sample contains a retained `@font-face` block. The remaining warning is `max-width: auto` in the GitHub sample. Chromium returned false for `CSS.supports("max-width","auto")`. The engine preserves a previous valid declaration. Pico's `@-moz-document url-prefix()` block is parsed as a conditional rule and activated only with `--moz-document`. The same stylesheet set had 54,939 warnings in 0.1 and two in 0.2. A reduction in warnings does not demonstrate complete CSS compatibility.

See the README for integration details and remaining limitations. No full browser conformance claim is made.
