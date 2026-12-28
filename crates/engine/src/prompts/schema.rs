//! The shape each answer has to come in.

use serde_json::{Value, json};

use crate::models::Role;

/// The answer to the first step of a new project.
pub fn new_project_questions_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "required": ["questions"],
    "properties": {"questions": {"type": "array", "items": {
        "type": "object", "additionalProperties": false, "required": ["question", "answers"],
        "properties": {"question": {"type": "string"},
            "answers": {"type": "array", "items": {"type": "string"}}},
    }}}})
}

/// The answer to the second one.
pub fn new_project_plan_schema() -> Value {
    let text = json!({"type": "string"});
    json!({"type": "object", "additionalProperties": false,
    "required": ["tools", "setup", "test", "claude_md", "tasks"],
    "properties": {"tools": text, "setup": text, "test": text, "claude_md": text,
        "tasks": {"type": "array", "items": {
            "type": "object", "additionalProperties": false,
            "required": ["title", "description", "done_when"],
            "properties": {"title": text, "description": text,
                "done_when": {"type": "array", "items": text}},
        }}}})
}

pub fn schema(role: Role, owns_tests: bool) -> Value {
    let text = json!({"type": "string"});
    let list = json!({"type": "array", "items": {"type": "string"}});
    let object = |properties: Value, required: Value| {
        json!({"type": "object", "properties": properties, "required": required,
               "additionalProperties": false})
    };
    let model = json!({"type": "string", "enum": ["haiku", "sonnet", "opus"]});
    match role {
        Role::Setup => object(
            json!({
                "size": {"type": "string", "enum": ["small", "normal", "critical"]},
                "plan": {"type": "boolean"}, "tests_first": {"type": "boolean"},
                "models": object(
                    json!({"planner": model, "tester": model, "implementer": model,
                           "last_round": model, "reviewer": model}),
                    json!(["planner", "tester", "implementer", "last_round", "reviewer"]),
                ),
                "done_when": list, "risky_areas": list, "reason": text, "brief": text,
            }),
            json!([
                "size",
                "plan",
                "tests_first",
                "models",
                "risky_areas",
                "reason",
                "brief"
            ]),
        ),
        Role::Planner => object(
            json!({
                "summary": text,
                "task_type": {"type": "string", "enum":
                    ["feature", "bugfix", "refactor", "docs", "style", "dependencies"]},
                "steps": list, "interfaces": list, "risky_areas": list, "questions": list,
                "test_approach": text, "add_tests": {"type": "boolean"},
                "libraries": {"type": "array", "items": object(
                    json!({"name": text, "version": text, "question": text}),
                    json!(["name", "question"]),
                )},
                "reading": {"type": "array", "items": object(
                    json!({"file": text, "from": {"type": "integer"},
                        "to": {"type": "integer"}, "why": text,
                        "edit": {"type": "boolean"}}),
                    json!(["file", "why", "edit"]),
                )},
                "notes": text,
            }),
            json!([
                "summary",
                "task_type",
                "steps",
                "risky_areas",
                "questions",
                "reading",
                "notes"
            ]),
        ),
        Role::Tester => object(
            json!({"summary": text, "question": text, "test_command": text,
            "setup_command": text,
            "no_tests": object(
                json!({"expected": {"type": "boolean"}, "reason": text}),
                json!(["expected", "reason"]),
            )}),
            json!(["summary"]),
        ),
        Role::Implementer if owns_tests => object(
            json!({
                "summary": text,
                "question": text,
                "no_tests": object(
                    json!({"expected": {"type": "boolean"}, "reason": text}),
                    json!(["expected", "reason"]),
                ),
            }),
            json!(["summary"]),
        ),
        Role::Implementer => object(
            json!({
                "summary": text,
                "question": text,
                "disputed_test": object(
                    json!({"file": text, "reason": text}),
                    json!(["file", "reason"]),
                ),
            }),
            json!(["summary"]),
        ),
        Role::Scout => object(
            json!({"setup": text, "test": text, "lint": text, "typecheck": text,
                   "build": text, "start": text, "address": text, "why": text}),
            json!(["why"]),
        ),
        Role::Notes => object(
            json!({
                "lines": {"type": "array", "items": object(
                    json!({"text": text, "facts": list}),
                    json!(["text", "facts"]),
                )},
            }),
            json!(["lines"]),
        ),
        Role::Reviewer => object(
            json!({
                "summary": text,
                "done_when": {"type": "array", "items": object(
                    json!({"met": {"type": "boolean"}, "evidence": text,
                        "pictures": {"type": "array", "items": text,
                            "description": "Pictures you took with browse that show this item"}}),
                    json!(["met", "evidence"]),
                )},
                "findings": {"type": "array", "items": object(
                    json!({"blocking": {"type": "boolean"}, "file": text, "description": text,
                        "tests": {"type": "boolean"}, "fix": {"type": "boolean"}}),
                    json!(["blocking", "description"]),
                )},
            }),
            json!(["summary", "done_when", "findings"]),
        ),
        Role::Memory => object(
            json!({
                "memory": text,
                "suggestions": {"type": "array", "items": object(
                    json!({"kind": {"type": "string", "enum": ["check", "rule"]},
                        "mistake": text, "title": text, "text": text}),
                    json!(["kind", "mistake", "title", "text"]),
                )},
            }),
            json!(["memory"]),
        ),
        // each of its two steps answers in its own shape: see below
        Role::Founder => new_project_plan_schema(),
        Role::Chat => object(
            json!({
                "answer": text,
                "tasks": {"type": "array", "items": object(
                    json!({"title": text, "description": text, "done_when": list}),
                    json!(["title", "description", "done_when"]),
                )},
            }),
            json!(["answer", "tasks"]),
        ),
        Role::Review => object(
            json!({
                "summary": text,
                "findings": {"type": "array", "items": object(
                    json!({"blocking": {"type": "boolean"}, "file": text,
                        "line": {"type": "integer"}, "description": text}),
                    json!(["blocking", "description"]),
                )},
                "questions": list,
            }),
            json!(["summary", "findings", "questions"]),
        ),
    }
}
