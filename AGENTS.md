# HookCode product scope

HookCode is a local-first Python practice app with an optional hosted AI provider and optional Supabase account sync.

Keep the core experience usable without accounts or API keys:

- One Rust/Axum binary serves the static app and stores local learner state in SQLite.
- The expanded curriculum is in `content/curriculum.json`: eight Python topics, four question formats, and three difficulty levels.
- Each learner path records served question IDs and attempts so the built-in question bank does not repeat.
- Difficulty progression is deterministic `difficulty-v1`: three consecutive correct answers raise the next unseen question one level; two consecutive misses lower it one level.
- The answer key stays server-side. Reveal an explanation after every submitted answer.
- OpenRouter keys are entered through app Settings and stored locally with user-only file permissions. Never return or log the key.
- Supabase email/password auth and attempt sync are optional. Use only a publishable/anon key in the browser, and enforce ownership with the SQL migration’s RLS policies. Never use a service-role key in the app.
- The Pyodide runner is lazy-loaded into a module worker, with a short execution timeout and a limited set of Python built-ins. Do not describe this as a secure environment for untrusted production workloads.
- Keep the legacy fixed-seed `rules-v1` simulator in Methodology and label it synthetic, not current product progress or human-study evidence.

Do not add Tauri, React, webcam tracking, or claims about attention or emotion. Do not claim AI-generated questions are guaranteed correct.
