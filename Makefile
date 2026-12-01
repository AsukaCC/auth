.DEFAULT_GOAL := dev
.PHONY: dev web build test run docker-up docker-down docker-logs release
.PHONY: test-rust

test-rust:
	cargo fmt --all -- --check
	cargo test --locked --workspace
	cargo clippy --locked --workspace --all-targets -- -D warnings
	cargo build --locked --workspace
	AUTH_TEST_RUST_BIN="$$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')/debug" go test ./internal/auth -run '^TestRustUpgradeContract$$' -count=1

dev:
	AUTH_DATA_DIR="$${AUTH_DATA_DIR:-./data}" cargo run --locked -p auth-server -- --serve
web:
	cd web && npm run dev
build:
	cd web && npm ci && npm run build
	AUTH_BUILD_VERSION="$$(cat VERSION)" cargo build --locked --release --workspace
test: test-rust
	go test ./...
	go vet ./...
	cd web && npm run build
run:
	AUTH_DATA_DIR="$${AUTH_DATA_DIR:-./data}" AUTH_PUBLIC_URL=http://127.0.0.1:8080 ./target/release/auth-server --serve
docker-up:
	docker compose up -d --build --wait
docker-down:
	docker compose down
docker-logs:
	docker compose logs -f --tail=100 auth
release:
	cargo run --locked -p authctl -- release .
