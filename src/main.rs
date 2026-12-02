mod cards;
mod policy;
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

use session::{App, AppError, Dashboard, SessionView};

const INDEX_HTML: &str = include_str!("../static/index.html");
const APP_JS: &str = include_str!("../static/app.js");
const STYLES_CSS: &str = include_str!("../static/styles.css");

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
        .route("/api/demo/start", post(start_demo))
        .route("/api/answer", post(answer))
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

async fn start_demo(State(api): State<Api>) -> Result<Json<SessionView>, AppError> {
    let view = lock(&api)?.start_demo()?;
    Ok(Json(view))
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
