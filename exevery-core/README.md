# exevery-core

The Rust core and its command line. It reads profiles, installs and opens apps in
their own Windows environments, downloads and checks the Windows runtime, builds
the environment a program is started with, and answers in JSON or NDJSON.

```sh
cargo run -p exevery-core -- --help
cargo run -p exevery-core -- profile list --profiles-dir profiles --json
```

An app built on this one registers what it adds through `Edition`
(`src/edition.rs`) and `exevery_core::main_with`.
