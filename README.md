![Waypoint CSS engine · component 03 · 0.5.0 · Stylesheet → Cascade → Computed values](media/route.svg)

[Waypoint Browser](https://github.com/pramit-maity/waypoint-browser)  ·  [Where this fits](https://github.com/pramit-maity/waypoint-browser/tree/v0.5.0/components/browser-css-v3)  ·  [Source](src/selector.rs)  ·  [Try it](#try-it)

# CSS engine

**Resolve style rules and the page background.** The first paint needs a canvas color. Waypoint reads inline styles for the root and body, runs the cascade and chooses an opaque background. The command-line tool can also inspect a supplied tree of elements.

## Try it

From this repository’s root, use Rust 1.100.1 with Cargo and the platform build tools. The first build needs registry access.

```sh
cargo run --locked --bin cssstyle -- --file examples/modern.css --elements examples/cards.json --width 480
```

Run again with `--width 1280 --dark` in place of `--width 480`. The example changes article padding from 16 to 32 pixels and the heading from 20 to 36 pixels.

Run the library tests with `cargo test --locked --lib`.

## Why Rust here

Typed selectors and values make it possible to test parsing, matching and variable resolution independently. A borrowed stylesheet can be reused while the test changes viewport width or color scheme.

## Limits in 0.5.0

The desktop shortcut considers up to 64 inline style blocks and 256 KiB of CSS. It skips blocks with a media attribute. Stylo in the layout component handles the descendant tree and linked stylesheets.

## Read the code

Start with [`src/selector.rs`](src/selector.rs) and [`src/variables.rs`](src/variables.rs). The [original component guide](COMPONENT.md) preserves earlier examples and verification notes. Its references to bundled executables and previous version numbers describe the earlier distribution. This repository contains source.

**AI-assisted development** · Waypoint used AI assistance for implementation, integration and documentation. This component is the `v0.5.0` snapshot of the matching folder in the browser repository.

[← HTML and DOM](https://github.com/pramit-maity/waypoint-dom)  ·  [All twelve components](https://github.com/pramit-maity/waypoint-browser#components)  ·  [Text and fonts →](https://github.com/pramit-maity/waypoint-text)
