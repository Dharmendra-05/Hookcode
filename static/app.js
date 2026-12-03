const app = document.querySelector("#app");
const lessonNav = document.querySelector("#lesson-nav");
const sidebar = document.querySelector("#sidebar");
const toastNode = document.querySelector("#toast");

const lessonIds = ["variables", "strings", "if_else", "comparisons", "lists", "for_loops", "functions", "dictionaries"];
const pageNames = { home: "Overview", learn: "Learn", practice: "Practice", progress: "My progress", review: "Attempt history", methodology: "Methodology", settings: "Settings" };
const reveals = [
  { icon: "✦", title: "Aha moment", note: "A small idea just clicked." },
  { icon: "↻", title: "Plot twist", note: "One detail changes the whole trace." },
  { icon: "✷", title: "Tiny win", note: "Every attempt makes the next one easier." },
  { icon: "⌁", title: "Pattern spotted", note: "You can reuse this idea in the next problem." },
];

let page = "home";
let lessons = [];
let session = null;
let selectedConcept = "variables";
let lessonDetail = null;
let detailCache = new Map();
let settings = { api_key_configured: false, model: "openrouter/free" };
let pending = null;
let activeVariant = null;
let cachedVariant = null;
let aiLoading = false;
let simReport = null;
let supabaseSession = readJson("hookcode_supabase_session", null);
let supabaseConfig = readJson("hookcode_supabase_config", { url: "", key: "" });
let authMode = "signin";
let runner = null;
let runnerRequest = 0;
let runnerTimer = null;
let runnerIdleTimer = null;
let toastTimer = null;
let questionStartedAt = Date.now();
let lastQuestionKey = "";

document.addEventListener("click", handleClick);
document.addEventListener("submit", handleSubmit);
document.addEventListener("keydown", handleShortcut);
document.querySelector("#menu-toggle").addEventListener("click", () => setSidebar(true));
document.querySelector("#sidebar-scrim").addEventListener("click", () => setSidebar(false));

initialize();

async function initialize() {
  try {
    lessons = await apiGet("/api/lessons");
    selectedConcept = lessons[0]?.id || "variables";
    renderLessonNav();
    await loadSettings();
    const savedLearner = localStorage.getItem("hookcode_learner_id");
    if (savedLearner) {
      try {
        session = await apiGet(`/api/practice/resume?learner_id=${encodeURIComponent(savedLearner)}`);
        selectedConcept = session.selected_concept;
        updateSyncIndicator();
        await restoreCachedVariant();
        prefetchVariant();
      } catch {
        localStorage.removeItem("hookcode_learner_id");
        session = null;
      }
    }
    render();
    refreshAccountBadge();
  } catch (error) {
    app.innerHTML = `<section class="panel panel-pad"><h2>HookCode could not start</h2><p>${escapeHtml(error.message)}</p></section>`;
  }
}

async function apiGet(path) {
  const response = await fetch(path, { headers: { Accept: "application/json" } });
  return readResponse(response);
}

async function apiPost(path, body) {
  const response = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(body),
  });
  return readResponse(response);
}

async function apiPut(path, body) {
  const response = await fetch(path, {
    method: "PUT",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(body),
  });
  return readResponse(response);
}

async function readResponse(response) {
  let data;
  try { data = await response.json(); } catch { data = {}; }
  if (!response.ok) throw new Error(data.error || data.message || `Request failed (${response.status})`);
  return data;
}

function render() {
  document.querySelector("#page-title").textContent = pageNames[page] || "Overview";
  document.querySelector("#top-xp").textContent = `${session?.xp ?? 0} XP`;
  document.querySelectorAll(".nav-item[data-view]").forEach((button) => button.classList.toggle("active", button.dataset.view === page));
  document.querySelectorAll(".lesson-link").forEach((button) => button.classList.toggle("selected", button.dataset.concept === selectedConcept));
  document.querySelector("#practice-dot").style.display = session?.current ? "block" : "none";
  renderLessonNav();
  if (page === "settings") app.innerHTML = settingsPage();
  else if (page === "methodology") app.innerHTML = methodologyPage();
  else if (page === "learn") app.innerHTML = lessonPage();
  else if (page === "practice") app.innerHTML = practicePage();
  else if (page === "progress") app.innerHTML = session ? progressPage() : onboardingPage();
  else if (page === "review") app.innerHTML = session ? reviewPage() : onboardingPage();
  else app.innerHTML = session ? homePage() : onboardingPage();
  if (page === "practice") armQuestionTimer();
  if (page === "settings") {
    const keyState = document.querySelector("#ai-key-state");
    if (keyState) keyState.textContent = settings.api_key_configured ? `Key saved on this device · ${escapeHtml(settings.model)}` : "No OpenRouter key saved yet";
  }
  refreshAccountBadge();
}

function onboardingPage() {
  return `<section class="onboarding"><div class="onboarding-card">
    <div class="onboarding-icon">{ }</div><p class="eyebrow">A small Python learning lab</p>
    <h1>Read code. Spot the pattern. Get better.</h1>
    <p>HookCode turns Python into short, distinct practice moments. Start with the basics, get an explanation after every answer, and move up as you build a streak.</p>
    <div class="onboarding-points"><span>8 Python topics</span><span>96 built-in questions</span><span>3 difficulty levels</span><span>Saved on this device</span></div>
    <button class="button" data-action="start">Start my learning path <span>→</span></button>
    <p class="meta-small" style="margin:14px 0 0;color:#8d9991;font-size:10px">OpenRouter practice, Python runner, and cloud sync are optional.</p>
  </div></section>`;
}

function renderLessonNav() {
  if (!lessonNav) return;
  lessonNav.innerHTML = lessons.map((lesson, index) => {
    const stats = session?.lessons?.find((item) => item.id === lesson.id) || lesson;
    return `<button class="lesson-link ${lesson.id === selectedConcept ? "selected" : ""}" data-concept="${escapeHtml(lesson.id)}">
      <span class="lesson-number">${String(index + 1).padStart(2, "0")}</span><span>${escapeHtml(lesson.title)}</span>
      ${stats.attempted ? `<span class="lesson-completion">${Math.min(100, Math.round(stats.attempted / 12 * 100))}%</span>` : ""}
    </button>`;
  }).join("");
  document.querySelector("#lesson-count").textContent = String(lessons.length).padStart(2, "0");
}

