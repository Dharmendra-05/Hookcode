# HookCode

HookCode is a local-first Python learning app. It includes a built-in question bank, progressive difficulty, clear answer explanations, a browser Python runner, optional OpenRouter question remixes, and optional Supabase history sync.

## Start the app

```bash
. "$HOME/.cargo/env"
CARGO_BUILD_JOBS=1 cargo build --release
./target/release/hookcode
```

Open <http://127.0.0.1:4173>. The app stores progress in `hookcode.db` in the current directory and resumes the latest local learning path after a restart.

## Product tour

- **Overview** shows your saved answers, accuracy, streak, points, and topic progress.
- **Learn** has a worked example and notes for each of eight Python topics.
- **Practice** draws from 96 built-in questions: four formats across three difficulty levels for each topic. Questions already served in a learning path are skipped.
- Three correct answers in a row move the next unseen question up a level. Two misses move it down a level. Every answer reveals the answer and explanation.
- Difficulty changes are centralized in `src/policy.rs` as `difficulty-v1`. The older fixed-seed `rules-v1` format-switching simulator is kept under Methodology and does not model this current progression.
- **Try the code** runs Python in a lazily loaded Pyodide module worker. It does not load until you click Run; use **Unload** to free the runtime. Running code requires internet access for the first runtime download.
- **Attempt history** records each response and can export CSV.
- **Methodology** contains the fixed-seed synthetic mechanism comparison. Its percentages are not personal stats, an evaluation of `difficulty-v1`, or human-study results.

## Optional OpenRouter questions

1. Open **Settings → OpenRouter**.
2. Paste your OpenRouter API key and save. The key stays in a local config file, outside the repository, with user-only permissions.
3. HookCode starts writing one optional remix in the background for the active topic. While it generates, continue with the built-in question bank.

The default model is `openrouter/free`; you can enter another model ID supported by your OpenRouter account. Generated questions may be incorrect, so compare their explanations with the built-in lesson. HookCode sends the topic, objective, and question format, not learner IDs or attempt history.

Settings are stored at `~/.config/hookcode/settings.json`. Set `HOOKCODE_CONFIG` to choose another path. Environment variables `HOOKCODE_OPENROUTER_API_KEY` and `HOOKCODE_OPENROUTER_MODEL` are also supported as fallbacks.

## Optional Supabase account and sync

1. In your Supabase project, run [`supabase/migrations/001_hookcode_attempts.sql`](supabase/migrations/001_hookcode_attempts.sql) in the SQL editor.
2. In HookCode **Settings → Supabase sync**, enter your project URL and its publishable key (or legacy anon key). These are public client values; never use a service-role or secret key.
3. Create an account or sign in with email and password. Confirm the email if your Supabase Auth settings require it.
4. HookCode merges this device’s local attempts with rows allowed by the table’s user-scoped RLS policies. Later attempts sync in the background.

The migration enables RLS, grants only authenticated access, and limits read, insert, update, and delete operations to the signed-in user. Supabase configuration and auth tokens stay in this browser’s local storage. The Rust server never receives your Supabase password or token.

## Local configuration

- `HOOKCODE_PORT`: localhost port; default `4173`.
- `HOOKCODE_DB`: SQLite database path; default `hookcode.db` in the current directory.
- `HOOKCODE_CONFIG`: local settings file path override.
- `HOOKCODE_OPENROUTER_API_KEY`: optional API-key fallback.
- `HOOKCODE_OPENROUTER_MODEL`: optional model fallback; defaults to `openrouter/free`.

The browser Python runner blocks imports and common paths to browser/file access, caps code and output, and terminates long-running workers. It is designed for short beginner snippets, not as a security boundary for running hostile code.

## Development

The app is a single Rust/Axum binary plus static HTML/CSS/JavaScript. It does not require a local Python installation, Node build step, React, or a hosted backend for the core lessons.
