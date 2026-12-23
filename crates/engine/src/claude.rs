//! Running Claude Code headless inside the sandbox, and checking each run.

use std::fs::{self, File};
use std::io::Write;
use std::ops::ControlFlow;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::agent::{AgentEnd, AgentReport, AgentRequest, AgentRunner, Spent, Usage};
use crate::models::Role;
use crate::process::{self, Cancel};
use crate::sandbox::{task_paths, wsl};

const SETUP_LIMIT: Duration = Duration::from_secs(60);

/// The launch flags from docs/architecture.md. Don't loosen them.
pub fn arguments(request: &AgentRequest) -> Vec<String> {
    let (work, git, runs) = task_paths(&request.task);
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--restricted",
        "--safe-mode",
        "--strict-mcp-config",
        "--permission-prompts",
        "none",
        "--model",
        request.model,
        "--effort",
        request.effort.name(),
        "--tools",
    ]
    .map(String::from)
    .to_vec();
    args.push(request.role.tools().join(","));
    args.push("--append-system-prompt-file".into());
    args.push(format!("{runs}/instructions.md"));
    args.push("--json-schema".into());
    args.push(request.schema.to_string());
    if let Some(session) = &request.resume {
        args.extend(["--resume".into(), session.clone()]);
    }
    if request.role.writes() {
        // Without this the sandbox hides the task's own folders from shell commands.
        let open = json!({"sandbox": {"filesystem": {
            "allowRead": [work, git, "/home/agent/.cargo"]
        }}});
        args.extend(["--permission-mode".into(), "auto".into()]);
        args.extend(["--settings".into(), open.to_string()]);
    }
    args
}

/// Reads the event stream of one run and decides whether it may continue.
pub struct StreamCheck {
    role: Role,
    started: bool,
    limit_reset: Option<u64>,
    usage: Option<Usage>,
    spent: Option<Spent>,
    end: Option<AgentEnd>,
    session: Option<String>,
}

impl StreamCheck {
    pub fn new(role: Role) -> Self {
        Self {
            role,
            started: false,
            limit_reset: None,
            usage: None,
            spent: None,
            end: None,
            session: None,
        }
    }

    /// The session's id, once a start that passed the checks has been seen.
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    fn block(&mut self, reason: impl Into<String>) -> ControlFlow<()> {
        self.end = Some(AgentEnd::Blocked(reason.into()));
        ControlFlow::Break(())
    }

