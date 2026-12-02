use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::cards::{Catalog, Piece};
use crate::policy::{self, Phase, Progress, Signal, POLICY_VERSION};
use crate::simulator::{self, SimReport, SIM_LEARNERS, SIM_SEED};

#[derive(Debug)]
pub struct AppError(pub String);

impl std::fmt::Display for AppError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(value: rusqlite::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for AppError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct CardView {
    pub id: String,
    pub concept_id: String,
    pub concept_title: String,
    pub concept_index: usize,
    pub concept_count: usize,
    pub format: String,
    pub objective: String,
    pub prompt: String,
    pub code: Vec<String>,
    pub analogy: Option<String>,
    pub options: Vec<String>,
    pub reason: String,
    pub policy_version: String,
    pub error_streak: u32,
    pub switched: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Feedback {
    pub correct: Option<bool>,
    pub explanation: Option<String>,
    pub message: String,
    pub reason: String,
    pub switched: bool,
    pub option_index: Option<usize>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct MasteryRow {
    pub concept_id: String,
    pub title: String,
    pub status: String,
    pub retention_correct: Option<bool>,
    pub practice_correct: u32,
    pub practice_attempts: u32,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct DecisionRow {
    pub concept_id: String,
    pub selected_format: String,
    pub reason: String,
    pub policy_version: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Dashboard {
    pub mastery: Vec<MasteryRow>,
    pub decisions: Vec<DecisionRow>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SessionView {
    pub learner_id: String,
    pub all_done: bool,
    pub card: Option<CardView>,
    pub feedback: Option<Feedback>,
    pub dashboard: Dashboard,
}

pub struct App {
    db: Connection,
    catalog: Catalog,
}

impl App {
    pub fn open(path: &str) -> Result<Self, AppError> {
        let db = Connection::open(path)?;
        Self::from_connection(db)
    }

    pub fn open_memory() -> Result<Self, AppError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(db: Connection) -> Result<Self, AppError> {
        migrate(&db)?;
        let catalog = Catalog::load()?;
        Ok(Self { db, catalog })
    }

    pub fn start_demo(&mut self) -> Result<SessionView, AppError> {
        self.db.execute("DELETE FROM recommendation", [])?;
        self.db.execute("DELETE FROM attempt", [])?;
        self.db.execute("DELETE FROM learner_state", [])?;
        self.db.execute("DELETE FROM learner", [])?;
        let learner_id = new_id();
        let now = now_stamp();
        self.db.execute(
            "INSERT INTO learner (learner_id, created_at) VALUES (?1, ?2)",
            params![learner_id, now],
        )?;
        self.db.execute(
            "INSERT INTO learner_state (learner_id, concept_index, phase, error_streak, switched)
             VALUES (?1, 0, 'predict', 0, 0)",
            params![learner_id],
        )?;
        self.log(
            &learner_id,
            0,
            "predict_output",
            "concept start → predict_output",
        )?;
        self.view(&learner_id, None)
    }

    pub fn answer(
        &mut self,
        learner_id: &str,
        card_id: &str,
        option_index: usize,
    ) -> Result<SessionView, AppError> {
        let stored = self.load_state(learner_id)?;
        if stored.phase == Phase::Done {
            return Err(AppError("this demo path is already finished".into()));
        }
        let concept = self.catalog.concept(stored.concept_index)?;
        let piece = self.catalog.piece(stored.concept_index, stored.phase)?;
        if piece.id != card_id {
            return Err(AppError(format!(
                "card mismatch: expected {}, got {card_id}",
                piece.id
            )));
        }
        if option_index >= piece.options.len() {
            return Err(AppError("option is out of range".into()));
        }
        let correct = option_index == piece.answer_index;
        self.db.execute(
            "INSERT INTO attempt (learner_id, concept_id, card_id, format, correct, option_index, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                learner_id,
                concept.id,
                piece.id,
                stored.phase.format_name(),
                correct as i64,
                option_index as i64,
                now_stamp(),
            ],
        )?;
        let signal = if correct { Signal::Correct } else { Signal::Wrong };
        let mut outcome = policy::apply(stored.progress(), signal);
        if outcome.progress.phase == Phase::Done
            && stored.concept_index + 1 >= self.catalog.concepts.len()
        {
            outcome.reason = "retention recorded → path complete".to_string();
        }
        let reveal = outcome.changed_card;
        let feedback = Feedback {
            correct: Some(correct),
            explanation: if reveal {
                Some(piece.explanation.clone())
            } else {
                None
            },
            message: if !correct && !outcome.changed_card {
                "Not quite. The format stays until a second miss.".to_string()
            } else if correct {
                "Correct.".to_string()
            } else if outcome.progress.phase == Phase::Analogy {
                "Second miss. Switching to an analogy for this concept.".to_string()
            } else {
                "Recorded.".to_string()
            },
            reason: outcome.reason.clone(),
            switched: outcome.progress.switched && outcome.changed_card && stored.phase == Phase::Predict,
            option_index: Some(option_index),
        };
        self.commit_outcome(learner_id, stored.concept_index, &outcome)?;
        self.view(learner_id, Some(feedback))
    }

    pub fn signal(&mut self, learner_id: &str, kind: &str) -> Result<SessionView, AppError> {
        let stored = self.load_state(learner_id)?;
        let signal = match kind {
            "idle" => Signal::Idle {
                ms: policy::IDLE_SWITCH_MS,
            },
            "lost" => Signal::Lost,
            "stuck" => Signal::StuckReplay,
            other => return Err(AppError(format!("unknown signal {other}"))),
        };
        let outcome = policy::apply(stored.progress(), signal);
        if !outcome.changed_card {
            return self.view(learner_id, None);
        }
        let previous = self.catalog.piece(stored.concept_index, stored.phase)?;
        let feedback = Feedback {
            correct: None,
            explanation: Some(previous.explanation.clone()),
            message: match kind {
                "stuck" => "Replaying a stuck attempt. The format switches now.".to_string(),
                "idle" => "No input for 8 seconds. Switching format.".to_string(),
                _ => "You asked for another way in. Switching format.".to_string(),
            },
            reason: outcome.reason.clone(),
            switched: true,
            option_index: None,
        };
        self.commit_outcome(learner_id, stored.concept_index, &outcome)?;
        self.view(learner_id, Some(feedback))
    }

    pub fn dashboard(&self, learner_id: &str) -> Result<Dashboard, AppError> {
        let _ = self.load_state(learner_id)?;
        self.dashboard_for(learner_id)
    }

    pub fn simulate(&self) -> SimReport {
        simulator::run(SIM_SEED, SIM_LEARNERS)
    }

    fn commit_outcome(
        &mut self,
        learner_id: &str,
        concept_index: usize,
        outcome: &policy::Outcome,
    ) -> Result<(), AppError> {
        let logged_format = if outcome.progress.phase == Phase::Done {
            "retention"
        } else {
            outcome.progress.phase.format_name()
        };
        self.log(learner_id, concept_index, logged_format, &outcome.reason)?;
        if outcome.progress.phase == Phase::Done && concept_index + 1 < self.catalog.concepts.len()
        {
            let next = concept_index + 1;
            self.save_state(learner_id, next, &Progress::new_concept())?;
            self.log(
                learner_id,
                next,
                "predict_output",
                "concept start → predict_output",
            )?;
            return Ok(());
        }
        self.save_state(learner_id, concept_index, &outcome.progress)?;
        Ok(())
    }

    fn view(&self, learner_id: &str, feedback: Option<Feedback>) -> Result<SessionView, AppError> {
        let stored = self.load_state(learner_id)?;
        let card = if stored.phase == Phase::Done {
            None
        } else {
            let concept = self.catalog.concept(stored.concept_index)?;
            let piece = self.catalog.piece(stored.concept_index, stored.phase)?;
            let reason = self.latest_reason(learner_id)?;
            Some(card_view(
                concept,
                piece,
                stored.concept_index,
                self.catalog.concepts.len(),
                stored.phase,
                &reason,
                stored.error_streak,
                stored.switched,
            ))
        };
        Ok(SessionView {
            learner_id: learner_id.to_string(),
            all_done: stored.phase == Phase::Done,
            card,
            feedback,
            dashboard: self.dashboard_for(learner_id)?,
        })
    }

    fn dashboard_for(&self, learner_id: &str) -> Result<Dashboard, AppError> {
        let stored = self.load_state(learner_id)?;
        let mut mastery = Vec::new();
        for (index, concept) in self.catalog.concepts.iter().enumerate() {
            let retention_correct = self.retention_result(learner_id, &concept.id)?;
            let (practice_correct, practice_attempts) = self.practice_counts(learner_id, &concept.id)?;
            let status = if let Some(true) = retention_correct {
                "retained"
            } else if let Some(false) = retention_correct {
                "missed"
            } else if stored.phase != Phase::Done && index == stored.concept_index {
                "current"
            } else if index < stored.concept_index || stored.phase == Phase::Done {
                "practiced"
            } else {
                "upcoming"
            };
            mastery.push(MasteryRow {
                concept_id: concept.id.clone(),
                title: concept.title.clone(),
                status: status.to_string(),
                retention_correct,
                practice_correct,
                practice_attempts,
            });
        }
        let mut decisions = Vec::new();
        let mut statement = self.db.prepare(
            "SELECT concept_id, selected_format, reason, policy_version
             FROM recommendation WHERE learner_id = ?1 ORDER BY id ASC",
        )?;
        let rows = statement.query_map(params![learner_id], |row| {
            Ok(DecisionRow {
                concept_id: row.get(0)?,
                selected_format: row.get(1)?,
                reason: row.get(2)?,
                policy_version: row.get(3)?,
            })
        })?;
        for row in rows {
            decisions.push(row?);
        }
        Ok(Dashboard { mastery, decisions })
    }

    fn retention_result(&self, learner_id: &str, concept_id: &str) -> Result<Option<bool>, AppError> {
        let value: Option<i64> = self.db.query_row(
            "SELECT correct FROM attempt
             WHERE learner_id = ?1 AND concept_id = ?2 AND format = 'retention'
             ORDER BY id DESC LIMIT 1",
            params![learner_id, concept_id],
            |row| row.get(0),
        ).ok();
        Ok(value.map(|flag| flag != 0))
    }

    fn practice_counts(&self, learner_id: &str, concept_id: &str) -> Result<(u32, u32), AppError> {
        let (correct, total): (i64, i64) = self.db.query_row(
            "SELECT COALESCE(SUM(correct), 0), COUNT(*) FROM attempt
             WHERE learner_id = ?1 AND concept_id = ?2 AND format != 'retention'",
            params![learner_id, concept_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((correct as u32, total as u32))
    }

    fn latest_reason(&self, learner_id: &str) -> Result<String, AppError> {
        let reason: String = self.db.query_row(
            "SELECT reason FROM recommendation WHERE learner_id = ?1 ORDER BY id DESC LIMIT 1",
            params![learner_id],
            |row| row.get(0),
        )?;
        Ok(reason)
    }

    fn log(
        &self,
        learner_id: &str,
        concept_index: usize,
        selected_format: &str,
        reason: &str,
    ) -> Result<(), AppError> {
        let concept = self.catalog.concept(concept_index)?;
        self.db.execute(
            "INSERT INTO recommendation (learner_id, concept_id, selected_format, reason, policy_version, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                learner_id,
                concept.id,
                selected_format,
                reason,
                POLICY_VERSION,
                now_stamp()
            ],
        )?;
        Ok(())
    }

    fn load_state(&self, learner_id: &str) -> Result<StoredState, AppError> {
        let found = self.db.query_row(
            "SELECT concept_index, phase, error_streak, switched FROM learner_state WHERE learner_id = ?1",
            params![learner_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        );
        let (index, phase, streak, switched) = match found {
            Ok(row) => row,
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                return Err(AppError(format!("learner not found: {learner_id}")));
            }
            Err(err) => return Err(err.into()),
        };
        Ok(StoredState {
            concept_index: index as usize,
            phase: Phase::parse(&phase)?,
            error_streak: streak as u32,
            switched: switched != 0,
        })
    }

    fn save_state(&self, learner_id: &str, concept_index: usize, progress: &Progress) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE learner_state
             SET concept_index = ?1, phase = ?2, error_streak = ?3, switched = ?4
             WHERE learner_id = ?5",
            params![
                concept_index as i64,
                progress.phase.as_str(),
                progress.error_streak as i64,
                progress.switched as i64,
                learner_id,
            ],
        )?;
        Ok(())
    }
}

struct StoredState {
    concept_index: usize,
    phase: Phase,
    error_streak: u32,
    switched: bool,
}

impl StoredState {
    fn progress(&self) -> Progress {
        Progress {
            phase: self.phase,
            error_streak: self.error_streak,
            switched: self.switched,
        }
    }
}

fn card_view(
    concept: &crate::cards::Concept,
    piece: &Piece,
    concept_index: usize,
    concept_count: usize,
    phase: Phase,
    reason: &str,
    error_streak: u32,
    switched: bool,
) -> CardView {
    CardView {
        id: piece.id.clone(),
        concept_id: concept.id.clone(),
        concept_title: concept.title.clone(),
        concept_index,
        concept_count,
        format: phase.format_name().to_string(),
        objective: concept.objective.clone(),
        prompt: piece.prompt.clone(),
        code: piece.code.clone(),
        analogy: piece.analogy.clone(),
        options: piece.options.clone(),
        reason: reason.to_string(),
        policy_version: POLICY_VERSION.to_string(),
        error_streak,
        switched,
    }
}

fn migrate(db: &Connection) -> Result<(), AppError> {
    db.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS learner (
            learner_id TEXT PRIMARY KEY,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS learner_state (
            learner_id TEXT PRIMARY KEY,
            concept_index INTEGER NOT NULL,
            phase TEXT NOT NULL,
            error_streak INTEGER NOT NULL,
            switched INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS attempt (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            card_id TEXT NOT NULL,
            format TEXT NOT NULL,
            correct INTEGER NOT NULL,
            option_index INTEGER NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS recommendation (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            selected_format TEXT NOT NULL,
            reason TEXT NOT NULL,
            policy_version TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        ",
    )?;
    Ok(())
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("learner-{nanos}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong_index(app: &App, card_id: &str) -> usize {
        let catalog = &app.catalog;
        for concept in &catalog.concepts {
            for piece in [&concept.predict, &concept.analogy, &concept.retention] {
                if piece.id == card_id {
                    return (piece.answer_index + 1) % piece.options.len();
                }
            }
        }
        panic!("missing card {card_id}");
    }

    fn right_index(app: &App, card_id: &str) -> usize {
        for concept in &app.catalog.concepts {
            for piece in [&concept.predict, &concept.analogy, &concept.retention] {
                if piece.id == card_id {
                    return piece.answer_index;
                }
            }
        }
        panic!("missing card {card_id}");
    }

    #[test]
    fn judge_path_switches_on_second_miss_and_resets_the_next_concept() {
        let mut app = App::open_memory().unwrap();
        let started = app.start_demo().unwrap();
        let card = started.card.unwrap();
        assert_eq!(card.id, "variables-predict");
        assert_eq!(card.reason, "concept start → predict_output");

        let once = app
            .answer(&started.learner_id, &card.id, wrong_index(&app, &card.id))
            .unwrap();
        let still = once.card.unwrap();
        assert_eq!(still.id, "variables-predict");
        assert_eq!(still.error_streak, 1);
        assert!(once.feedback.unwrap().explanation.is_none());

        let twice = app
            .answer(&started.learner_id, &still.id, wrong_index(&app, &still.id))
            .unwrap();
        let analogy = twice.card.unwrap();
        assert_eq!(analogy.id, "variables-analogy");
        assert_eq!(
            twice.feedback.unwrap().reason,
            "error_streak=2 → analogy for this concept"
        );

        let after_analogy = app
            .answer(
                &started.learner_id,
                &analogy.id,
                right_index(&app, &analogy.id),
            )
            .unwrap();
        let retention = after_analogy.card.unwrap();
        assert_eq!(retention.format, "retention");

        let next = app
            .answer(
                &started.learner_id,
                &retention.id,
                right_index(&app, &retention.id),
            )
            .unwrap();
        let if_else = next.card.unwrap();
        assert_eq!(if_else.id, "if-else-predict");
        assert_eq!(if_else.reason, "concept start → predict_output");
        assert!(!if_else.switched);
        assert!(next
            .dashboard
            .decisions
            .iter()
            .any(|row| row.reason == "error_streak=2 → analogy for this concept"));
    }

    #[test]
    fn correct_answer_skips_the_analogy() {
        let mut app = App::open_memory().unwrap();
        let started = app.start_demo().unwrap();
        let card = started.card.unwrap();
        let next = app
            .answer(&started.learner_id, &card.id, right_index(&app, &card.id))
            .unwrap();
        assert_eq!(next.card.unwrap().format, "retention");
    }

    #[test]
    fn stuck_replay_uses_the_spoken_reason_and_start_wipes_state() {
        let mut app = App::open_memory().unwrap();
        let started = app.start_demo().unwrap();
        let switched = app.signal(&started.learner_id, "stuck").unwrap();
        assert_eq!(switched.card.unwrap().id, "variables-analogy");
        assert_eq!(
            switched.feedback.unwrap().reason,
            "error_streak=2 → analogy for this concept"
        );
        let restarted = app.start_demo().unwrap();
        assert_ne!(restarted.learner_id, started.learner_id);
        assert_eq!(restarted.card.unwrap().id, "variables-predict");
        assert_eq!(restarted.dashboard.decisions.len(), 1);
    }
}
