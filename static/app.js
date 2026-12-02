const app = document.querySelector("#app");
const startButton = document.querySelector("#start");
const simButton = document.querySelector("#show-sim");

let session = null;
let mode = "lesson";
let simReport = null;
let busy = false;
let idleTimer = null;
let idleSentFor = null;

startButton.addEventListener("click", () => startDemo());
simButton.addEventListener("click", () => showSimulator());
document.addEventListener("pointerdown", armIdle);
document.addEventListener("keydown", armIdle);

render();

function render() {
  if (mode === "simulator") {
    app.innerHTML = simReport ? simulatorHtml(simReport) : `<section class="hero"><h2>Running the seeded check…</h2></section>`;
    return;
  }
  if (!session) {
    app.innerHTML = `
      <section class="hero">
        <h2>Three concepts. One visible decision.</h2>
        <p>Variables, if/else, and for loops. Each one starts as a predict-the-output card. Two misses, eight idle seconds, or “I’m lost” switches that concept to an analogy. The next concept starts on predict-output again.</p>
        <ol class="steps">
          <li>Start the judge demo.</li>
          <li>Miss twice, or press Replay a stuck attempt.</li>
          <li>Read the reason, finish the check, then open the simulator.</li>
        </ol>
      </section>`;
    return;
  }
  if (session.all_done) {
    app.innerHTML = `
      <section class="done">
        <h2>Path complete.</h2>
        <p>Retention is the score that matters. The decision log is the reason each card was chosen. Policy <strong>rules-v1</strong>.</p>
        ${masteryHtml(session.dashboard)}
        <h3>Decision log</h3>
        ${logHtml(session.dashboard.decisions)}
        <div class="card-actions">
          <button id="open-sim" type="button">Show simulator</button>
        </div>
      </section>`;
    document.querySelector("#open-sim").addEventListener("click", () => showSimulator());
    return;
  }
  const card = session.card;
  app.innerHTML = `
    ${stepperHtml(session.dashboard, card.concept_index)}
    <div class="layout">
      <section>
        ${feedbackHtml(session.feedback)}
        <article class="card">
          <p class="kicker">${escapeHtml(formatLabel(card.format))} · ${escapeHtml(card.concept_title)} · ${card.concept_index + 1} of ${card.concept_count}</p>
          <h2>${escapeHtml(card.prompt)}</h2>
          <p class="objective">${escapeHtml(card.objective)}</p>
          ${card.analogy ? `<p class="analogy">${escapeHtml(card.analogy)}</p>` : ""}
          <pre><code>${card.code.map(escapeHtml).join("\n")}</code></pre>
          <div class="options">
            ${card.options
              .map(
                (option, index) =>
                  `<button type="button" data-option="${index}" class="${chosenClass(index)}">${escapeHtml(option)}</button>`
              )
              .join("")}
          </div>
          ${predictActions(card)}
        </article>
      </section>
      <aside class="rail">
        <p class="kicker">Interaction estimate</p>
        <h2>Why this card</h2>
        <p>Built from wrong answers, idle time, and an explicit “I’m lost”. This is not a measure of attention.</p>
        <p class="reason">${escapeHtml(card.reason)}</p>
        <p class="meta">Policy ${escapeHtml(card.policy_version)} · streak ${card.error_streak}</p>
        <p class="note">No input for 8 seconds on a predict-output card also switches the format.</p>
        <h3>Recent decisions</h3>
        ${logHtml(session.dashboard.decisions.slice(-5))}
      </aside>
    </div>`;
  for (const button of app.querySelectorAll("[data-option]")) {
    button.addEventListener("click", () => submitAnswer(Number(button.dataset.option)));
  }
  const stuck = document.querySelector("#stuck");
  const lost = document.querySelector("#lost");
  if (stuck) stuck.addEventListener("click", () => sendSignal("stuck"));
  if (lost) lost.addEventListener("click", () => sendSignal("lost"));
  armIdle();
}

function predictActions(card) {
  if (card.format !== "predict_output") return "";
  return `
    <div class="card-actions">
      <button id="stuck" class="secondary" type="button">Replay a stuck attempt</button>
      <button id="lost" class="secondary" type="button">I’m lost</button>
    </div>`;
}

function chosenClass(index) {
  const feedback = session && session.feedback;
  if (!feedback || feedback.option_index == null || feedback.correct !== false || feedback.switched) return "";
  return feedback.option_index === index ? "chosen" : "";
}

function feedbackHtml(feedback) {
  if (!feedback) return "";
  const tone = feedback.switched ? "switch" : feedback.correct ? "good" : "bad";
  const explanation = feedback.explanation ? `<p>${escapeHtml(feedback.explanation)}</p>` : "";
  return `
    <section class="feedback ${tone}">
      <p class="kicker">${feedback.switched ? "Format change" : "Answer"}</p>
      <p><strong>${escapeHtml(feedback.message)}</strong></p>
      ${explanation}
      <p class="reason">${escapeHtml(feedback.reason)}</p>
    </section>`;
}

