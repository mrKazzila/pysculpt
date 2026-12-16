[group('build')]
[doc('Build the debug binary')]
build:
    cargo build --locked

[group('build')]
[doc('Build the release binary')]
build-release:
    cargo build --locked --release

[group('build')]
[doc('Run the debug binary with optional CLI arguments')]
[positional-arguments]
run *args:
    cargo run --locked -- "$@"

[group('build')]
[doc('Run the release binary with optional CLI arguments')]
[positional-arguments]
run-release *args:
    cargo run --locked --release -- "$@"

[group('build')]
[doc('Build Rust documentation for all features without dependencies')]
doc:
    cargo doc --locked --all-features --no-deps
