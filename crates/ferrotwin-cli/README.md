# ferrotwin-cli

The `ferrotwin` command: builds an app written in Rust with [ferrotwin](https://crates.io/crates/ferrotwin)
into an Android app and an iOS app.

```sh
cargo install --locked ferrotwin-cli --version =0.6.1
ferrotwin new places --id com.yourname.places && cd places
ferrotwin doctor
ferrotwin run android        # or, on a Mac: ferrotwin run ios
```

The CLI and the app's ferrotwin crates must be the same release; `ferrotwin doctor` and every build
check that. Start with [getting started](https://jacobbanghart.github.io/ferrotwin/docs/getting-started.html); the
[documentation](https://jacobbanghart.github.io/ferrotwin/) covers the rest.

MIT or Apache-2.0, at your option.