function stepperHtml(dashboard, current) {
  return `<div class="stepper">${dashboard.mastery
    .map((row, index) => {
      const cls = index === current ? "current" : row.status;
      return `<span class="step ${cls}">${index + 1}. ${escapeHtml(row.title)}</span>`;
    })
    .join("")}</div>`;
}

function masteryHtml(dashboard) {
  return `<ul class="log">${dashboard.mastery
    .map((row) => {
      const detail =
        row.retention_correct == null
          ? row.status
          : row.retention_correct
            ? "retention correct"
            : "retention missed";
      return `<li><strong>${escapeHtml(row.title)}</strong> — ${escapeHtml(detail)}</li>`;
    })
    .join("")}</ul>`;
}

function logHtml(decisions) {
  if (!decisions.length) return "<p class='meta'>No decisions yet.</p>";
  return `<ul class="log">${decisions
    .map(
      (row) =>
        `<li><strong>${escapeHtml(row.concept_id)}</strong> · ${escapeHtml(row.selected_format)}<span class="why">${escapeHtml(row.reason)}</span></li>`
    )
    .join("")}</ul>`;
}

function simulatorHtml(report) {
  const adaptive = report.adaptive_percent.toFixed(1);
  const fixed = report.fixed_percent.toFixed(1);
  return `
    <section class="sim-card">
      <p class="kicker">Mechanism check · seed ${report.seed} · ${report.learners} synthetic learners</p>
      <h2>Adaptive ${adaptive}% · fixed ${fixed}%</h2>
      <div class="bars">
        <div>
          <div class="bar-label"><span>Adaptive</span><span>${report.adaptive_correct} / ${report.learners}</span></div>
          <div class="track"><div class="fill" style="width:${adaptive}%"></div></div>
        </div>
        <div>
          <div class="bar-label"><span>Fixed format</span><span>${report.fixed_correct} / ${report.learners}</span></div>
          <div class="track"><div class="fill fixed" style="width:${fixed}%"></div></div>
        </div>
      </div>
      <div class="split">
        <article>
          <h3>Already succeeded</h3>
          <p>${report.first_try_successes} learners. Adaptive ${report.adaptive_among_first_try}, fixed ${report.fixed_among_first_try}. The switch is not what moves this group.</p>
        </article>
        <article>
          <h3>Missed the hard format</h3>
          <p>${report.struggled} learners. Adaptive ${report.adaptive_among_struggled}, fixed ${report.fixed_among_struggled}. The second encoding is where the gap appears.</p>
        </article>
      </div>
      <p class="note">${escapeHtml(report.assumption)}</p>
      <p class="note"><strong>${escapeHtml(report.limitation)}</strong></p>
      <div class="card-actions">
        <button id="back-lesson" class="secondary" type="button">Back to the lesson</button>
      </div>
    </section>`;
}

function formatLabel(format) {
  if (format === "predict_output") return "Predict output";
  if (format === "analogy") return "Analogy";
  if (format === "retention") return "Retention check";
  return format;
}

async function startDemo() {
  mode = "lesson";
  simReport = null;
  idleSentFor = null;
  session = await postJson("/api/demo/start", {});
  render();
}

async function submitAnswer(optionIndex) {
  if (busy || !session || !session.card) return;
  busy = true;
  session = await postJson("/api/answer", {
    learner_id: session.learner_id,
    card_id: session.card.id,
    option_index: optionIndex,
  });
  busy = false;
  idleSentFor = null;
  render();
}

async function sendSignal(kind) {
  if (busy || !session) return;
  busy = true;
  session = await postJson("/api/signal", { learner_id: session.learner_id, kind });
  busy = false;
  idleSentFor = null;
  render();
}

async function showSimulator() {
  mode = "simulator";
  render();
  if (!simReport) {
    simReport = await postJson("/api/simulate", {});
    render();
  }
  const back = document.querySelector("#back-lesson");
  if (back) {
    back.addEventListener("click", () => {
      mode = "lesson";
      render();
    });
  }
}

function armIdle() {
  clearTimeout(idleTimer);
  if (mode !== "lesson" || !session || !session.card || session.card.format !== "predict_output") return;
  const cardId = session.card.id;
  if (idleSentFor === cardId) return;
  idleTimer = setTimeout(() => {
    if (!session || !session.card || session.card.id !== cardId) return;
    idleSentFor = cardId;
    sendSignal("idle");
  }, 8000);
}

async function postJson(url, body) {
  const response = await fetch(url, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  const payload = await response.json();
  if (!response.ok) {
    throw new Error(payload.error || "request failed");
  }
  return payload;
}

function escapeHtml(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}
