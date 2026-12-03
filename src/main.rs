mod cards;
mod ai;
mod curriculum;
mod policy;
mod settings;
mod session;
mod simulator;

use std::env;
use std::sync::{Arc, Mutex};

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use session::{
    App, AppError, Dashboard, GeneratedCardView, GeneratedFeedback, GeneratedVariantView,
    PracticeFeedback, PracticeView, SessionView,
};

const INDEX_HTML: &str = include_str!("../static/index.html");
const APP_JS: &str = include_str!("../static/app.js");
const STYLES_CSS: &str = include_str!("../static/styles.css");
const PY_WORKER: &str = include_str!("../static/py-worker.mjs");

#[derive(Clone)]
struct Api(Arc<Mutex<App>>);

#[derive(Deserialize)]
struct AnswerBody {
    learner_id: String,
    card_id: String,
    option_index: usize,
}

#[derive(Deserialize)]
struct SignalBody {
    learner_id: String,
    kind: String,
}

#[derive(Deserialize)]
struct LearnerQuery {
    learner_id: String,
}

#[derive(Deserialize)]
struct ConceptQuery {
    concept_id: String,
}

#[derive(Deserialize)]
struct GenerateQuestionBody {
    learner_id: String,
}

#[derive(Deserialize)]
struct GeneratedAnswerBody {
    learner_id: String,
    card_id: String,
    option_index: usize,
}

#[derive(Deserialize)]
struct PracticeAnswerBody {
    learner_id: String,
    card_id: String,
    option_index: usize,
    #[serde(default)]
    duration_ms: u32,
}

#[derive(Deserialize)]
struct SelectLessonBody {
    learner_id: String,
    concept_id: String,
}

#[derive(Deserialize)]
struct VariantBody {
    learner_id: String,
    format: String,
}

#[derive(Deserialize)]
struct VariantAnswerBody {
    learner_id: String,
    variant_id: String,
    option_index: usize,
    #[serde(default)]
    duration_ms: u32,
}

#[derive(Deserialize)]
struct SettingsBody {
    api_key: Option<String>,
    model: Option<String>,
    #[serde(default)]
    clear_key: bool,
}

#[derive(Deserialize)]
struct ImportPracticeBody {
    learner_id: String,
    attempts: Vec<session::ImportedAttempt>,
}

#[tokio::main]
async fn main() {
    let port = env::var("HOOKCODE_PORT").unwrap_or_else(|_| "4173".to_string());
    let db_path = env::var("HOOKCODE_DB").unwrap_or_else(|_| "hookcode.db".to_string());
    let app_state = App::open(&db_path).unwrap_or_else(|err| {
        eprintln!("could not open {db_path}: {err}");
        std::process::exit(1);
    });
    let api = Api(Arc::new(Mutex::new(app_state)));
    let router = Router::new()
        .route("/", get(index))
        .route("/styles.css", get(styles))
        .route("/app.js", get(script))
        .route("/py-worker.mjs", get(py_worker))
        .route("/api/lessons", get(lessons))
        .route("/api/lesson", get(lesson_detail))
        .route("/api/practice/start", post(start_practice))
        .route("/api/practice/resume", get(resume_practice))
        .route("/api/practice/select", post(select_lesson))
        .route("/api/practice/answer", post(answer_practice))
        .route("/api/practice/import", post(import_practice))
        .route("/api/practice/variant", post(generate_variant))
        .route("/api/practice/variant/answer", post(answer_variant))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/demo/start", post(start_demo))
        .route("/api/session/start", post(start_session))
        .route("/api/session/resume", get(resume_session))
        .route("/api/answer", post(answer))
        .route("/api/ai/question", post(generate_question))
        .route("/api/ai/answer", post(answer_generated))
        .route("/api/signal", post(signal))
        .route("/api/dashboard", get(dashboard))
        .route("/api/simulate", post(simulate))
        .with_state(api);

    let addr = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|err| {
            eprintln!("could not bind {addr}: {err}");
            std::process::exit(1);
        });
    println!("HookCode ready at http://{addr}");
    axum::serve(listener, router)
        .await
        .unwrap_or_else(|err| {
            eprintln!("server stopped: {err}");
            std::process::exit(1);
        });
}

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn styles() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], STYLES_CSS)
}

