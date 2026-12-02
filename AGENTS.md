# HookCode demo scope

This repository is a hackathon slice, not the 12-week blueprint in `asset/pdf`.

Build and keep:

- One Rust binary (Axum) serving the static page in `static/`.
- Six lesson cards plus three retention questions in `content/cards.json`.
- Deterministic format rules in `src/policy.rs` (`rules-v1`).
- SQLite history of attempts and the reason for each decision.
- The seeded simulator in `src/simulator.rs`.

Do not add Tauri, React, Pyodide, a webcam, a live model API, accounts, or a hosted backend unless the maintainer asks. Do not describe interaction estimates as attention or emotion.