function homePage() {
  const todayCount = session.history.filter((item) => isToday(item.created_at)).length;
  const nextLesson = getLesson(selectedConcept);
  const metrics = [
    ["Questions answered", session.attempts, "Across your learning path", "↗"],
    ["Accuracy", `${session.accuracy}%`, "Correct on first response", "◎"],
    ["Learning streak", session.streak, "Correct answers in a row", "✦"],
    ["HookCode points", session.xp, "Earn 10 for a correct answer", "✷"],
  ];
  return `<div class="page-heading"><div><p class="eyebrow">Your personal Python lab</p><h1>Good to see you back.</h1><p>Small reps. Clear explanations. A progress trail that’s yours.</p></div><button class="button" data-action="continue">${session.current ? "Continue learning" : "Choose a lesson"} <span>→</span></button></div>
    <section class="hero-grid">
      <article class="welcome-card"><p class="eyebrow">Keep your momentum</p><h1>${session.current ? `Next up: ${escapeHtml(nextLesson?.title || "Python practice")}` : "Your learning path is ready."}</h1><p>${session.current ? escapeHtml(nextLesson?.objective || "Pick up where you left off and keep moving.") : "Choose a topic from the sidebar to open a lesson and practice."}</p><button class="button" data-action="continue">${session.current ? "Pick up where I left off" : "Explore lessons"} <span>→</span></button></article>
      <article class="daily-card"><div class="daily-top"><span>TODAY'S PRACTICE</span><span class="daily-icon">✦</span></div><div><h2>${todayCount}<small style="font:500 13px var(--sans);color:#809086"> / 5</small></h2><p>questions answered today</p><div class="daily-track"><span style="width:${Math.min(100, todayCount / 5 * 100)}%"></span></div><p>${todayCount >= 5 ? "Daily rhythm complete. Nice work." : `${5 - todayCount} more ${5 - todayCount === 1 ? "question" : "questions"} to hit today's goal.`}</p></div></article>
    </section>
    <section class="metric-grid">${metrics.map(([label, value, foot, icon]) => `<article class="metric-card"><div class="metric-label"><span>${label}</span><span>${icon}</span></div><div class="metric-value">${value}</div><div class="metric-foot">${foot}</div></article>`).join("")}</section>
    <div class="section-head"><h2>Your Python curriculum</h2><button data-view="learn">Browse lessons →</button></div>
    <section class="course-grid">${lessons.map((lesson, index) => courseCard(lesson, index)).join("")}</section>
    <section class="below-grid"><article class="panel panel-pad"><div class="section-head"><h2>Pick up a concept</h2><button data-view="practice">Go to practice →</button></div><div class="quick-list">${["variables", "if_else", "for_loops"].map((id, i) => { const lesson = getLesson(id); return `<div class="quick-row"><div class="quick-icon">${["x=", "↳", "⟳"][i]}</div><div><strong>${escapeHtml(lesson?.title || id)}</strong><small>${escapeHtml(lesson?.objective || "Python fundamentals")}</small></div><button data-concept="${id}">Open</button></div>`; }).join("")}</div></article>
      <article class="panel panel-pad"><div class="section-head"><h2>Last 7 days</h2><button data-view="progress">See progress →</button></div>${activityChart(session.history, 7)}</article></section>`;
}

function courseCard(lesson, index) {
  const stats = session.lessons.find((item) => item.id === lesson.id) || lesson;
  const percent = Math.min(100, Math.round(stats.attempted / 12 * 100));
  const status = percent === 100 ? "Complete" : stats.attempted ? "In progress" : index === 0 ? "Start here" : "Up next";
  return `<button class="course-card" data-concept="${escapeHtml(lesson.id)}"><div class="course-top"><span class="course-num">TOPIC ${String(index + 1).padStart(2, "0")}</span><span class="course-state ${stats.attempted ? "active" : ""}">${status}</span></div><h3>${escapeHtml(lesson.title)}</h3><p>${escapeHtml(lesson.objective)}</p><div class="course-progress"><div class="daily-track"><span style="width:${percent}%"></span></div><small>${stats.attempted}/12</small></div></button>`;
}

function lessonPage() {
  const lesson = getLesson(selectedConcept);
  if (!lesson) return onboardingPage();
  const detail = lessonDetail?.id === selectedConcept ? lessonDetail : null;
  const stats = session?.lessons?.find((item) => item.id === selectedConcept) || lesson;
  const levels = ["starter", "core", "challenge"];
  const currentLevel = session?.selected_concept === selectedConcept ? session.difficulty : "starter";
  return `<div class="page-heading"><div><p class="eyebrow">Python foundations · topic ${String(lessons.findIndex((item) => item.id === selectedConcept) + 1).padStart(2, "0")}</p><h1>${escapeHtml(lesson.title)}</h1><p>${escapeHtml(lesson.objective)}</p></div><button class="button" data-action="begin-lesson" data-concept="${escapeHtml(selectedConcept)}">${stats.attempted ? "Continue this lesson" : "Start this lesson"} <span>→</span></button></div>
    <div class="lesson-layout"><article class="panel lesson-main"><div class="lesson-hero"><div><p class="eyebrow">Core idea</p><p class="lesson-objective">${escapeHtml(lesson.objective)}</p></div><div class="lesson-visual">${escapeHtml(codeGlyph(selectedConcept))}</div></div>
      <h2 style="font-size:18px">A quick example</h2>${detail ? `<pre class="code-block">${formatCode(detail.example_code)}</pre><div class="example-output"><span class="eyebrow">OUTPUT</span><pre class="code-block" style="margin-top:6px;padding:11px 14px">${escapeHtml(detail.example_output)}</pre></div><div class="concept-copy"><section class="concept-note"><h3>Why this works</h3><p>${escapeHtml(detail.explanation)}</p></section><section class="concept-note"><h3>Remember this</h3><p>${escapeHtml(detail.insight)}</p></section></div>` : `<p style="color:#87938c;font-size:11px">Loading this lesson's worked example…</p>`}
      <div class="concept-copy"><section class="concept-note"><h3>How you’ll practice</h3><p>Trace code, connect it to a familiar idea, identify the rule, then complete a small code fragment.</p></section><section class="concept-note"><h3>Your progress</h3><p>${stats.attempted} questions tried · ${stats.correct} correct · ${Math.min(100, Math.round(stats.attempted / 12 * 100))}% of this topic’s question bank.</p></section></div>
    </article><aside class="panel lesson-rail"><h3>Three difficulty steps</h3>${levels.map((level, index) => `<div class="level-row"><span class="level-dot ${level === currentLevel ? "active" : ""}"></span><div><strong>${level}</strong><small>${["Learn the basic pattern", "Combine ideas in context", "Trace a less obvious case"][index]}</small></div><span>${index + 1}/3</span></div>`).join("")}<div class="rail-divider"></div><p style="margin-bottom:12px">Your next question adapts as you answer. Three correct in a row moves you up; two misses give the next question a gentler step.</p><button class="button" style="width:100%" data-action="begin-lesson" data-concept="${escapeHtml(selectedConcept)}">Practice this topic →</button></aside></div>`;
}

function practicePage() {
  if (!session) return onboardingPage();
  const question = pending?.question || activeVariant || session.current;
  if (!question) return `<div class="empty-state"><div><strong>You’ve explored this lesson.</strong><p>Pick another topic from the sidebar to keep going.</p><button class="button" data-view="learn">Choose a lesson</button></div></div>`;
  const variant = Boolean(activeVariant && !pending);
  const qKey = pending ? `pending-${pending.question.id}` : question.id;
  if (qKey !== lastQuestionKey) { questionStartedAt = Date.now(); lastQuestionKey = qKey; }
  const topicStats = session.lessons.find((item) => item.id === question.concept_id) || { attempted: 0 };
  const statsPercent = Math.min(100, Math.round((topicStats.attempted / 12) * 100));
  const selectedIdx = pending?.selectedIndex;
  return `<div class="page-heading"><div><p class="eyebrow">Practice · ${escapeHtml(question.concept_title)}</p><h1>${pending ? "Take a moment with that answer." : variant ? "A fresh AI remix." : "One question at a time."}</h1><p>${pending ? "Read the explanation, keep the insight, then carry on." : "No timer pressure. Every answer gets a clear explanation."}</p></div><button class="button secondary" data-view="learn">Lesson notes</button></div>
    <div class="practice-shell"><div class="question-column">
      ${pending ? feedbackCard(pending.feedback, pending.reveal) : ""}
      <section class="panel question-card"><div class="practice-topline"><div class="question-tags"><span class="tag">${escapeHtml(question.format_label || (variant ? "AI remix" : formatName(question.format)))}</span><span class="tag difficulty-${escapeHtml((question.difficulty || session.difficulty).toLowerCase())}">${escapeHtml(question.difficulty || session.difficulty)}</span>${variant ? `<span class="tag">AI written</span>` : ""}</div><span class="tag">${escapeHtml(question.concept_title)}</span></div>
        <h1>${escapeHtml(question.prompt)}</h1><p class="question-objective">${escapeHtml(question.objective || getLesson(question.concept_id)?.objective || "")}</p>
        ${question.analogy ? `<div class="analogy-box">${escapeHtml(question.analogy)}</div>` : ""}
        ${question.code?.length ? `<pre class="code-block question-code">${formatCode(question.code)}</pre>` : ""}
        <div class="options">${question.options.map((option, index) => {
          const correct = pending && option === pending.feedback.correct_answer;
          const chosen = pending && index === selectedIdx;
          return `<button class="option-button ${correct ? "correct-reveal" : ""} ${chosen && !pending.feedback.correct ? "selected" : ""}" data-option="${index}" ${pending ? "disabled" : ""}><span class="option-key">${String.fromCharCode(65 + index)}</span><span>${escapeHtml(option)}</span></button>`;
        }).join("")}</div>
        ${pending ? `<div class="question-footer"><span class="keyboard-hint">Answer recorded in your attempt history.</span><button class="button" data-action="next">Next question <span>→</span></button></div>` : `<div class="question-footer"><span class="keyboard-hint">Tip: press 1, 2, or 3 to choose.</span>${variant ? `<span class="keyboard-hint">Generated by ${escapeHtml(activeVariant.generated_by || "OpenRouter")}</span>` : `<span class="keyboard-hint">This card won’t repeat in this learning path.</span>`}</div>`}
      </section>
      ${!pending && question.code?.length ? runnerCard(question) : ""}
      ${!pending ? aiRemixCard(question.concept_id) : ""}
    </div>
    <aside class="practice-rail"><section class="panel rail-card"><h3>Your session</h3><div class="progress-ring-wrap"><div class="progress-ring" style="--p:${statsPercent}%"><b>${statsPercent}%</b></div><div class="ring-copy"><strong>${topicStats.attempted} <small style="font:500 11px var(--sans);color:#8b9690">/ 12</small></strong><small>questions tried in this topic</small></div></div><div class="next-level"><span>Starter → Challenge</span><span>${session.difficulty}</span></div><div class="daily-track"><span style="width:${Math.min(100, session.streak / 3 * 100)}%"></span></div><p style="margin-top:8px">${session.streak ? `${session.streak} correct in a row` : "Build a 3-answer streak to level up"}</p></section>
      <section class="panel rail-card"><h3>Lesson snapshot</h3><p>${escapeHtml(getLesson(question.concept_id)?.objective || "")} </p><button class="subtle-link" style="padding:9px 0 0" data-action="open-lesson" data-concept="${escapeHtml(question.concept_id)}">Review the lesson notes →</button></section>
      <section class="panel rail-card"><h3>Progress points</h3><div class="progress-ring-wrap"><div class="daily-icon">✦</div><div class="ring-copy"><strong>${session.xp} XP</strong><small>+10 correct · +3 for showing up</small></div></div></section>
    </aside></div>`;
}

function feedbackCard(feedback, reveal) {
  return `<section class="feedback-card ${feedback.correct ? "" : "incorrect"}"><div class="feedback-title"><span class="feedback-emoji">${reveal.icon}</span><h2>${feedback.correct ? "That’s right." : "Good attempt. Here’s the pattern."}</h2><span class="reveal-chip">${reveal.icon} ${escapeHtml(reveal.title)}</span></div>
    <p>${escapeHtml(feedback.explanation)}</p>${!feedback.correct && feedback.correction ? `<p><strong>Look again:</strong> ${escapeHtml(feedback.correction)}</p>` : ""}<div class="feedback-insight"><span>↳</span><span>${escapeHtml(feedback.insight)} <strong>+${feedback.xp_earned} XP</strong></span></div></section>`;
}

function runnerCard(question) {
  return `<section class="panel runner-card"><div class="runner-head"><strong>Try the code</strong><small>Python 3 · runs in your browser</small></div><textarea class="runner-editor" id="runner-code" aria-label="Python code to run">${escapeHtml(question.code.join("\n"))}</textarea><pre class="runner-output" id="runner-output" aria-live="polite"></pre><div class="runner-actions"><small>Imports and browser access are disabled.</small><div><button class="button ghost small" data-action="unload-python">Unload</button> <button class="button small" data-action="run-python">▶ Run code</button></div></div></section>`;
}

function aiRemixCard(conceptId) {
  if (!settings.api_key_configured) return `<button class="ai-remix" data-action="open-settings"><strong>✦ Add an AI remix</strong><small>Save an OpenRouter key in Settings to prefetch a new question in the background.</small></button>`;
  const ready = cachedVariant?.concept_id === conceptId;
  return `<button class="ai-remix" data-action="${ready ? "use-ai" : "retry-ai"}" ${aiLoading ? "disabled" : ""}><strong>${ready ? "✦ Your AI remix is ready" : aiLoading ? "↻ Writing a fresh question…" : "✦ Prefetch a fresh AI remix"}</strong><small>${ready ? "Already cached for a quick start. Your built-in question stays saved." : "Generated in the background so it doesn’t hold up the lesson."}</small></button>`;
}

function progressPage() {
  return `<div class="page-heading"><div><p class="eyebrow">Your learning data</p><h1>Progress, in your own time.</h1><p>Every number below comes from your saved attempts on this device or synced account.</p></div><button class="button secondary" data-view="review">Review attempts</button></div>
    <section class="stats-grid">${[["Questions answered", session.attempts], ["Accuracy", `${session.accuracy}%`], ["Current streak", session.streak], ["Points earned", `${session.xp} XP`]].map(([label, value]) => `<article class="metric-card"><div class="metric-label"><span>${label}</span></div><div class="metric-value">${value}</div><div class="metric-foot">Personal practice record</div></article>`).join("")}</section>
    <div class="progress-layout"><article class="panel panel-pad chart-panel"><div class="section-head"><h2>Practice rhythm</h2><span class="tag">LAST 7 DAYS</span></div>${activityChart(session.history, 7)}</article><article class="panel panel-pad"><div class="section-head"><h2>Topic mastery</h2><span class="tag">${lessons.length} TOPICS</span></div><div class="mastery-list">${session.lessons.map((item) => `<div class="mastery-row"><strong>${escapeHtml(item.title)}</strong><div class="daily-track"><span style="width:${Math.min(100, Math.round(item.attempted / 12 * 100))}%"></span></div><small>${item.attempted}/12</small></div>`).join("")}</div></article></div>
    <article class="panel panel-pad" style="margin-top:14px"><div class="section-head"><h2>What your stats mean</h2><span class="tag">PERSONAL · DESCRIPTIVE</span></div><p style="margin:0;color:#728077;font-size:11px">Accuracy is correct first responses divided by your recorded answers. Topic progress counts unique questions attempted out of 12. These are learning records, not a diagnosis or a measure of attention.</p></article>`;
}

function reviewPage() {
  if (!session.history.length) return `<div class="page-heading"><div><p class="eyebrow">Attempt history</p><h1>Your practice log.</h1><p>Every answer will appear here with the topic, format, and time you spent.</p></div></div><section class="panel empty-state"><div><strong>No attempts yet.</strong><p>Start a short practice set and this page will fill in as you go.</p><button class="button" data-action="continue">Start practicing</button></div></section>`;
  return `<div class="page-heading"><div><p class="eyebrow">Attempt history · ${session.history.length} saved</p><h1>Your practice log.</h1><p>Each answer is recorded so you can revisit the pattern behind it.</p></div><button class="button secondary" data-action="export-history">Export CSV</button></div>
    <section class="panel history-table-wrap"><table class="history-table"><thead><tr><th>RESULT</th><th>TOPIC</th><th>DIFFICULTY</th><th>QUESTION TYPE</th><th>TIME</th><th>DATE</th></tr></thead><tbody>${session.history.map((row) => `<tr><td><span class="result-badge ${row.correct ? "good" : "bad"}">${row.correct ? "Correct" : "Missed"}</span></td><td>${escapeHtml(row.concept_title)}</td><td>${escapeHtml(row.difficulty)}</td><td>${escapeHtml(formatName(row.format))}</td><td>${formatDuration(row.duration_ms)}</td><td>${formatDate(row.created_at)}</td></tr>`).join("")}</tbody></table></section>`;
}

function methodologyPage() {
  return `<div class="page-heading"><div><p class="eyebrow">How HookCode works</p><h1>The method behind the practice.</h1><p>Transparent rules, built-in examples, and a clear line between product stats and research evidence.</p></div></div>
    <div class="method-grid"><article class="panel method-copy"><p class="eyebrow">Difficulty progression · difficulty-v1</p><h2>Practice moves with your answers.</h2><p>HookCode uses your answer history to choose the difficulty of the next unseen card. It does not infer attention, emotion, or ability from behavior.</p><ul><li>Three correct answers in a row move the next unseen question up one level.</li><li>Two misses in a row move the next unseen question down one level.</li><li>Each topic has a local bank of 12 cards: four question formats across three difficulty levels.</li><li>Served question IDs are recorded, so revisiting the app does not replay a question in the same path.</li></ul><p>AI remixes are optional and may contain mistakes. Each includes an explanation; compare it with the built-in lesson.</p></article>
      <article class="panel method-copy"><p class="eyebrow">Synthetic mechanism check · rules-v1</p><h2>A fixed model comparison.</h2><p>This fixed-seed simulator illustrates the earlier format-switching assumption with synthetic learners. It does not evaluate the current difficulty progression or estimate user outcomes.</p><button class="button secondary" data-action="run-sim">Run the mechanism check</button><div id="sim-result" class="sim-result">${simReport ? simulatorHtml(simReport) : ""}</div></article></div>`;
}

function simulatorHtml(report) {
  return `<div class="sim-score"><div><small>ADAPTIVE</small><strong>${Number(report.adaptive_percent).toFixed(1)}%</strong><small>${report.adaptive_correct} / ${report.learners} synthetic learners</small></div><div><small>FIXED FORMAT</small><strong>${Number(report.fixed_percent).toFixed(1)}%</strong><small>${report.fixed_correct} / ${report.learners} synthetic learners</small></div></div><p style="color:#6e7b73;font-size:10px">${escapeHtml(report.assumption)}</p><div class="disclaimer">${escapeHtml(report.limitation)} This is a mechanism illustration, not evidence of learning outcomes.</div>`;
}

function settingsPage() {
  const url = escapeHtml(supabaseConfig.url || "");
  const key = escapeHtml(supabaseConfig.key || "");
  const signedIn = Boolean(supabaseSession?.access_token);
  return `<div class="page-heading"><div><p class="eyebrow">Your app, your preferences</p><h1>Settings & connections.</h1><p>AI generation is optional. Local lessons, practice, and history work without any keys.</p></div></div>
    <div class="settings-grid"><section class="panel settings-panel"><p class="eyebrow">AI question remixes</p><h2>OpenRouter</h2><p>The key is saved by the Rust app in a private config file on this device. It is never sent to browser code.</p><form id="ai-settings-form"><div class="field"><label for="openrouter-key">API key</label><input id="openrouter-key" name="api_key" type="password" autocomplete="new-password" placeholder="${settings.api_key_configured ? "Saved · enter a new key to replace" : "Paste your OpenRouter key"}" /><small id="ai-key-state">${settings.api_key_configured ? `Key saved on this device · ${escapeHtml(settings.model)}` : "No OpenRouter key saved yet"}</small></div><div class="field"><label for="openrouter-model">Model or router</label><input id="openrouter-model" name="model" value="${escapeHtml(settings.model)}" placeholder="openrouter/free" /><small>Use <code>openrouter/free</code> or a model ID available to your account.</small></div><div class="form-actions"><button class="button" type="submit">Save AI settings</button><button class="button secondary" type="button" data-action="clear-ai-key">Remove saved key</button></div><div id="ai-status" class="status-line" aria-live="polite"></div></form><div class="security-note">The key is stored in <code>~/.config/hookcode/settings.json</code> with user-only file permissions. Use a key with limited credits and rotate it if you share this device.</div></section>
      <section class="panel settings-panel"><p class="eyebrow">Optional cloud backup</p><h2>Supabase sync</h2><p>Sign in to sync attempt history across devices. Guest practice stays local until you choose to sign in.</p><form id="supabase-config-form"><div class="field"><label for="supabase-url">Project URL</label><input id="supabase-url" name="url" value="${url}" placeholder="https://your-project.supabase.co" autocomplete="url" /></div><div class="field"><label for="supabase-key">Publishable / anon key</label><input id="supabase-key" name="key" value="${key}" type="password" autocomplete="off" placeholder="sb_publishable_… or legacy anon key" /><small>Never paste a service-role or secret key here.</small></div><button class="button secondary" type="submit">Save Supabase connection</button><div id="supabase-config-status" class="status-line" aria-live="polite"></div></form>
      ${signedIn ? `<div class="rail-divider"></div><p class="eyebrow">SIGNED IN</p><h3 style="font-size:14px;margin-bottom:12px">${escapeHtml(supabaseSession.user?.email || "Supabase account")}</h3><div class="form-actions"><button class="button" data-action="sync-cloud">Sync now</button><button class="button danger" data-action="signout">Sign out</button></div><div id="sync-status" class="status-line" aria-live="polite"></div>` : `<div class="rail-divider"></div><form id="auth-form"><p class="eyebrow">YOUR ACCOUNT</p><div class="field"><label for="auth-email">Email</label><input id="auth-email" name="email" type="email" required autocomplete="email" placeholder="you@example.com" /></div><div class="field"><label for="auth-password">Password</label><input id="auth-password" name="password" type="password" required minlength="8" autocomplete="current-password" placeholder="At least 8 characters" /></div><div class="form-actions"><button class="button" type="submit" data-auth="signin">Sign in & sync</button><button class="button secondary" type="submit" data-auth="signup">Create account</button></div><div id="auth-status" class="status-line" aria-live="polite"></div><div class="security-note">Apply <code>supabase/migrations/001_hookcode_attempts.sql</code> in your project’s SQL editor before syncing. Email confirmation may be required by your Supabase Auth settings.</div></form>`}</section>
      <section class="panel settings-panel"><p class="eyebrow">Learning preferences</p><h2>On this device</h2><p>Your local history is kept in the HookCode SQLite file. It resumes automatically after restart.</p><div class="quick-list"><div class="quick-row"><div class="quick-icon">▤</div><div><strong>${session?.attempts ?? 0} saved attempts</strong><small>${session ? `${session.accuracy}% accuracy · ${session.xp} XP` : "Start a learning path to begin"}</small></div></div><div class="quick-row"><div class="quick-icon">↻</div><div><strong>Question variety</strong><small>96 built-in cards, no repeats within your learning path</small></div></div></div><div class="form-actions"><button class="button secondary" data-action="continue">Return to my learning path</button></div></section>
      <section class="panel settings-panel"><p class="eyebrow">About your data</p><h2>Local first.</h2><p>Lessons, attempts, and your progress stay on this computer unless you configure Supabase and sign in. OpenRouter receives only a topic, learning objective, and format for its generated remix.</p><p style="color:#87938c;font-size:10px">The browser runner loads Python only when you click Run. It runs in a worker, has a short time limit, and blocks imports and browser APIs. It is an educational sandbox, not a general-purpose Python environment.</p></section></div>`;
}

function activityChart(history, days) {
  const counts = Array.from({ length: days }, (_, index) => {
    const date = new Date(); date.setHours(0, 0, 0, 0); date.setDate(date.getDate() - (days - 1 - index));
    const count = history.filter((attempt) => sameDay(attempt.created_at, date)).length;
    return { date, count };
  });
  const max = Math.max(1, ...counts.map((x) => x.count));
  if (!history.length) return `<div class="empty-chart">Your answered questions will appear here.</div>`;
  const cls = days > 4 ? "chart-bars" : "mini-chart";
  return `<div class="${cls}">${counts.map((item) => `<div class="${days > 4 ? "chart-col" : "mini-bar"}"><span style="height:${Math.max(5, item.count / max * (days > 4 ? 120 : 80))}px" title="${item.count} attempts"></span><small>${item.date.toLocaleDateString(undefined, { weekday: "short" })}</small></div>`).join("")}</div>`;
}

function handleClick(event) {
  const viewButton = event.target.closest("[data-view]");
  if (viewButton) { navigate(viewButton.dataset.view); return; }
  const option = event.target.closest("[data-option]");
  if (option) { submitAnswer(Number(option.dataset.option)); return; }
  const action = event.target.closest("[data-action]");
  if (action) {
    const name = action.dataset.action;
    if (name === "start") startLearning();
    else if (name === "continue") continueLearning();
    else if (name === "begin-lesson") beginLesson(action.dataset.concept);
    else if (name === "next") continueAfterAnswer();
    else if (name === "run-sim") runSimulator();
    else if (name === "run-python") runPython();
    else if (name === "unload-python") unloadPython();
    else if (name === "open-settings") navigate("settings");
    else if (name === "use-ai") useAiVariant();
    else if (name === "retry-ai") prefetchVariant(true);
    else if (name === "clear-ai-key") clearAiKey();
    else if (name === "sync-cloud") syncCloud(true).catch((error) => toast(error.message, true));
    else if (name === "signout") signOut();
    else if (name === "export-history") exportHistory();
    else if (name === "open-lesson") openLesson(action.dataset.concept);
    return;
  }
  const lessonButton = event.target.closest("[data-concept]");
  if (lessonButton) openLesson(lessonButton.dataset.concept);
}

async function handleSubmit(event) {
  const form = event.target;
  if (form.id === "ai-settings-form") {
    event.preventDefault();
    const data = new FormData(form);
    const status = document.querySelector("#ai-status");
    setStatus(status, "Saving settings…");
    try {
      settings = await apiPut("/api/settings", { api_key: data.get("api_key"), model: data.get("model") });
      form.querySelector("[name=api_key]").value = "";
      render();
      setStatus(document.querySelector("#ai-status"), settings.api_key_configured ? "Saved. The next AI remix will prefetch in the background." : "Saved. Add a valid key to enable remixes.");
      prefetchVariant(true);
    } catch (error) { setStatus(status, error.message, true); }
  } else if (form.id === "supabase-config-form") {
    event.preventDefault();
    const data = new FormData(form);
    const url = String(data.get("url") || "").trim().replace(/\/$/, "");
    const key = String(data.get("key") || "").trim();
    try {
      const parsed = new URL(url);
      if (parsed.protocol !== "https:" && parsed.hostname !== "localhost" && parsed.hostname !== "127.0.0.1") throw new Error("Use the HTTPS URL from your Supabase project settings.");
      if (!key) throw new Error("Paste the project publishable or anon key.");
      supabaseConfig = { url, key };
      localStorage.setItem("hookcode_supabase_config", JSON.stringify(supabaseConfig));
      setStatus(document.querySelector("#supabase-config-status"), "Connection saved on this device. You can now sign in.");
    } catch (error) { setStatus(document.querySelector("#supabase-config-status"), error.message, true); }
  } else if (form.id === "auth-form") {
    event.preventDefault();
    const submitter = event.submitter;
    const mode = submitter?.dataset.auth || authMode;
    const data = new FormData(form);
    authUser(mode, String(data.get("email") || "").trim(), String(data.get("password") || ""));
  }
}

function handleShortcut(event) {
  if (page !== "practice" || pending || event.altKey || event.ctrlKey || event.metaKey) return;
  if (event.target.matches("input,textarea,select")) return;
  const key = Number(event.key);
  if (key >= 1 && key <= 3) submitAnswer(key - 1);
}

function navigate(nextPage) {
  page = nextPage;
  setSidebar(false);
  if (nextPage === "learn" && !detailCache.has(selectedConcept)) loadLessonDetail(selectedConcept);
  render();
}

function openLesson(conceptId) {
  selectedConcept = conceptId;
  page = "learn";
  lessonDetail = detailCache.get(conceptId) || null;
  setSidebar(false);
  render();
  if (session && session.selected_concept !== conceptId) {
    apiPost("/api/practice/select", { learner_id: session.learner_id, concept_id: conceptId })
      .then((data) => { session = data; cachedVariant = null; activeVariant = null; pending = null; render(); prefetchVariant(); })
      .catch((error) => toast(error.message, true));
  } else {
    loadLessonDetail(conceptId);
    restoreCachedVariant();
    prefetchVariant();
  }
}

async function loadLessonDetail(conceptId) {
  try {
    const detail = await apiGet(`/api/lesson?concept_id=${encodeURIComponent(conceptId)}`);
    detailCache.set(conceptId, detail);
    if (selectedConcept === conceptId) { lessonDetail = detail; if (page === "learn") render(); }
  } catch (error) { toast(error.message, true); }
}

async function startLearning() {
  try {
    session = await apiPost("/api/practice/start", {});
    localStorage.setItem("hookcode_learner_id", session.learner_id);
    selectedConcept = session.selected_concept;
    page = "practice";
    pending = null; activeVariant = null;
    render();
    prefetchVariant();
  } catch (error) { toast(error.message, true); }
}

async function continueLearning() {
  if (!session) return startLearning();
  page = session.current ? "practice" : "learn";
  render();
}

async function beginLesson(conceptId) {
  try {
    if (!session) {
      session = await apiPost("/api/practice/start", {});
      localStorage.setItem("hookcode_learner_id", session.learner_id);
    }
    if (session.selected_concept !== conceptId) {
      session = await apiPost("/api/practice/select", { learner_id: session.learner_id, concept_id: conceptId });
    } else {
      session = await apiGet(`/api/practice/resume?learner_id=${encodeURIComponent(session.learner_id)}`);
    }
    selectedConcept = conceptId; pending = null; activeVariant = null; page = "practice";
    render(); prefetchVariant();
  } catch (error) { toast(error.message, true); }
}

async function submitAnswer(optionIndex) {
  if (!session || pending) return;
  const question = activeVariant || session.current;
  if (!question || optionIndex < 0 || optionIndex >= question.options.length) return;
  const duration = Math.min(600_000, Math.max(0, Date.now() - questionStartedAt));
  try {
    const feedback = activeVariant
      ? await apiPost("/api/practice/variant/answer", { learner_id: session.learner_id, variant_id: activeVariant.variant_id, option_index: optionIndex, duration_ms: duration })
      : await apiPost("/api/practice/answer", { learner_id: session.learner_id, card_id: question.id, option_index: optionIndex, duration_ms: duration });
    pending = { question, feedback, selectedIndex: optionIndex, reveal: randomReveal() };
    updateLocalProgress(feedback);
    syncOneAttempt(feedback.attempt).catch((error) => setSyncError(error.message));
    if (activeVariant) {
      localStorage.removeItem(variantStorageKey(session.learner_id, activeVariant.concept_id));
      markAiAttempted(activeVariant.concept_id);
    }
    render();
  } catch (error) { toast(error.message, true); }
}

function updateLocalProgress(feedback) {
  session.xp = (session.xp || 0) + feedback.xp_earned;
  session.streak = feedback.streak;
  session.attempts += 1;
  session.correct += feedback.correct ? 1 : 0;
  session.accuracy = Math.round(session.correct / session.attempts * 100);
  session.difficulty = feedback.difficulty;
  session.history.unshift(feedback.attempt);
  const row = session.lessons.find((item) => item.id === feedback.attempt.concept_id);
  if (row) { row.attempted += 1; row.correct += feedback.correct ? 1 : 0; }
}

async function continueAfterAnswer() {
  if (!session) return;
  try {
    pending = null; activeVariant = null;
    session = await apiGet(`/api/practice/resume?learner_id=${encodeURIComponent(session.learner_id)}`);
    selectedConcept = session.selected_concept;
    page = "practice";
    render();
    prefetchVariant();
  } catch (error) { toast(error.message, true); }
}

function randomReveal() {
  const roll = Math.random();
  if (roll < 0.46) return reveals[0];
  if (roll < 0.76) return reveals[1];
  if (roll < 0.92) return reveals[2];
  return reveals[3];
}

async function loadSettings() {
  try { settings = await apiGet("/api/settings"); } catch { /* local lessons remain usable */ }
}

function variantStorageKey(learnerId, conceptId) { return `hookcode_ai_variant:${learnerId}:${conceptId}`; }
function aiAttemptedKey(learnerId, conceptId) { return `hookcode_ai_used:${learnerId}:${conceptId}`; }
function wasAiAttempted(conceptId) { return session && localStorage.getItem(aiAttemptedKey(session.learner_id, conceptId)) === "1"; }
function markAiAttempted(conceptId) { if (session) localStorage.setItem(aiAttemptedKey(session.learner_id, conceptId), "1"); }

async function restoreCachedVariant() {
  if (!session) return;
  const conceptId = session.selected_concept;
  if (wasAiAttempted(conceptId)) { cachedVariant = null; return; }
  const saved = readJson(variantStorageKey(session.learner_id, conceptId), null);
  cachedVariant = saved?.concept_id === conceptId ? saved : null;
  if (cachedVariant && page === "practice") render();
}

async function prefetchVariant(force = false) {
  if (!session || !settings.api_key_configured || aiLoading) return;
  const conceptId = session.selected_concept;
  if (!force && (wasAiAttempted(conceptId) || cachedVariant?.concept_id === conceptId)) return;
  const saved = readJson(variantStorageKey(session.learner_id, conceptId), null);
  if (!force && saved?.concept_id === conceptId) { cachedVariant = saved; if (page === "practice") render(); return; }
  aiLoading = true;
  if (page === "practice") render();
  try {
    const variant = await apiPost("/api/practice/variant", { learner_id: session.learner_id, format: "predict" });
    variant.variant_id = variant.id;
    variant.difficulty = session.difficulty;
    variant.format_label = "AI remix";
    variant.objective = getLesson(conceptId)?.objective || "";
    cachedVariant = variant;
    localStorage.setItem(variantStorageKey(session.learner_id, conceptId), JSON.stringify(variant));
  } catch (error) {
    if (force) toast(error.message, true);
  } finally {
    aiLoading = false;
    if (page === "practice") render();
    if (session?.selected_concept !== conceptId && settings.api_key_configured) prefetchVariant();
  }
}

function useAiVariant() {
  if (!cachedVariant || !session) return;
  activeVariant = { ...cachedVariant, variant_id: cachedVariant.variant_id || cachedVariant.id, difficulty: session.difficulty, format_label: "AI remix" };
  cachedVariant = null;
  render();
}

async function runSimulator() {
  try {
    simReport = await apiPost("/api/simulate", {});
    render();
  } catch (error) { toast(error.message, true); }
}

function runPython() {
  const code = document.querySelector("#runner-code")?.value || "";
  const output = document.querySelector("#runner-output");
  if (!output) return;
  if (code.length > 2000) { showRunnerOutput("Keep your code under 2,000 characters.", true); return; }
  clearTimeout(runnerIdleTimer);
  if (!runner) {
    try {
      runner = new Worker("/py-worker.mjs", { type: "module" });
      runner.onmessage = onRunnerMessage;
      runner.onerror = (event) => { terminateRunner(); showRunnerOutput(event.message || "Could not start the Python runtime. Check your connection and try again.", true); };
    } catch (error) { showRunnerOutput(error.message, true); return; }
  }
  runnerRequest += 1;
  const id = runnerRequest;
  output.textContent = "Loading the Python runtime…";
  output.classList.add("visible");
  runner.postMessage({ id, code });
  clearTimeout(runnerTimer);
  runnerTimer = setTimeout(() => {
    terminateRunner();
    showRunnerOutput("Stopped after 5 seconds. Shorten the loop and run it again.", true);
  }, 25_000);
}

function onRunnerMessage(event) {
  if (event.data.id !== runnerRequest) return;
  if (event.data.state === "loading") {
    showRunnerOutput("Loading Python once for this session…");
    return;
  }
  if (event.data.state === "running") {
    showRunnerOutput("Python is running…");
    clearTimeout(runnerTimer);
    runnerTimer = setTimeout(() => {
      terminateRunner();
      showRunnerOutput("Stopped after 5 seconds. Shorten the loop and run it again.", true);
    }, 5_000);
    return;
  }
  clearTimeout(runnerTimer);
  showRunnerOutput(event.data.error ? `Python error: ${event.data.error}` : (event.data.output || "(No output)"), Boolean(event.data.error));
  runnerIdleTimer = setTimeout(() => { terminateRunner(); }, 60_000);
}

function showRunnerOutput(text, isError = false) {
  const output = document.querySelector("#runner-output");
  if (!output) return;
  output.textContent = text;
  output.classList.add("visible");
  output.style.color = isError ? "#c44f53" : "#617269";
}

function terminateRunner() {
  clearTimeout(runnerTimer);
  clearTimeout(runnerIdleTimer);
  if (runner) runner.terminate();
  runner = null;
}
function unloadPython() { terminateRunner(); toast("Python runtime unloaded to free memory."); }

async function clearAiKey() {
  try {
    settings = await apiPut("/api/settings", { clear_key: true });
    cachedVariant = null;
    render();
    setStatus(document.querySelector("#ai-status"), "Saved OpenRouter key removed from this device.");
  } catch (error) { setStatus(document.querySelector("#ai-status"), error.message, true); }
}

function supabaseReady() {
  if (!supabaseConfig.url || !supabaseConfig.key) throw new Error("Save your Supabase project URL and publishable key in Settings first.");
}

async function authUser(mode, email, password) {
  const status = document.querySelector("#auth-status");
  try {
    supabaseReady();
    if (password.length < 8) throw new Error("Use a password with at least 8 characters.");
    setStatus(status, mode === "signup" ? "Creating your account…" : "Signing in…");
    const endpoint = mode === "signup" ? "/auth/v1/signup" : "/auth/v1/token?grant_type=password";
    const response = await fetch(`${supabaseConfig.url}${endpoint}`, {
      method: "POST", headers: { apikey: supabaseConfig.key, "Content-Type": "application/json" },
      body: JSON.stringify({ email, password }),
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(data.msg || data.message || data.error_description || "Supabase sign-in failed.");
    if (!data.access_token) {
      setStatus(status, "Account created. Check your email to confirm, then sign in.");
      return;
    }
    supabaseSession = makeAuthSession(data);
    localStorage.setItem("hookcode_supabase_session", JSON.stringify(supabaseSession));
    if (!session) {
      session = await apiPost("/api/practice/start", {});
      localStorage.setItem("hookcode_learner_id", session.learner_id);
    }
    setStatus(status, "Signed in. Merging your local history with your cloud history…");
    await syncCloud(false);
    page = "settings";
    render();
    toast("Account connected. Your practice history is syncing.");
  } catch (error) { setStatus(status, error.message, true); }
}

function makeAuthSession(data) {
  return {
    access_token: data.access_token,
    refresh_token: data.refresh_token,
    expires_at: Math.floor(Date.now() / 1000) + Number(data.expires_in || 3600),
    user: data.user || null,
  };
}

async function ensureFreshToken() {
  if (!supabaseSession?.access_token) throw new Error("Sign in to your Supabase account first.");
  if (supabaseSession.expires_at - Math.floor(Date.now() / 1000) > 90) return supabaseSession.access_token;
  const response = await fetch(`${supabaseConfig.url}/auth/v1/token?grant_type=refresh_token`, {
    method: "POST", headers: { apikey: supabaseConfig.key, "Content-Type": "application/json" },
    body: JSON.stringify({ refresh_token: supabaseSession.refresh_token }),
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok || !data.access_token) {
    supabaseSession = null; localStorage.removeItem("hookcode_supabase_session");
    throw new Error("Your cloud session expired. Sign in again in Settings.");
  }
  supabaseSession = makeAuthSession(data);
  localStorage.setItem("hookcode_supabase_session", JSON.stringify(supabaseSession));
  return supabaseSession.access_token;
}

async function supabaseRequest(path, options = {}) {
  supabaseReady();
  let token = await ensureFreshToken();
  const send = () => fetch(`${supabaseConfig.url}${path}`, {
    ...options,
    headers: { apikey: supabaseConfig.key, Authorization: `Bearer ${token}`, ...(options.headers || {}) },
  });
  let response = await send();
  if (response.status === 401 && supabaseSession?.refresh_token) {
    supabaseSession.expires_at = 0;
    token = await ensureFreshToken();
    response = await send();
  }
  const data = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(data.message || data.details || data.hint || "Supabase sync failed. Check the table migration and RLS policies.");
  return data;
}

function cloudRow(attempt) {
  return {
    user_id: supabaseSession.user.id,
    attempt_id: attempt.attempt_id,
    card_id: attempt.card_id,
    concept_id: attempt.concept_id,
    difficulty: attempt.difficulty,
    format: attempt.format,
    correct: Boolean(attempt.correct),
    duration_ms: Number(attempt.duration_ms || 0),
    created_at: toIso(attempt.created_at),
  };
}

async function syncOneAttempt(attempt) {
  if (!supabaseSession?.access_token || !attempt) return;
  const status = document.querySelector("#sync-status");
  setSyncIndicator("syncing");
  await supabaseRequest("/rest/v1/hookcode_attempts?on_conflict=user_id%2Cattempt_id", {
    method: "POST",
    headers: { "Content-Type": "application/json", Prefer: "resolution=merge-duplicates,return=minimal" },
    body: JSON.stringify([cloudRow(attempt)]),
  });
  setSyncIndicator("cloud");
  if (status) setStatus(status, "Latest attempt synced.");
}

async function syncCloud(showToast = false) {
  if (!session) throw new Error("Start a local learning path before syncing.");
  supabaseReady();
  if (!supabaseSession?.access_token) throw new Error("Sign in first to sync your attempts.");
  const status = document.querySelector("#sync-status");
  try {
    if (status) setStatus(status, "Uploading local attempts…");
    setSyncIndicator("syncing");
    const localRows = (session.history || []).map(cloudRow);
    for (let i = 0; i < localRows.length; i += 100) {
      await supabaseRequest("/rest/v1/hookcode_attempts?on_conflict=user_id%2Cattempt_id", {
        method: "POST",
        headers: { "Content-Type": "application/json", Prefer: "resolution=merge-duplicates,return=minimal" },
        body: JSON.stringify(localRows.slice(i, i + 100)),
      });
    }
    if (status) setStatus(status, "Fetching cloud history…");
    const remote = await supabaseRequest("/rest/v1/hookcode_attempts?select=attempt_id,card_id,concept_id,difficulty,format,correct,duration_ms,created_at&order=created_at.asc&limit=2000");
    const localIds = new Set((session.history || []).map((attempt) => attempt.attempt_id));
    const imports = remote.filter((attempt) => !localIds.has(attempt.attempt_id)).map((attempt) => ({
      attempt_id: attempt.attempt_id,
      card_id: attempt.card_id,
      concept_id: attempt.concept_id,
      difficulty: attempt.difficulty,
      format: attempt.format,
      correct: Boolean(attempt.correct),
      duration_ms: Number(attempt.duration_ms || 0),
      created_at: String(Math.floor(new Date(attempt.created_at).getTime() / 1000)),
    }));
    if (imports.length) session = await apiPost("/api/practice/import", { learner_id: session.learner_id, attempts: imports });
    else session = await apiGet(`/api/practice/resume?learner_id=${encodeURIComponent(session.learner_id)}`);
    for (let i = 0; i < (session.history || []).length; i += 100) {
      const batch = session.history.slice(i, i + 100).map(cloudRow);
      if (!batch.length) continue;
      await supabaseRequest("/rest/v1/hookcode_attempts?on_conflict=user_id%2Cattempt_id", {
        method: "POST", headers: { "Content-Type": "application/json", Prefer: "resolution=merge-duplicates,return=minimal" }, body: JSON.stringify(batch),
      });
    }
    setSyncIndicator("cloud");
    if (status) setStatus(status, `${session.history.length} attempts synced. Cloud history is merged with this device.`);
    render();
    if (showToast) toast("Practice history synced.");
  } catch (error) {
    setSyncIndicator("error");
    if (status) setStatus(status, error.message, true);
    throw error;
  }
}

async function signOut() {
  if (supabaseSession?.access_token) {
    fetch(`${supabaseConfig.url}/auth/v1/logout`, { method: "POST", headers: { apikey: supabaseConfig.key, Authorization: `Bearer ${supabaseSession.access_token}` } }).catch(() => {});
  }
  supabaseSession = null;
  localStorage.removeItem("hookcode_supabase_session");
  setSyncIndicator("local");
  render();
  toast("Signed out. Your local practice remains on this device.");
}

function exportHistory() {
  if (!session?.history?.length) return;
  const rows = [["attempt_id", "topic", "difficulty", "format", "correct", "duration_ms", "created_at"], ...session.history.map((item) => [item.attempt_id, item.concept_title, item.difficulty, item.format, item.correct, item.duration_ms, formatDate(item.created_at)])];
  const csv = rows.map((row) => row.map((value) => `"${String(value).replaceAll('"', '""')}"`).join(",")).join("\n");
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
  link.download = "hookcode-attempt-history.csv"; link.click(); URL.revokeObjectURL(link.href);
}

