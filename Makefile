.PHONY: dev web api test-api view e2e

web:
	cd trased-web && pnpm dev

api:
	cargo watch -x 'run --bin trased-api'

# Run the API and the site together.
dev:
	$(MAKE) -j api web

test-api:
	RUST_LOG=warn cargo test -p trased-api -- --nocapture

# Rebuild the in-chat hand-off view that the API embeds (crates/trased-api/assets/handoff-view.html).
# Run after changing trased-web/view or the hand-off screen, and commit the result.
view:
	cd trased-web && pnpm run build:view

# The end-to-end suite: the real API, database, browser container and website. See e2e/README.md.
e2e:
	python3 e2e/run.py
