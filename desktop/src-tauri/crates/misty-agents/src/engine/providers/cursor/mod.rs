//! Cursor's agent. It asks and tells its plan with requests of its own.

use serde_json::{json, Value};

use crate::engine::capabilities::named_acp;
use crate::engine::capabilities::Capabilities;
use crate::engine::harness::Trust;
use crate::engine::items::{Question, QuestionOption};
use crate::engine::modes::{self, MistyMode, NativeMode};
use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::{
    answer_question, choice, form_extension, picks, Agent, Extension,
};
use crate::engine::providers::acp::dialect::{parts_mut, shown, text, Dialect, Refusals};
use crate::engine::providers::acp::forms::distinct;

const NO_PLAN: &str = "The agent finished planning without writing a plan.";
/// The option of an ask for permission that is really a question.
const SKIP: &str = "__ask_question_skip__";
/// How Cursor says that there was no file before.
const NO_FILE: &str = "-- /dev/null";

/// Cursor tells an unpaid account with one of these alone, as if it were its answer.
fn unpaid(said: &str) -> Option<Failure> {
    matches!(
        said,
        "\n\nUpgrade your plan to continue" | "\n\nAdd a payment method to continue"
    )
    .then(|| Failure::new(FailureClass::ProviderError, said.trim()))
}