function setSidebar(open) {
  sidebar.classList.toggle("open", open);
  document.querySelector("#sidebar-scrim").classList.toggle("open", open);
}

function setStatus(node, message, isError = false) {
  if (!node) return;
  node.textContent = message;
  node.classList.toggle("error", isError);
}

function setSyncIndicator(mode) {
  const node = document.querySelector("#sync-indicator");
  if (!node) return;
  node.classList.toggle("cloud", mode === "cloud");
  const label = mode === "cloud" ? "Synced to cloud" : mode === "syncing" ? "Syncing…" : mode === "error" ? "Sync needs attention" : "Saved locally";
  node.innerHTML = `<span></span>${label}`;
}
function setSyncError(message) { setSyncIndicator("error"); const node = document.querySelector("#sync-status"); if (node) setStatus(node, message, true); }
function updateSyncIndicator() { setSyncIndicator(supabaseSession?.access_token ? "cloud" : "local"); }

function refreshAccountBadge() {
  const name = document.querySelector("#account-name");
  const subtitle = document.querySelector("#account-subtitle");
  const avatar = document.querySelector(".avatar");
  if (!name || !subtitle || !avatar) return;
  if (supabaseSession?.access_token) {
    const email = supabaseSession.user?.email || "Cloud account";
    name.textContent = email; subtitle.textContent = "Cloud sync enabled"; avatar.textContent = email.slice(0, 1).toUpperCase();
  } else { name.textContent = "Local learner"; subtitle.textContent = "Progress on this device"; avatar.textContent = "P"; }
}

