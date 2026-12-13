.PHONY: dev web api test-api

web:
	cd trased-web && pnpm dev

api:
	cargo watch -x 'run --bin trased-api'

# Run the API and the site together.
dev:
	$(MAKE) -j api web

test-api:
	RUST_LOG=warn cargo test -p trased-api -- --nocapture