fn questions(params: &Value) -> Extension {
    let asked: Vec<&Value> = params["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|question| text(question, "id").is_some() && text(question, "prompt").is_some())
        .collect();
    if asked.is_empty() {
        return Extension::Answer(json!({ "outcome": { "outcome": "cancelled" } }));
    }
    let words: Vec<String> = asked
        .iter()
        .map(|question| text(question, "prompt").unwrap_or_default().to_owned())
        .collect();
    let (mut questions, mut kept) = (Vec::new(), Vec::new());
    for (question, words) in asked.into_iter().zip(distinct(&words)) {
        let options = question["options"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let names: Vec<String> = options
            .iter()
            .map(|option| option["label"].as_str().unwrap_or_default().to_owned())
            .collect();
        let labels = distinct(&names);
        let ids: Vec<Value> = labels
            .iter()
            .zip(options)
            .map(|(label, option)| json!({ "label": label, "id": option["id"] }))
            .collect();
        kept.push(json!({ "id": question["id"], "question": words, "options": ids }));
        questions.push(Question {
            id: text(question, "id").unwrap_or_default().to_owned(),
            header: text(params, "title").map(str::to_owned),
            question: words,
            options: labels
                .into_iter()
                .map(|label| QuestionOption {
                    id: None,
                    label,
                    description: None,
                    preview: None,
                })
                .collect(),
            multiple: question["allowMultiple"] == true,
            free_text: false,
        });
    }
    Extension::Question {
        questions,
        context: json!({ "kind": "cursor", "asked": kept }),
    }
}

fn answered(asked: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    let Some(answers) = answers else {
        return Ok(json!({ "outcome": { "outcome": "cancelled" } }));
    };
    let mut given = Vec::new();
    for question in asked.as_array().into_iter().flatten() {
        let options = question["options"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let labels: Vec<&str> = options
            .iter()
            .filter_map(|option| option["label"].as_str())
            .collect();
        let words = question["question"].as_str().unwrap_or_default();
        let (picked, own) = picks(&answers[words], &labels);
        if !own.is_empty() {
            return Err("This question only takes one of its options");
        }
        if picked.is_empty() {
            return Err("Answer every question");
        }
        let ids: Vec<&Value> = options
            .iter()
            .filter(|option| {
                option["label"]
                    .as_str()
                    .is_some_and(|label| picked.contains(&label))
            })
            .map(|option| &option["id"])
            .collect();
        given.push(json!({ "questionId": question["id"], "selectedOptionIds": ids }));
    }
    Ok(json!({ "outcome": { "outcome": "answered", "answers": given } }))
}

/// Tells a new file from a changed one. Cursor writes a line in place of the old text, and one before the new.
fn tidy(update: &mut Value) {
    let parts = parts_mut(update).into_iter().flatten();
    for part in parts.filter(|part| part["type"] == "diff") {
        if part["oldText"] == NO_FILE {
            part["oldText"] = Value::Null;
            let new = part["newText"].as_str().unwrap_or_default();
            if new.starts_with("++ b/") {
                part["newText"] = json!(new.split_once('\n').map_or("", |(_, rest)| rest));
            }
        } else if part["oldText"].is_null() {
            part["oldText"] = json!("");
        }
    }
}

pub struct Cursor;

impl Agent for Cursor {
    fn id(&self) -> &'static str {
        "cursor"
    }
    fn name(&self) -> &'static str {
        "Cursor"
    }
    fn binary(&self) -> &'static str {
        "cursor-agent"
    }
    fn capabilities(&self) -> Capabilities {
        named_acp(true, true)
    }
    fn misty_decides(&self) -> bool {
        false
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode> {
        Some(modes::by_usual_name(mode, listed))
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::new(Refusals(unpaid))
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    fn extension(&self, method: &str, params: &Value) -> Extension {
        match method.trim_start_matches('_') {
            "cursor/ask_question" => questions(params),
            // It saves the plan and ends the turn. Work on it begins with the next message.
            "cursor/create_plan" => Extension::PlanTold {
                markdown: text(params, "plan")
                    .or_else(|| text(params, "overview"))
                    .unwrap_or(NO_PLAN)
                    .to_owned(),
                answer: json!({ "outcome": { "outcome": "accepted" } }),
            },
            // It only tells these, and its ordinary updates say the same.
            "cursor/update_todos" | "cursor/task" | "cursor/generate_image" => {
                Extension::Answer(json!({}))
            }
            "session/request_permission" => {
                let asks = params["options"]
                    .as_array()
                    .is_some_and(|options| options.iter().any(|o| o["optionId"] == SKIP));
                if !asks {
                    return Extension::None;
                }
                let call = &params["toolCall"];
                let question = shown(call).or_else(|| text(call, "title"));
                choice(
                    params,
                    question.unwrap_or("The agent has a question").to_owned(),
                )
            }
            _ => form_extension(method, params, self.asks()),
        }
    }
    fn question_answer(
        &self,
        context: &Value,
        answers: Option<&Value>,
    ) -> Result<Value, &'static str> {
        if context["kind"] == "cursor" {
            return answered(&context["asked"], answers);
        }
        answer_question(context, answers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_goes_back_by_the_ids_of_its_options() {
        let params = json!({ "questions": [{ "id": "q", "prompt": "Which?", "options": [
            { "id": "a", "label": "Pear" }, { "id": "b", "label": "Plum" },
        ] }] });
        let Extension::Question { context, .. } = Cursor.extension("cursor/ask_question", &params)
        else {
            panic!("not a question");
        };
        assert_eq!(
            Cursor.question_answer(&context, Some(&json!({ "Which?": "Plum" }))),
            Ok(json!({ "outcome": { "outcome": "answered", "answers": [
                { "questionId": "q", "selectedOptionIds": ["b"] },
            ] } }))
        );
        assert!(Cursor
            .question_answer(&context, Some(&json!({ "Which?": "Fig" })))
            .is_err());
    }

    #[test]
    fn only_a_marked_change_is_a_new_file() {
        let mut update = json!({ "content": [
            { "type": "diff", "path": "a", "oldText": "-- /dev/null", "newText": "++ b/a\nhi" },
            { "type": "diff", "path": "b", "newText": "same" },
        ] });
        tidy(&mut update);
        assert_eq!(update["content"][0]["oldText"], Value::Null);
        assert_eq!(update["content"][0]["newText"], "hi");
        assert_eq!(update["content"][1]["oldText"], "");
        let mut bare = json!({ "status": "completed" });
        tidy(&mut bare);
        assert_eq!(bare, json!({ "status": "completed" }));
    }

    #[test]
    fn an_unpaid_account_is_no_answer() {
        assert!(unpaid("\n\nUpgrade your plan to continue").is_some());
        assert!(unpaid("Upgrade your plan to continue").is_none());
    }
}
