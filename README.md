![Waypoint CSS engine · component 03 · 0.5.0 · Stylesheet → Cascade → Computed values](media/route.svg)

[Waypoint Browser](https://github.com/pramit-maity/waypoint-browser)  ·  [Where this fits](https://github.com/pramit-maity/waypoint-browser/tree/main/components/browser-css-v3)  ·  [Source](src/selector.rs)  ·  [Why Rust](#why-rust)  ·  [Try it](#try-it)  ·  [Contribute](CONTRIBUTING.md)  ·  [License](LICENSE)

# CSS engine

**Resolve style rules and the page background.** The first paint needs a canvas color. Waypoint reads inline styles for the root and body, runs the cascade and chooses an opaque background. The command-line tool can also inspect a supplied tree of elements.

## Why Rust

**What changes when the same card moves from a phone to a desktop?**

A different viewport can change a media query without changing a single character of CSS. [`Stylesheet::compute_with`](src/lib.rs) borrows the parsed sheet and the element list, then takes an `Environment` with the viewport and other settings for that run.

This API keeps reusable rules separate from each computation. It can reject invalid dimensions before [selector matching](src/selector.rs) starts.

### Why it matters

The same stylesheet can be evaluated at several screen sizes without reparsing it. A failing layout can be reduced to a small set of elements and an explicit environment.

## Try it

From this repository’s root, use Rust 1.100.1 with Cargo and the platform build tools. The first build needs registry access.

```sh
cargo run --locked --bin cssstyle -- --file examples/modern.css --elements examples/cards.json --width 480
```

Run again with `--width 1280 --dark` in place of `--width 480`. The example changes article padding from 16 to 32 pixels and the heading from 20 to 36 pixels.

Run the library tests with `cargo test --locked --lib`.

## Limits in 0.5.0

The desktop shortcut considers up to 64 inline style blocks and 256 KiB of CSS. It skips blocks with a media attribute. Stylo in the layout component handles the descendant tree and linked stylesheets.

## Read the code

Start with [`src/selector.rs`](src/selector.rs) and [`src/variables.rs`](src/variables.rs). The [original component guide](COMPONENT.md) preserves earlier examples and verification notes. Its references to bundled executables and previous version numbers describe the earlier distribution. This repository contains source.

## Contributing

Contributions are welcome. Add a two-width example that changes one computed property at a media-query boundary. Check both sides of the breakpoint.

[Contribution guide](CONTRIBUTING.md) · [Report an issue](https://github.com/pramit-maity/waypoint-css/issues) · [License](LICENSE)

**[Waypoint Community License 1.0](LICENSE)** · You can build, modify, contribute and share original Waypoint code for free with credit. Identify your changes and keep the license. Selling copies or including them in a paid product requires separate written permission. You may only claim authorship of your own work. This is a source-available license. Separate licenses continue to govern third-party material.

See this component in the [Waypoint 0.5.0 source tree](https://github.com/pramit-maity/waypoint-browser/tree/main/components/browser-css-v3).

[← HTML and DOM](https://github.com/pramit-maity/waypoint-dom)  ·  [All twelve components](https://github.com/pramit-maity/waypoint-browser#components)  ·  [Text and fonts →](https://github.com/pramit-maity/waypoint-text)
