.PHONY: all fmt lint hex test demo
all: lint test demo

fmt:
	cargo fmt --all -- --check

hex:
	scripts/check-hexagonal.sh

lint: fmt hex
	cargo clippy --all-targets -- -D warnings

test:
	cargo test --release

demo:
	cargo build --release --quiet
	scripts/demo.sh target/release/fbisect