    pub fn line(&mut self, line: &[u8]) -> ControlFlow<()> {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            return ControlFlow::Continue(());
        };
        match (event["type"].as_str(), event["subtype"].as_str()) {
            (Some("system"), Some("init")) => return self.start(&event),
            (Some("rate_limit_event"), _) => return self.rate_limit(&event["rate_limit_info"]),
            (Some("result"), _) => self.result(&event),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn start(&mut self, event: &Value) -> ControlFlow<()> {
        self.started = true;
        if event["apiKeySource"] != "none" {
            return self.block("Claude is using an API key, not the claude.ai plan");
        }
        if event["sandbox_enabled"] != true {
            return self.block("Claude started without its sandbox");
        }
        if event["mcp_servers"]
            .as_array()
            .is_none_or(|a| !a.is_empty())
        {
            return self.block("Claude started with connectors");
        }
        let mut tools: Vec<&str> = event["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|&tool| tool != "StructuredOutput")
            .collect();
        tools.sort_unstable();
        let mut wanted = self.role.tools().to_vec();
        wanted.sort_unstable();
        if tools != wanted {
            return self.block(format!("Claude started with the wrong tools: {tools:?}"));
        }
        self.session = event["session_id"].as_str().map(String::from);
        ControlFlow::Continue(())
    }

    fn rate_limit(&mut self, info: &Value) -> ControlFlow<()> {
        let window = |name: &str| info["unifiedWindows"][name]["utilization"].as_f64();
        if let (Some(five_hour), Some(seven_day)) = (window("five_hour"), window("seven_day")) {
            let resets_at = info["unifiedWindows"]["five_hour"]["resetsAt"].as_u64();
            self.usage = Some(Usage {
                five_hour_start: self.usage.map_or(five_hour, |usage| usage.five_hour_start),
                five_hour,
                seven_day,
                resets_at: resets_at.unwrap_or(0),
            });
        }
        if info["isUsingOverage"] != false {
            return self.block("the run would use paid extra usage");
        }
        if info["status"] == "rejected" {
            self.limit_reset = info["resetsAt"].as_u64();
        }
        ControlFlow::Continue(())
    }

    fn result(&mut self, event: &Value) {
        let count = |name: &str| event["usage"][name].as_u64().unwrap_or(0);
        self.spent = Some(Spent {
            seconds: event["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
            turns: event["num_turns"].as_u64().unwrap_or(0),
            input_tokens: count("input_tokens") + count("cache_creation_input_tokens"),
            cached_tokens: count("cache_read_input_tokens"),
            output_tokens: count("output_tokens"),
            cost_usd: event["total_cost_usd"].as_f64().unwrap_or(0.0),
        });
        // `subtype` says "success" even when the run failed.
        self.end = Some(if event["is_error"] != false {
            match self.limit_reset {
                Some(resets_at) => AgentEnd::UsageLimit { resets_at },
                None => AgentEnd::Failed(format!(
                    "Claude reported an error: {}",
                    event["result"].as_str().unwrap_or("no message")
                )),
            }
        } else if event["structured_output"].is_object() {
            AgentEnd::Ok(event["structured_output"].clone())
        } else {
            AgentEnd::Failed("Claude gave no structured answer".into())
        });
    }

    /// `stopped` explains why the process ended, for a run that reported nothing.
    pub fn finish(self, stopped: &str) -> AgentReport {
        let end = match self.end {
            Some(end @ AgentEnd::Blocked(_)) => end,
            // An answer counts only if the start of the run was checked.
            Some(_) if !self.started => {
                AgentEnd::Blocked("Claude never reported how it started".into())
            }
            Some(end) => end,
            None => match self.limit_reset {
                Some(resets_at) => AgentEnd::UsageLimit { resets_at },
                None => AgentEnd::Failed(format!("Claude stopped without a result: {stopped}")),
            },
        };
        AgentReport {
            end,
            usage: self.usage,
            spent: self.spent,
        }
    }
}

/// The plan's limits as claude.ai counts them now: everything on the account, not only what
/// the app ran.
#[derive(Debug, PartialEq)]
pub struct PlanReading {
    /// Both as a part of 1.
    pub five_hour: f64,
    pub seven_day: f64,
    /// When the 5-hour window ends, as ISO 8601. None while no window is open.
    pub five_hour_resets: Option<String>,
}

const USAGE_QUESTION: &[u8] =
    b"{\"type\":\"control_request\",\"request_id\":\"usage\",\"request\":{\"subtype\":\"get_usage\"}}\n";

fn plan_reading(output: &[u8]) -> Option<PlanReading> {
    output.split(|&byte| byte == b'\n').find_map(|line| {
        let event: Value = serde_json::from_slice(line).ok()?;
        if event["type"] != "control_response" {
            return None;
        }
        let limits = &event["response"]["response"]["rate_limits"];
        let used = |window: &str| Some(limits[window]["utilization"].as_f64()? / 100.0);
        Some(PlanReading {
            five_hour: used("five_hour")?,
            seven_day: used("seven_day")?,
            five_hour_resets: limits["five_hour"]["resets_at"].as_str().map(String::from),
        })
    })
}

/// Asks Claude in the sandbox for the plan's limits. No model is called.
pub fn read_plan_usage() -> Result<PlanReading> {
    let mut command = wsl("bigpace-task");
    command.arg("usage");
    let (finished, output) =
        process::capture(command, USAGE_QUESTION, SETUP_LIMIT, &Cancel::default())?;
    plan_reading(&output).with_context(|| {
        format!(
            "Claude did not say what the plan's limits are: {}",
            finished.stderr.trim()
        )
    })
}

#[derive(Default)]
pub struct ClaudeCli {
    /// Ends the run when its task is stopped or paused.
    pub cancel: Cancel,
}

impl ClaudeCli {
    /// The login must be the claude.ai plan, with no API key anywhere.
    pub fn check_login() -> Result<()> {
        let mut command = wsl("bigpace-task");
        command.arg("auth");
        let (finished, stdout) = process::capture(command, b"", SETUP_LIMIT, &Cancel::default())?;
        let status: Value = serde_json::from_slice(&stdout).with_context(|| {
            format!(
                "could not read the Claude login: {}",
                finished.stderr.trim()
            )
        })?;
        anyhow::ensure!(
            status["authMethod"] == "claude.ai" && status["apiKeySource"].is_null(),
            "Claude in the sandbox is not signed in with a claude.ai plan"
        );
        Ok(())
    }

    fn write_instructions(request: &AgentRequest) -> Result<()> {
        let mut command = wsl("bigpace-task");
        command.args(["instructions", &request.task]);
        let (finished, _) = process::capture(
            command,
            request.instructions.as_bytes(),
            SETUP_LIMIT,
            &Cancel::default(),
        )?;
        anyhow::ensure!(
            finished.ok(),
            "could not write the agent's instructions: {}",
            finished.stderr.trim()
        );
        Ok(())
    }
}

impl AgentRunner for ClaudeCli {
    fn run(&self, request: &AgentRequest, started: &mut dyn FnMut(&str)) -> Result<AgentReport> {
        Self::check_login()?;
        Self::write_instructions(request)?;
        if let Some(folder) = request.log.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut log = File::create(&request.log)?;

        let mut command = wsl("bigpace-task");
        command
            .args(["agent", &request.task])
            .args(arguments(request));
        let mut check = StreamCheck::new(request.role);
        let mut reported = false;
        let finished = process::run(
            command,
            request.prompt.as_bytes(),
            request.role.time_limit(),
            &self.cancel,
            |line| {
                let _ = log.write_all(line);
                let flow = check.line(line);
                if let Some(session) = check.session().filter(|_| !reported) {
                    started(session);
                    reported = true;
                }
                flow
            },
        )?;
        let stopped = if finished.timed_out {
            "it took too long".to_string()
        } else {
            finished.stderr.trim().to_string()
        };
        Ok(check.finish(&stopped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Effort;

    fn request(role: Role) -> AgentRequest {
        AgentRequest {
            task: "t-1".into(),
            role,
            model: "sonnet",
            effort: Effort::Medium,
            prompt: String::new(),
            instructions: String::new(),
            schema: json!({"type": "object"}),
            log: Default::default(),
            resume: None,
        }
    }

    // Shaped like a real run of Claude Code 2.1.355 in the sandbox.
    const INIT: &str = r#"{"type":"system","subtype":"init","apiKeySource":"none","sandbox_enabled":true,"mcp_servers":[],"tools":["Glob","Grep","Read","StructuredOutput"]}"#;
    const LIMITS: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1797963000,"isUsingOverage":false,"unifiedWindows":{"five_hour":{"utilization":0.17},"seven_day":{"utilization":0.02}}}}"#;
    const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false,"structured_output":{"codeword":"BLUE"},"result":"x","duration_ms":7500,"num_turns":3,"total_cost_usd":0.5,"usage":{"input_tokens":6,"cache_creation_input_tokens":100,"cache_read_input_tokens":900,"output_tokens":40}}"#;

    fn report(role: Role, lines: &[&str]) -> AgentReport {
        let mut check = StreamCheck::new(role);
        for line in lines {
            if check.line(line.as_bytes()).is_break() {
                break;
            }
        }
        check.finish("exit 1")
    }

    #[test]
    fn the_plan_limits_are_read_from_claude_s_answer() {
        let answer = br#"{"type":"system","subtype":"init"}
{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"rate_limits":{"five_hour":{"utilization":7,"resets_at":"2026-12-23T04:10:00+00:00"},"seven_day":{"utilization":10,"resets_at":"2026-12-29T01:00:00+00:00"}}}}}"#;
        let reading = plan_reading(answer).unwrap();
        assert_eq!((reading.five_hour, reading.seven_day), (0.07, 0.1));
        assert_eq!(
            reading.five_hour_resets.as_deref(),
            Some("2026-12-23T04:10:00+00:00")
        );
        // an account that reports no limits says nothing, rather than nothing used
        let none = br#"{"type":"control_response","response":{"response":{"rate_limits":null}}}"#;
        assert_eq!(plan_reading(none), None);
    }

    #[test]
    fn a_good_run_gives_its_answer_and_usage() {
        let report = report(Role::Planner, &[INIT, LIMITS, "not json", DONE]);
        assert_eq!(report.end, AgentEnd::Ok(json!({"codeword": "BLUE"})));
        assert_eq!(report.usage.unwrap().five_hour, 0.17);
        let spent = report.spent.unwrap();
        assert_eq!((spent.seconds, spent.turns), (7.5, 3));
        assert_eq!((spent.input_tokens, spent.output_tokens), (106, 40));
    }

    #[test]
    fn a_run_that_breaks_a_safety_rule_is_stopped() {
        for (name, from, to) in [
            (
                "api key",
                r#""apiKeySource":"none""#,
                r#""apiKeySource":"env""#,
            ),
            (
                "no sandbox",
                r#""sandbox_enabled":true"#,
                r#""sandbox_enabled":false"#,
            ),
            ("connector", r#""mcp_servers":[]"#, r#""mcp_servers":[{}]"#),
            ("extra tool", r#""Read""#, r#""Read","Bash""#),
            ("missing tool", r#""Grep","#, ""),
        ] {
            let init = INIT.replace(from, to);
            assert_ne!(init, INIT, "{name}");
            let mut check = StreamCheck::new(Role::Planner);
            assert!(check.line(init.as_bytes()).is_break(), "{name}");
            assert!(
                matches!(check.finish("").end, AgentEnd::Blocked(_)),
                "{name}"
            );
        }
        let overage = LIMITS.replace(r#""isUsingOverage":false"#, r#""isUsingOverage":true"#);
        let end = report(Role::Planner, &[INIT, &overage, DONE]).end;
        assert!(matches!(end, AgentEnd::Blocked(_)));
    }

    #[test]
    fn an_answer_without_a_checked_start_does_not_count() {
        assert!(matches!(
            report(Role::Planner, &[DONE]).end,
            AgentEnd::Blocked(_)
        ));
    }

    #[test]
    fn errors_and_limits_are_told_apart() {
        let failed = DONE.replace(r#""is_error":false"#, r#""is_error":true"#);
        assert!(matches!(
            report(Role::Planner, &[INIT, LIMITS, &failed]).end,
            AgentEnd::Failed(_)
        ));
        let rejected = LIMITS.replace(r#""status":"allowed""#, r#""status":"rejected""#);
        assert_eq!(
            report(Role::Planner, &[INIT, &rejected, &failed]).end,
            AgentEnd::UsageLimit {
                resets_at: 1797963000
            }
        );
        assert!(matches!(
            report(Role::Planner, &[INIT]).end,
            AgentEnd::Failed(_)
        ));
    }

    #[test]
    fn a_resumed_run_names_its_session_and_the_start_gives_it() {
        let mut resumed = request(Role::Planner);
        resumed.resume = Some("abc".into());
        let args = arguments(&resumed);
        let position = args.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(args[position + 1], "abc");

        let mut check = StreamCheck::new(Role::Planner);
        let init = INIT.replace("{\"type\"", "{\"session_id\":\"s-1\",\"type\"");
        let _ = check.line(init.as_bytes());
        assert_eq!(check.session(), Some("s-1"));
    }

    #[test]
    fn the_notes_agent_gets_no_tools() {
        let args = arguments(&request(Role::Notes));
        let position = args.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(args[position + 1], "");

        let init = INIT.replace(r#""Glob","Grep","Read","#, "");
        assert!(
            StreamCheck::new(Role::Notes)
                .line(init.as_bytes())
                .is_continue()
        );
        assert!(
            StreamCheck::new(Role::Notes)
                .line(INIT.as_bytes())
                .is_break()
        );
    }

    #[test]
    fn every_run_gets_the_isolation_flags() {
        for role in [
            Role::Planner,
            Role::Tester,
            Role::Implementer,
            Role::Reviewer,
            Role::Notes,
        ] {
            let args = arguments(&request(role));
            for flag in ["--restricted", "--safe-mode", "--strict-mcp-config"] {
                assert!(args.iter().any(|a| a == flag), "{flag}");
            }
            let position = args.iter().position(|a| a == "--permission-prompts");
            assert_eq!(args[position.unwrap() + 1], "none");
            let position = args.iter().position(|a| a == "--effort");
            assert_eq!(args[position.unwrap() + 1], "medium");
            assert!(!args.iter().any(|a| a.contains("dangerously")));
            assert_eq!(args.iter().any(|a| a == "--settings"), role.writes());
        }
    }
}
