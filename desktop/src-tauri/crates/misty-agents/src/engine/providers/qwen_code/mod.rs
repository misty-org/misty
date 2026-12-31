//! Qwen Code.

use serde_json::{json, Map, Value};

use crate::engine::items::{Question, QuestionOption};
use crate::engine::providers::acp::agent::{
    answer_question, form_extension, picks, Agent, Extension,
};
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{command_told, text};
use crate::engine::providers::acp::forms::distinct;

fn tidy(update: &mut Value) {
    if let Some(name) = text(&update["_meta"], "toolName").map(str::to_owned) {
        update["name"] = json!(name);
    }
    let output = &update["rawOutput"];
    if output["type"] != "shell_result" {
        return;
    }
    // Why a command didn't start or took too long is only in the error.
    let words: Vec<&str> = [&output["output"], &output["error"]]
        .into_iter()
        .filter_map(Value::as_str)
        .filter(|words| !words.is_empty())
        .collect();
    let (words, code) = (words.join("\n"), output["exitCode"].as_i64());
    command_told(update, &words, code);
}

/// A question to the person, which comes as an ask for permission.
fn questions(params: &Value) -> Option<Extension> {
    let meta = &params["toolCall"]["_meta"];
    let asked = meta["qwenQuestions"]
        .as_array()
        .filter(|asked| !asked.is_empty() && meta["qwenInteractionKind"] == "user_question")?;
    let words: Vec<String> = asked
        .iter()
        .map(|question| question["question"].as_str().unwrap_or_default().to_owned())
        .collect();
    let questions: Vec<Question> = asked
        .iter()
        .zip(distinct(&words))
        .enumerate()
        .map(|(at, (question, words))| Question {
            id: at.to_string(),
            header: text(question, "header").map(str::to_owned),
            question: words,
            options: question["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| {
                    Some(QuestionOption {
                        id: None,
                        label: option["label"].as_str()?.to_owned(),
                        description: text(option, "description").map(str::to_owned),
                        preview: None,
                    })
                })
                .collect(),
            multiple: question["multiSelect"] == true,
            free_text: true,
        })
        .collect();
    let asked: Vec<&str> = questions.iter().map(|q| q.question.as_str()).collect();
    Some(Extension::Question {
        context: json!({ "kind": "qwen", "asked": asked }),
        questions,
    })
}

/// Qwen takes each answer as one text, by the number of its question.
fn answered(asked: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    let Some(answers) = answers else {
        return Ok(json!({ "outcome": { "outcome": "cancelled" } }));
    };
    let mut given = Map::new();
    let asked = asked.as_array().into_iter().flatten();
    for (at, question) in asked.enumerate() {
        let (_, words) = picks(&answers[question.as_str().unwrap_or_default()], &[]);
        if words.is_empty() {
            return Err("Answer every question");
        }
        given.insert(at.to_string(), json!(words.join(", ")));
    }
    Ok(json!({
        "outcome": { "outcome": "selected", "optionId": "proceed_once" },
        "answers": given,
    }))
}

pub struct QwenCode;

impl Agent for QwenCode {
    fn id(&self) -> &'static str {
        "qwen-code"
    }
    fn name(&self) -> &'static str {
        "Qwen Code"
    }
    fn binary(&self) -> &'static str {
        "qwen"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    /// A command that still runs when its turn ends goes on, and the agent begins to talk again once it is over.
    fn goes_on(&self, _call: &Call, _held: bool) -> bool {
        true
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn replies_whole(&self) -> bool {
        true
    }
    fn question_answer(
        &self,
        context: &Value,
        answers: Option<&Value>,
    ) -> Result<Value, &'static str> {
        if context["kind"] == "qwen" {
            return answered(&context["asked"], answers);
        }
        answer_question(context, answers)
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", Some("auto"), "yolo"))
    }
    fn extension(&self, method: &str, params: &Value) -> Extension {
        match method {
            // It asks whether more messages are waiting. Misty keeps those in its own queue.
            "craft/drainMidTurnQueue" => {
                Extension::Answer(json!({ "messages": [], "hasQueuedPrompt": false }))
            }
            "_qwencode/start_turn" => Extension::Answer(json!({ "accepted": true })),
            "session/request_permission" => questions(params).unwrap_or(Extension::None),
            _ => form_extension(method, params, self.asks()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_goes_back_by_the_number_of_its_question() {
        let answers = json!({ "Which?": ["Pear", "both"] });
        assert_eq!(
            answered(&json!(["Which?"]), Some(&answers)),
            Ok(json!({
                "outcome": { "outcome": "selected", "optionId": "proceed_once" },
                "answers": { "0": "Pear, both" },
            }))
        );
    }
}