async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        APP_JS,
    )
}

async fn py_worker() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        PY_WORKER,
    )
}

async fn lessons(State(api): State<Api>) -> Result<Json<Vec<session::LessonSummary>>, AppError> {
    Ok(Json(lock(&api)?.lesson_catalog()))
}

async fn lesson_detail(
    State(api): State<Api>,
    Query(query): Query<ConceptQuery>,
) -> Result<Json<session::LessonDetail>, AppError> {
    Ok(Json(lock(&api)?.lesson_detail(&query.concept_id)?))
}

async fn start_practice(State(api): State<Api>) -> Result<Json<PracticeView>, AppError> {
    Ok(Json(lock(&api)?.start_practice()?))
}

async fn resume_practice(
    State(api): State<Api>,
    Query(query): Query<LearnerQuery>,
) -> Result<Json<PracticeView>, AppError> {
    Ok(Json(lock(&api)?.resume_practice(&query.learner_id)?))
}

async fn select_lesson(
    State(api): State<Api>,
    Json(body): Json<SelectLessonBody>,
) -> Result<Json<PracticeView>, AppError> {
    Ok(Json(lock(&api)?.select_practice_lesson(&body.learner_id, &body.concept_id)?))
}

async fn answer_practice(
    State(api): State<Api>,
    Json(body): Json<PracticeAnswerBody>,
) -> Result<Json<PracticeFeedback>, AppError> {
    Ok(Json(lock(&api)?.answer_practice(
        &body.learner_id,
        &body.card_id,
        body.option_index,
        body.duration_ms,
    )?))
}

async fn import_practice(
    State(api): State<Api>,
    Json(body): Json<ImportPracticeBody>,
) -> Result<Json<PracticeView>, AppError> {
    if body.attempts.len() > 2000 {
        return Err(AppError("cloud sync batch is too large".into()));
    }
    Ok(Json(lock(&api)?.import_practice_history(&body.learner_id, &body.attempts)?))
}

async fn generate_variant(
    State(api): State<Api>,
    Json(body): Json<VariantBody>,
) -> Result<Json<GeneratedVariantView>, AppError> {
    let (concept_id, title, objective) =
        lock(&api)?.generated_variant_context(&body.learner_id, &body.format)?;
    let question = ai::generate_question(&title, &objective, &body.format)
        .await
        .map_err(AppError)?;
    Ok(Json(lock(&api)?.store_practice_variant(
        &body.learner_id,
        &concept_id,
        &body.format,
        &question,
    )?))
}

async fn answer_variant(
    State(api): State<Api>,
    Json(body): Json<VariantAnswerBody>,
) -> Result<Json<PracticeFeedback>, AppError> {
    Ok(Json(lock(&api)?.answer_practice_variant(
        &body.learner_id,
        &body.variant_id,
        body.option_index,
        body.duration_ms,
    )?))
}

async fn get_settings() -> Result<Json<settings::SettingsView>, AppError> {
    settings::view().map(Json).map_err(AppError)
}

async fn put_settings(
    Json(body): Json<SettingsBody>,
) -> Result<Json<settings::SettingsView>, AppError> {
    settings::save(body.api_key.as_deref(), body.model.as_deref(), body.clear_key)
        .map(Json)
        .map_err(AppError)
}

async fn start_demo(State(api): State<Api>) -> Result<Json<SessionView>, AppError> {
    let view = lock(&api)?.start_demo()?;
    Ok(Json(view))
}

async fn start_session(State(api): State<Api>) -> Result<Json<SessionView>, AppError> {
    let view = lock(&api)?.start_session()?;
    Ok(Json(view))
}

