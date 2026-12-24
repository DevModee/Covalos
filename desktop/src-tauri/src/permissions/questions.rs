//! Live user input is separate from tool authorization. Never return a rule,
//! a tool's suggested answer, or a provider's request id to the webview.
use super::{Value, json, sensitive, visible};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Serialize)]
pub struct Question {
    #[serde(skip)]
    key: String,
    text: String,
    options: Vec<String>,
    descriptions: Vec<String>,
    multiple: bool,
}

fn plain(value: &Value, limit: usize) -> Option<String> {
    let s = value.as_str()?;
    (!s.trim().is_empty() && s.len() <= limit && visible(s) && !sensitive(s)).then(|| s.to_owned())
}

pub(super) fn parse(input: &Value, codex: bool) -> Option<Vec<Question>> {
    let questions = input["questions"].as_array()?;
    if !(1..=4).contains(&questions.len()) || input["questions"].to_string().len() > 16_384 {
        return None;
    }
    let mut keys = HashSet::new();
    let mut texts = HashSet::new();
    let mut list = Vec::new();
    for q in questions {
        if !matches!(&q["isSecret"], Value::Null | Value::Bool(false)) {
            return None;
        }
        let text = plain(&q["question"], 1500)?;
        let key = if codex { plain(&q["id"], 256)? } else { text.clone() };
        if !keys.insert(key.clone()) || !texts.insert(text.clone()) {
            return None;
        }
        let mut options = Vec::new();
        let mut descriptions = Vec::new();
        if !q["options"].is_null() {
            for choice in q["options"].as_array()? {
                let label = plain(&choice["label"], 300)?;
                if options.len() >= 8 || options.contains(&label) {
                    return None;
                }
                options.push(label);
                descriptions.push(match choice.get("description").and_then(Value::as_str) {
                    None | Some("") => String::new(),
                    Some(_) => plain(&choice["description"], 1000)?,
                });
            }
        }
        let multiple = !codex && q["multiSelect"] == true;
        list.push(Question { key, text, options, descriptions, multiple });
    }
    Some(list)
}

/// Match answers by position against the original request, never against an id from the UI.
pub(super) fn encode(questions: &[Question], answers: &[Vec<String>], codex: bool) -> Option<Value> {
    if answers.len() != questions.len() {
        return None;
    }
    let mut result = json!({});
    for (question, values) in questions.iter().zip(answers) {
        if values.is_empty() || values.len() > 8 || (!question.multiple && values.len() != 1) {
            return None;
        }
        let mut seen = HashSet::new();
        for text in values {
            if text.trim().is_empty()
                || text.chars().count() > 300
                || !visible(text)
                || sensitive(text)
                || !seen.insert(text)
                || (values.len() > 1 && !question.options.contains(text))
            {
                return None;
            }
        }
        result[&question.key] =
            if codex { json!({"answers":values}) } else { Value::String(values.join(", ")) };
    }
    Some(result)
}
