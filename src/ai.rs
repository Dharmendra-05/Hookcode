use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DEFAULT_MODEL: &str = crate::settings::DEFAULT_MODEL;
const ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GeneratedQuestion {
    pub question: String,
    pub code: Vec<String>,
    pub analogy: String,
    pub options: Vec<String>,
    pub answer_index: usize,
    pub explanation: String,
}

impl GeneratedQuestion {
    pub fn validate(&self) -> Result<(), String> {
        if self.question.trim().is_empty() || self.question.len() > 600 {
            return Err("generated question is empty or too long".into());
        }
        if self.options.len() != 3 || self.answer_index >= self.options.len() {
            return Err("generated question must contain three choices and a valid answer".into());
        }
        if self.options.iter().any(|option| option.trim().is_empty() || option.len() > 180) {
            return Err("generated choices must be short, non-empty text".into());
        }
        if self.code.len() > 12 || self.code.iter().any(|line| line.len() > 140) {
            return Err("generated code snippet is too large".into());
        }
        if self.analogy.len() > 500 || self.explanation.trim().is_empty() || self.explanation.len() > 700 {
            return Err("generated explanation is empty or too long".into());
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Option<Vec<Choice>>,
    error: Option<ApiError>,
    model: Option<String>,
}

#[derive(Deserialize)]
struct Choice {
    message: Option<Message>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<Value>,
}

#[derive(Deserialize)]
struct ApiError {
    message: String,
}

pub async fn generate_question(
    concept_title: &str,
    objective: &str,
    format: &str,
) -> Result<GeneratedQuestion, String> {
    let config = crate::settings::load()?;
    let api_key = config.api_key;
    if api_key.trim().is_empty() {
        return Err("Add your OpenRouter API key in HookCode Settings to enable AI practice.".into());
    }

    let model = config.model;
    let prompt = format!(
        "Create one fresh beginner Python multiple-choice practice question.\n\
         Concept: {concept_title}\nLearning objective: {objective}\nCard format: {format}\n\
         Return only fields in the supplied JSON schema. Make the code short and valid Python 3;\n\
         do not use imports, input(), files, networking, or arbitrary side effects. The three\n\
         choices must be distinct and exactly one must be correct. answer_index is zero-based.\n\
         For analogy format, include a brief analogy; for other formats, set analogy to an empty string.\n\
         Keep the question under 220 characters, code under 8 lines, each choice under 90 characters,\n\
         and the explanation to 1-2 short sentences. Explain why the answer is right. Do not claim to execute code."
    );
    let schema = json!({
        "type": "object",
        "properties": {
            "question": { "type": "string" },
            "code": { "type": "array", "items": { "type": "string" } },
            "analogy": { "type": "string" },
            "options": {
                "type": "array", "items": { "type": "string" },
                "minItems": 3, "maxItems": 3
            },
            "answer_index": { "type": "integer", "minimum": 0, "maximum": 2 },
            "explanation": { "type": "string" }
        },
        "required": ["question", "code", "analogy", "options", "answer_index", "explanation"],
        "additionalProperties": false
    });
    let request = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": "You write accurate, concise Python lessons for beginners. Return valid JSON only." },
            { "role": "user", "content": prompt }
        ],
        "temperature": 0.75,
            "max_tokens": 900,
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "python_practice_question",
                "strict": true,
                "schema": schema
            }
        }
    });
    let response = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| format!("Could not initialize OpenRouter client: {error}"))?
        .post(ENDPOINT)
        .bearer_auth(api_key)
        .header("HTTP-Referer", "http://127.0.0.1:4173")
        .header("X-Title", "HookCode")
        .json(&request)
        .send()
        .await
        .map_err(|error| format!("OpenRouter request failed: {error}"))?;
    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|error| format!("OpenRouter returned an unreadable response: {error}"))?;
    if !status.is_success() {
        let message = body
            .get("error")
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("request rejected");
        return Err(format!("OpenRouter API ({status}): {message}"));
    }
    let parsed: ChatResponse = serde_json::from_value(body)
        .map_err(|error| format!("OpenRouter response shape was invalid: {error}"))?;
    if let Some(error) = parsed.error {
        return Err(format!("OpenRouter API error: {}", error.message));
    }
    let model = parsed.model.unwrap_or_else(|| model.clone());
    let choice = parsed.choices.and_then(|choices| choices.into_iter().next());
    let finish_reason = choice
        .as_ref()
        .and_then(|choice| choice.finish_reason.clone());
    let content = choice
        .and_then(|choice| choice.message)
        .and_then(|message| message.content)
        .and_then(extract_text)
        .ok_or_else(|| {
            format!(
                "OpenRouter model {model} returned no answer text (finish reason: {}). Try again or choose another model with HOOKCODE_OPENROUTER_MODEL.",
                finish_reason.as_deref().unwrap_or("not reported")
            )
        })?;
    let generated: GeneratedQuestion = serde_json::from_str(&content)
        .map_err(|error| format!("OpenRouter returned invalid question JSON: {error}"))?;
    generated.validate()?;
    Ok(generated)
}

fn extract_text(value: Value) -> Option<String> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Some(text),
        Value::Array(parts) => {
            let text = parts
                .into_iter()
                .filter_map(|part| {
                    part.get("text")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>()
                .join("");
            (!text.trim().is_empty()).then_some(text)
        }
        Value::Object(object) => object
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_owned),
        _ => None,
    }
}