async fn resume_session(
    State(api): State<Api>,
    Query(query): Query<LearnerQuery>,
) -> Result<Json<SessionView>, AppError> {
    let view = lock(&api)?.resume_session(&query.learner_id)?;
    Ok(Json(view))
}

async fn generate_question(
    State(api): State<Api>,
    Json(body): Json<GenerateQuestionBody>,
) -> Result<Json<GeneratedCardView>, AppError> {
    let (concept_id, title, objective, format) = lock(&api)?.generation_context(&body.learner_id)?;
    let generated = ai::generate_question(&title, &objective, &format)
        .await
        .map_err(AppError)?;
    let card = lock(&api)?.store_generated_question(
        &body.learner_id,
        &concept_id,
        &format,
        &generated,
    )?;
    Ok(Json(card))
}

async fn answer_generated(
    State(api): State<Api>,
    Json(body): Json<GeneratedAnswerBody>,
) -> Result<Json<GeneratedFeedback>, AppError> {
    let result = lock(&api)?.answer_generated(
        &body.learner_id,
        &body.card_id,
        body.option_index,
    )?;
    Ok(Json(result))
}

async fn answer(State(api): State<Api>, Json(body): Json<AnswerBody>) -> Result<Json<SessionView>, AppError> {
    let view = lock(&api)?.answer(&body.learner_id, &body.card_id, body.option_index)?;
    Ok(Json(view))
}

async fn signal(State(api): State<Api>, Json(body): Json<SignalBody>) -> Result<Json<SessionView>, AppError> {
    let view = lock(&api)?.signal(&body.learner_id, &body.kind)?;
    Ok(Json(view))
}

async fn dashboard(
    State(api): State<Api>,
    Query(query): Query<LearnerQuery>,
) -> Result<Json<Dashboard>, AppError> {
    let dashboard = lock(&api)?.dashboard(&query.learner_id)?;
    Ok(Json(dashboard))
}

async fn simulate(State(api): State<Api>) -> Response {
    let report = lock(&api)
        .map(|app| app.simulate())
        .map(|report| Json(report).into_response())
        .unwrap_or_else(|err| err.into_response());
    report
}

fn lock(api: &Api) -> Result<std::sync::MutexGuard<'_, App>, AppError> {
    api.0
        .lock()
        .map_err(|_| AppError("database lock failed".into()))
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = if self.0.contains("not found") {
            StatusCode::NOT_FOUND
        } else if self.0.contains("mismatch") {
            StatusCode::CONFLICT
        } else if self.0.contains("429") {
            StatusCode::TOO_MANY_REQUESTS
        } else if self.0.contains("OpenRouter") || self.0.contains("generated question") {
            StatusCode::BAD_GATEWAY
        } else if self.0.contains("HOOKCODE_OPENROUTER_API_KEY") {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::BAD_REQUEST
        };
        (status, Json(serde_json::json!({ "error": self.0 }))).into_response()
    }
}

impl serde::Serialize for simulator::SimReport {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("SimReport", 14)?;
        state.serialize_field("seed", &self.seed)?;
        state.serialize_field("learners", &self.learners)?;
        state.serialize_field("adaptive_correct", &self.adaptive_correct)?;
        state.serialize_field("fixed_correct", &self.fixed_correct)?;
        state.serialize_field("adaptive_percent", &self.adaptive_percent())?;
        state.serialize_field("fixed_percent", &self.fixed_percent())?;
        state.serialize_field("first_try_successes", &self.first_try_successes)?;
        state.serialize_field("struggled", &self.struggled)?;
        state.serialize_field("adaptive_among_first_try", &self.adaptive_among_first_try)?;
        state.serialize_field("fixed_among_first_try", &self.fixed_among_first_try)?;
        state.serialize_field(
            "adaptive_among_struggled",
            &self.adaptive_among_struggled,
        )?;
        state.serialize_field("fixed_among_struggled", &self.fixed_among_struggled)?;
        state.serialize_field("assumption", &self.assumption)?;
        state.serialize_field("limitation", &self.limitation)?;
        state.end()
    }
}