function armQuestionTimer() { if (pending) return; if (session?.current && lastQuestionKey !== session.current.id) { lastQuestionKey = session.current.id; questionStartedAt = Date.now(); } }

function getLesson(id) { return lessons.find((lesson) => lesson.id === id); }
function formatName(format) { return ({ predict: "Predict output", analogy: "Analogy", code_first: "Find the idea", fill_blank: "Complete the code", ai_remix: "AI remix" })[format] || format; }
function codeGlyph(id) { return ({ variables: "x = 2", strings: '"hi"', if_else: "if …:", comparisons: "a < b", lists: "[ ]", for_loops: "for …", functions: "def f()", dictionaries: "{ : }" })[id] || "{ }"; }
function formatCode(lines) { return lines.map((line, index) => `<span class="line-no">${String(index + 1).padStart(2, "0")}</span>${escapeHtml(line)}`).join("\n"); }
function escapeHtml(value) { return String(value ?? "").replace(/[&<>"']/g, (char) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]); }
function readJson(key, fallback) { try { const value = localStorage.getItem(key); return value ? JSON.parse(value) : fallback; } catch { return fallback; } }
function toIso(value) { const number = Number(value); return Number.isFinite(number) && String(value).trim() !== "" ? new Date(number * 1000).toISOString() : new Date(value).toISOString(); }
function asDate(value) { const numeric = Number(value); return Number.isFinite(numeric) && String(value).trim() !== "" ? new Date(numeric * 1000) : new Date(value); }
function sameDay(value, date) { const d = asDate(value); return d.toDateString() === date.toDateString(); }
function isToday(value) { return sameDay(value, new Date()); }
function formatDate(value) { const date = asDate(value); return Number.isNaN(date.getTime()) ? "—" : date.toLocaleDateString(undefined, { month: "short", day: "numeric" }); }
function formatDuration(ms) { if (!ms) return "—"; const sec = Math.round(ms / 1000); return sec < 60 ? `${sec}s` : `${Math.floor(sec / 60)}m ${sec % 60}s`; }
function toast(message, isError = false) { toastNode.textContent = message; toastNode.classList.toggle("error", isError); toastNode.classList.add("show"); clearTimeout(toastTimer); toastTimer = setTimeout(() => toastNode.classList.remove("show"), 3700); }

window.addEventListener("beforeunload", () => terminateRunner());
