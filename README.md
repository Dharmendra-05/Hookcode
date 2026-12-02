# HookCode

## 3-minute stage script

1. From this folder, run `./target/release/hookcode` and open http://127.0.0.1:4173.
2. Click **Start judge demo**. Variables opens as a predict-output card. Say that the full course is eight concepts, and tonight the room will see three, with the format allowed to change.
3. Choose a wrong answer once. The card stays. The decision log reads `error_streak=1 → stay on predict_output`.
4. Miss again, or click **Replay a stuck attempt** if you do not want to wait. The card becomes the analogy. Read the reason: `error_streak=2 → analogy for this concept`.
5. Answer the analogy, then the retention check. Point at the concept strip and the decision log. The next concept starts on predict-output again.
6. Open **Simulator**. Read **80.5%** adaptive versus **60%** fixed, seed 42, 200 synthetic learners. Then read the limitation line out loud: this is not a human study. The rule is a baseline. A model waits until real learner labels exist.

If a judge asks what is missing: webcam features, logins, live model calls, and the other five concepts are later. Lesson text is pre-authored, so the demo cannot invent a wrong Python fact.

Idle for 8 seconds, or **I’m lost**, switches the same way. Copy on the page says interaction estimate. It does not claim to measure attention.

## Run

```bash
. "$HOME/.cargo/env"
CARGO_BUILD_JOBS=1 cargo test
CARGO_BUILD_JOBS=1 cargo build --release
./target/release/hookcode
```

The database file is `hookcode.db` in the current directory. Override it with `HOOKCODE_DB`. Override the port with `HOOKCODE_PORT` (default `4173`). The server binds to `127.0.0.1` only.

`Start judge demo` deletes previous demo rows and opens a fresh learner.
