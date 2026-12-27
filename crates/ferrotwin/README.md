# ferrotwin

An app's state and logic in Rust, and its screens written once in Rust and generated as native
SwiftUI and Jetpack Compose. This crate is the runtime an app depends on: the `screen!` macro (a
screen's state, logic and `view {}`), `components!`, the translation `catalog!`, the bridge to
Kotlin and Swift, tasks, and GPU canvases (the `canvas` feature).

```toml
[dependencies]
ferrotwin = "=0.6.1"     # exactly the release of the ferrotwin CLI you build with
```

The `ferrotwin` CLI (`cargo install --locked ferrotwin-cli`) generates and builds the Android and
iOS projects. Start with [getting started](https://jacobbanghart.github.io/ferrotwin/docs/getting-started.html); the
[documentation](https://jacobbanghart.github.io/ferrotwin/) covers the rest, and the [repository](https://github.com/JacobBanghart/ferrotwin)
has the examples.

MIT or Apache-2.0, at your option.
