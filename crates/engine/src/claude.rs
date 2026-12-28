//! Running Claude Code headless inside the sandbox, and checking each run.

use std::fs::{self, File};
use std::io::Write;
use std::ops::ControlFlow;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::agent::{AgentEnd, AgentReport, AgentRequest, AgentRunner, Spent, Usage};
use crate::billing::Billing;
use crate::lookup;
use crate::mcp::{self, Tools};
use crate::models::Role;
use crate::process::{self, Cancel};
use crate::sandbox::{task_paths, wsl};
use crate::settings::MOST_TOOLS;
use crate::skills;

const SETUP_LIMIT: Duration = Duration::from_secs(60);
/// The variable a run on API credits gets its key in, and what Claude then says it uses.
const KEY_VARIABLE: &str = "ANTHROPIC_API_KEY";
/// How bigpace-task exits when no API key is saved.
const NO_KEY: i32 = 10;

/// The launch flags from docs/architecture.md. Don't loosen them.
pub fn arguments(request: &AgentRequest, served: &Expected) -> Vec<String> {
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
    args.push(built_in_tools(request.role, served.looks_up).join(","));
    if served.any() {
        // the app is talked with over the same streams: it serves these tools
        args.extend(["--input-format".into(), "stream-json".into()]);
        let allowed: Vec<String> = served
            .looks_up
            .then(|| lookup::SEARCH.to_string())
            .into_iter()
            .chain(served.tools.iter().cloned())
            .collect();
        args.extend(["--allowedTools".into(), allowed.join(",")]);
    }
    args.push("--append-system-prompt-file".into());
    args.push(format!("{runs}/instructions.md"));
    args.push("--json-schema".into());
    args.push(request.schema.to_string());
    if let Some(session) = &request.resume {
        args.extend(["--resume".into(), session.clone()]);
    }
    if request.role.runs_commands() {
        // Without this the sandbox hides the task's own folders from shell commands.
        let open = json!({"sandbox": {"filesystem": {
            "allowRead": [work, git, "/home/agent/.cargo"]
        }}});
        args.extend(["--permission-mode".into(), "auto".into()]);
        args.extend(["--settings".into(), open.to_string()]);
    }
    args
}

/// What `bigpace-task` is called with: how the run is paid for, its task, whether its commands
/// get the network, and then what Claude is launched with.
fn task_arguments(request: &AgentRequest, served: &Expected) -> Vec<String> {
    // only this way in gets the key
    let agent = match request.billing {
        Billing::Plan => "agent",
        Billing::Credits => "api-agent",
    };
    let mut args = vec![agent.to_string(), request.task.clone()];
    if request.reach.open_network {
        args.push("--open-network".into());
    }
    args.extend(arguments(request, served));
    args
}

/// The built-in tools of a run.
fn built_in_tools(role: Role, looks_up: bool) -> Vec<&'static str> {
    let mut tools = role.tools().to_vec();
    if looks_up {
        tools.push(lookup::SEARCH);
    }
    tools
}

/// What a run is to get from the app, to launch it with and to check its start against.
#[derive(Debug, Default)]
pub struct Expected {
    looks_up: bool,
    servers: Vec<String>,
    tools: Vec<String>,
}

impl Expected {
    fn of(looks_up: bool, served: &[Box<dyn Tools + '_>]) -> Self {
        Self {
            looks_up,
            servers: served.iter().map(|one| one.server().to_string()).collect(),
            tools: served.iter().flat_map(|one| one.names()).collect(),
        }
    }

    fn any(&self) -> bool {
        !self.servers.is_empty()
    }
}

/// What a run that gets tools from the app is told first: which servers it serves, and then
/// the task.
fn opening(prompt: &str, servers: &[String]) -> Vec<u8> {
    let tools = json!({"type": "control_request", "request_id": "start",
        "request": {"subtype": "initialize", "sdkMcpServers": servers}});
    let task = json!({"type": "user", "session_id": "", "parent_tool_use_id": null,
        "message": {"role": "user", "content": prompt}});
    format!("{tools}\n{task}\n").into_bytes()
}

/// What the app answers where Claude asks it something during a run, as a line to send.
/// `started` says the run passed its checks: nothing is looked up before that.
fn answer(
    event: &Value,
    served: &[Box<dyn Tools + '_>],
    started: bool,
) -> Option<(Vec<u8>, Option<String>)> {
    if event["type"] != "control_request" {
        return None;
    }
    let id = &event["request_id"];
    let message = &event["request"]["message"];
    let asked = event["request"]["subtype"] == "mcp_message"
        && (started || message["method"] != "tools/call");
    let server = served
        .iter()
        .find(|one| event["request"]["server_name"] == one.server());
    let (response, looked_up) = if let Some(server) = server.filter(|_| asked) {
        let reply = server.answer(message);
        let response = json!({"subtype": "success", "request_id": id,
            "response": {"mcp_response": reply.message}});
        (response, reply.looked_up)
    } else {
        // such as asking permission: there is nobody to ask here
        let response = json!({"subtype": "error", "request_id": id, "error": "not available"});
        (response, None)
    };
    let line = json!({"type": "control_response", "response": response});
    Some((format!("{line}\n").into_bytes(), looked_up))
}

/// Reads the event stream of one run and decides whether it may continue.
pub struct StreamCheck {
    role: Role,
    billing: Billing,
    served: Expected,
    looked_up: Vec<String>,
    started: bool,
    limit_reset: Option<u64>,
    usage: Option<Usage>,
    spent: Option<Spent>,
    end: Option<AgentEnd>,
    session: Option<String>,
}

impl StreamCheck {
    pub fn new(role: Role, billing: Billing, served: Expected) -> Self {
        Self {
            role,
            billing,
            served,
            looked_up: Vec::new(),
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
            (Some("assistant"), _) => self.searched(&event["message"]["content"]),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    /// Notes something looked up, as long as the list stays readable.
    fn note(&mut self, what: String) {
        const MOST: usize = 40;
        if self.looked_up.len() < MOST {
            self.looked_up.push(what);
        }
    }

    /// The web searches Claude runs itself.
    fn searched(&mut self, content: &Value) {
        for part in content.as_array().into_iter().flatten() {
            if part["type"] == "tool_use"
                && part["name"] == lookup::SEARCH
                && let Some(query) = part["input"]["query"].as_str()
            {
                self.note(format!("the web: {query}"));
            }
        }
    }

    fn start(&mut self, event: &Value) -> ControlFlow<()> {
        self.started = true;
        // the run must be paid with what was chosen, and nothing else
        match self.billing {
            Billing::Plan if event["apiKeySource"] != "none" => {
                return self.block("Claude is using an API key, not the claude.ai plan");
            }
            Billing::Credits if event["apiKeySource"] != KEY_VARIABLE => {
                return self.block("Claude is not using the saved API key");
            }
            _ => {}
        }
        if event["sandbox_enabled"] != true {
            return self.block("Claude started without its sandbox");
        }
        // none, or the ones the app itself serves
        let mut servers: Vec<&str> = event["mcp_servers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|server| match server["source"] == "sdk" {
                true => server["name"].as_str().unwrap_or_default(),
                false => "",
            })
            .collect();
        servers.sort_unstable();
        let mut expected: Vec<&str> = self.served.servers.iter().map(String::as_str).collect();
        expected.sort_unstable();
        if !event["mcp_servers"].is_array() || servers != expected {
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
        let mut wanted = built_in_tools(self.role, self.served.looks_up);
        wanted.extend(self.served.tools.iter().map(String::as_str));
        wanted.sort_unstable();
        if tools != wanted {
            return self.block(format!("Claude started with the wrong tools: {tools:?}"));
        }
        self.session = event["session_id"].as_str().map(String::from);
        ControlFlow::Continue(())
    }

    fn rate_limit(&mut self, info: &Value) -> ControlFlow<()> {
        // these are the plan's limits: they say nothing about a run paid with credits
        if self.billing == Billing::Credits {
            return ControlFlow::Continue(());
        }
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
        self.end = Some(if let Some(why) = self.unpaid(event) {
            AgentEnd::Unpaid(why)
        } else if event["is_error"] != false {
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

    /// Why API credits could not pay for a run that failed, if that is what happened.
    fn unpaid(&self, event: &Value) -> Option<String> {
        if self.billing != Billing::Credits || event["is_error"] != true {
            return None;
        }
        let said = event["result"].as_str().unwrap_or_default();
        match event["api_error_status"].as_u64() {
            Some(401 | 403) => Some(format!("Anthropic refused the API key: {said}")),
            _ if said.to_lowercase().contains("credit balance is too low") => {
                Some("The API credit balance is too low".into())
            }
            _ => None,
        }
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
            looked_up: self.looked_up,
            unreached: Vec::new(),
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

/// Runs `bigpace-task key`, with `input` on stdin. None when no key is saved.
fn key_command(what: &str, input: &[u8]) -> Result<Option<String>> {
    let mut command = wsl("bigpace-task");
    command.args(["key", what]);
    let (finished, output) = process::capture(command, input, SETUP_LIMIT, &Cancel::default())?;
    if finished.ok() {
        return Ok(Some(String::from_utf8_lossy(&output).trim().to_string()));
    }
    if finished.code == Some(NO_KEY) {
        return Ok(None);
    }
    let said = finished.stderr.trim();
    match said.strip_prefix("bigpace-task: ") {
        // what it has to say about the key itself
        Some(why) if why.contains("key") && !why.contains("subcommand") => anyhow::bail!("{why}"),
        _ => anyhow::bail!(
            "the sandbox can't keep an API key. Rebuild it with `bash \
             scripts/sandbox/provision.sh`: {said}"
        ),
    }
}

pub fn api_key_saved() -> Result<bool> {
    Ok(key_command("status", b"")?.is_some())
}

/// Keeps the key inside the sandbox, after asking Anthropic about it. `false` if Anthropic could
/// not be reached to check it. The key is only ever sent on stdin.
pub fn save_api_key(key: &str) -> Result<bool> {
    let line = format!("{}\n", key.trim());
    Ok(key_command("set", line.as_bytes())?.as_deref() == Some("checked"))
}

pub fn remove_api_key() -> Result<()> {
    key_command("remove", b"")?;
    Ok(())
}

impl ClaudeCli {
    /// Claude in the sandbox must be able to pay the way asked: signed in with the claude.ai plan,
    /// with no API key anywhere, or given the saved key.
    pub fn check_login(billing: Billing) -> Result<()> {
        let mut command = wsl("bigpace-task");
        command.arg(match billing {
            Billing::Plan => "auth",
            Billing::Credits => "api-auth",
        });
        let (finished, stdout) = process::capture(command, b"", SETUP_LIMIT, &Cancel::default())?;
        let status: Value = serde_json::from_slice(&stdout).with_context(|| {
            format!(
                "could not read the Claude login: {}",
                finished.stderr.trim()
            )
        })?;
        match billing {
            Billing::Plan => anyhow::ensure!(
                status["authMethod"] == "claude.ai" && status["apiKeySource"].is_null(),
                "Claude in the sandbox is not signed in with a claude.ai plan"
            ),
            Billing::Credits => anyhow::ensure!(
                status["apiKeySource"] == KEY_VARIABLE,
                "Claude in the sandbox does not use the saved API key"
            ),
        }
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
        if request.billing == Billing::Credits && !api_key_saved()? {
            return Ok(AgentReport {
                end: AgentEnd::Unpaid("No API key is saved. Add one in Settings > Billing".into()),
                usage: None,
                spent: None,
                looked_up: Vec::new(),
                unreached: Vec::new(),
            });
        }
        Self::check_login(request.billing)?;
        Self::write_instructions(request)?;
        if let Some(folder) = request.log.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut log = File::create(&request.log)?;

        // the tools are asked for before the run: it is launched with exactly these
        let looks_up = request.reach.lookup.is_some();
        let mut served: Vec<Box<dyn Tools + '_>> = Vec::new();
        if let Some(sites) = &request.reach.lookup {
            served.push(Box::new(lookup::Server::new(sites, &lookup::Http)));
        }
        if !request.reach.skills.is_empty() {
            served.push(Box::new(skills::Server(&request.reach.skills)));
        }
        if let Some(install) = request.install {
            served.push(Box::new(install));
        }
        let mut unreached = Vec::new();
        let mut room = MOST_TOOLS;
        for server in &request.reach.servers {
            let name = &server.name;
            match mcp::Served::connect(&mcp::Https, server, room) {
                Ok(connected) if connected.names().is_empty() => {
                    unreached.push(format!("{name} gave none of the chosen tools"));
                }
                Ok(connected) => {
                    room -= connected.names().len();
                    served.push(Box::new(connected));
                }
                Err(error) => unreached.push(format!("couldn't reach {name}: {error:#}")),
            }
        }
        let expected = Expected::of(looks_up, &served);

        let mut command = wsl("bigpace-task");
        command.args(task_arguments(request, &expected));
        let serves = expected.any();
        let prompt = if serves {
            opening(&request.prompt, &expected.servers)
        } else {
            request.prompt.clone().into_bytes()
        };
        let mut check = StreamCheck::new(request.role, request.billing, expected);
        let mut reported = false;
        let mut read = |line: &[u8]| {
            let _ = log.write_all(line);
            let flow = check.line(line);
            if let Some(session) = check.session().filter(|_| !reported) {
                started(session);
                reported = true;
            }
            flow
        };
        let limit = request.role.time_limit();
        let mut looked_up = Vec::new();
        let finished = if serves {
            let mut passed = false;
            process::converse(command, &prompt, limit, &self.cancel, |line, input| {
                let flow = read(line);
                let Ok(event) = serde_json::from_slice::<Value>(line) else {
                    return flow;
                };
                passed |= event["subtype"] == "init" && flow.is_continue();
                if let Some((said, what)) = answer(&event, &served, passed) {
                    looked_up.extend(what);
                    input.send(said);
                }
                // with its input open, Claude would wait for another task
                if event["type"] == "result" {
                    input.close();
                }
                flow
            })?
        } else {
            process::run(command, &prompt, limit, &self.cancel, &mut read)?
        };
        let stopped = if finished.timed_out {
            "it took too long".to_string()
        } else {
            finished.stderr.trim().to_string()
        };
        for what in looked_up {
            check.note(what);
        }
        let mut report = check.finish(&stopped);
        report.unreached = unreached;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Reach;
    use crate::settings::McpServer;
    use crate::task::Effort;

    #[test]
    fn only_a_trusted_project_s_run_gets_the_network() {
        let mut asked = request(Role::Implementer);
        let plain = task_arguments(&asked, &Expected::default());
        assert_eq!(plain[..3], ["agent", "t-1", "-p"]);

        asked.reach.open_network = true;
        asked.billing = Billing::Credits;
        let open = task_arguments(&asked, &Expected::default());
        assert_eq!(open[..4], ["api-agent", "t-1", "--open-network", "-p"]);
        // the launch flags themselves are the same
        assert_eq!(open[3..], plain[2..]);
    }

    #[test]
    fn the_skills_tool_is_one_the_app_serves() {
        let skills = [skills::Skill::default()];
        let served: Vec<Box<dyn Tools + '_>> = vec![Box::new(skills::Server(&skills))];
        let args = arguments(&request(Role::Planner), &Expected::of(false, &served));
        let after = |flag: &str| &args[args.iter().position(|a| a == flag).unwrap() + 1];
        assert_eq!(after("--allowedTools"), "mcp__skills__open");
        // no search comes with it: looking things up is a project's own choice
        assert_eq!(after("--tools"), "Read,Grep,Glob,Bash");
    }

    /// The documentation tools, as a run that may look things up is served them.
    fn docs(sites: &[String]) -> Vec<Box<dyn Tools + '_>> {
        vec![Box::new(lookup::Server::new(sites, &lookup::Http))]
    }

    fn served(looks_up: bool) -> Expected {
        match looks_up {
            true => Expected::of(true, &docs(&[])),
            false => Expected::default(),
        }
    }

    fn unserved(request: &AgentRequest) -> Vec<String> {
        arguments(request, &Expected::default())
    }

    fn request(role: Role) -> AgentRequest<'static> {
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
            billing: Billing::Plan,
            reach: Reach::default(),
            install: None,
        }
    }

    // Shaped like a real run of Claude Code 2.1.355 in the sandbox.
    const INIT: &str = r#"{"type":"system","subtype":"init","apiKeySource":"none","sandbox_enabled":true,"mcp_servers":[],"tools":["Bash","Glob","Grep","Read","StructuredOutput"]}"#;
    const LIMITS: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1797963000,"isUsingOverage":false,"unifiedWindows":{"five_hour":{"utilization":0.17},"seven_day":{"utilization":0.02}}}}"#;
    const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false,"structured_output":{"codeword":"BLUE"},"result":"x","duration_ms":7500,"num_turns":3,"total_cost_usd":0.5,"usage":{"input_tokens":6,"cache_creation_input_tokens":100,"cache_read_input_tokens":900,"output_tokens":40}}"#;

    fn report(role: Role, lines: &[&str]) -> AgentReport {
        paid(Billing::Plan, role, lines)
    }

    fn paid(billing: Billing, role: Role, lines: &[&str]) -> AgentReport {
        let mut check = StreamCheck::new(role, billing, Expected::default());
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
            ("extra tool", r#""Read""#, r#""Read","Edit""#),
            ("missing tool", r#""Grep","#, ""),
        ] {
            let init = INIT.replace(from, to);
            assert_ne!(init, INIT, "{name}");
            let mut check = StreamCheck::new(Role::Planner, Billing::Plan, Expected::default());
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
    fn a_run_on_api_credits_must_use_the_saved_key_and_nothing_else() {
        let keyed = INIT.replace(
            r#""apiKeySource":"none""#,
            r#""apiKeySource":"ANTHROPIC_API_KEY""#,
        );
        let answered = |init: &str| paid(Billing::Credits, Role::Planner, &[init, DONE]).end;
        assert!(matches!(answered(&keyed), AgentEnd::Ok(_)));
        // the plan's login, or a key from somewhere else
        assert!(matches!(answered(INIT), AgentEnd::Blocked(_)));
        let helper = keyed.replace("ANTHROPIC_API_KEY", "apiKeyHelper");
        assert!(matches!(answered(&helper), AgentEnd::Blocked(_)));
        // the other way round: the plan was chosen
        let end = report(Role::Planner, &[&keyed, DONE]).end;
        assert!(matches!(end, AgentEnd::Blocked(_)));
        // the plan's limits say nothing about credits
        let overage = LIMITS.replace(r#""isUsingOverage":false"#, r#""isUsingOverage":true"#);
        let report = paid(Billing::Credits, Role::Planner, &[&keyed, &overage, DONE]);
        assert!(matches!(report.end, AgentEnd::Ok(_)));
        assert_eq!(report.usage, None);
    }

    #[test]
    fn credits_that_cannot_pay_are_told_apart_from_other_failures() {
        let keyed = INIT.replace(
            r#""apiKeySource":"none""#,
            r#""apiKeySource":"ANTHROPIC_API_KEY""#,
        );
        // as Claude Code 2.1.355 reports them
        let failed = |status: u16, said: &str| {
            json!({"type": "result", "subtype": "success", "is_error": true,
                   "api_error_status": status, "result": said})
            .to_string()
        };
        let end =
            |billing, init: &str, result: &str| paid(billing, Role::Planner, &[init, result]).end;
        for result in [
            failed(400, "Credit balance is too low"),
            failed(401, "Invalid API key \u{b7} Fix external API key"),
        ] {
            let end = end(Billing::Credits, &keyed, &result);
            assert!(matches!(end, AgentEnd::Unpaid(_)), "{end:?}");
        }
        let other = end(Billing::Credits, &keyed, &failed(529, "Overloaded"));
        assert!(matches!(other, AgentEnd::Failed(_)));
        // on the plan a refused sign-in is an ordinary failure
        let plan = end(Billing::Plan, INIT, &failed(401, "Please run /login"));
        assert!(matches!(plan, AgentEnd::Failed(_)));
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
        let args = unserved(&resumed);
        let position = args.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(args[position + 1], "abc");

        let mut check = StreamCheck::new(Role::Planner, Billing::Plan, Expected::default());
        let init = INIT.replace("{\"type\"", "{\"session_id\":\"s-1\",\"type\"");
        let _ = check.line(init.as_bytes());
        assert_eq!(check.session(), Some("s-1"));
    }

    #[test]
    fn the_notes_agent_gets_no_tools() {
        let args = unserved(&request(Role::Notes));
        let position = args.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(args[position + 1], "");

        let init = INIT.replace(r#""Bash","Glob","Grep","Read","#, "");
        assert!(
            StreamCheck::new(Role::Notes, Billing::Plan, Expected::default())
                .line(init.as_bytes())
                .is_continue()
        );
        assert!(
            StreamCheck::new(Role::Notes, Billing::Plan, Expected::default())
                .line(INIT.as_bytes())
                .is_break()
        );
    }

    /// The whole way there and back with a real agent, which uses a little of the plan:
    /// `cargo test -p bigpace-engine -- --ignored looks_something_up`.
    #[test]
    #[ignore = "needs the bigpace WSL distribution, the network and the plan"]
    fn a_real_agent_looks_something_up() {
        use crate::sandbox::{Sandbox, WslSandbox, host_git};

        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path();
        host_git(repo, &["init", "-q", "-b", "main"]).unwrap();
        let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "start"];
        host_git(repo, &[&who[..], &commit[..]].concat()).unwrap();
        let sandbox = WslSandbox {
            temp: repo.to_path_buf(),
            cancel: Cancel::default(),
        };
        let task = "test-lookup";
        sandbox.create(task, repo, "main", "work").unwrap();

        let mut asking = request(Role::Planner);
        asking.task = task.into();
        asking.model = "haiku";
        asking.effort = Effort::Low;
        asking.reach.lookup = Some(vec!["docs.rs".into()]);
        // and a connected server, reached the way one added in Settings is
        asking.reach.servers = vec![McpServer {
            name: "ctx-7".into(),
            url: "https://mcp.context7.com/mcp".into(),
            token_env: None,
            tools: vec!["resolve-library-id".into()],
        }];
        // and a skill of the project's
        let skill = "---\ndescription: What the secret word is\n---\nThe word is marmalade.\n";
        asking.reach.skills = crate::pipeline::tests::repository_with(
            &[(".claude/skills/secret-word/SKILL.md", skill)],
            &[],
            |repo| skills::read(repo, "HEAD"),
        )
        .unwrap();
        asking.instructions =
            crate::prompts::instructions(Role::Planner, false, None, None, None, &asking.reach);
        asking.prompt = "Do all five, in order: find_library for the Rust library ureq; \
                         library_docs about turning redirects off, with the id you found; \
                         read_page https://docs.rs/ureq; resolve-library-id for serde; open \
                         the skill secret-word. Then answer with the ureq id and the word."
            .into();
        asking.schema = json!({"type": "object",
            "properties": {"id": {"type": "string"}, "word": {"type": "string"}},
            "required": ["id", "word"]});
        asking.log = repo.join("run.jsonl");
        let report = ClaudeCli::default().run(&asking, &mut |_| {}).unwrap();
        sandbox.remove(task).unwrap();

        let log = std::fs::read_to_string(repo.join("run.jsonl")).unwrap_or_default();
        assert!(
            matches!(report.end, AgentEnd::Ok(_)),
            "{:?}\n{log}",
            report.end
        );
        let looked_up = report.looked_up.join("\n");
        assert!(report.unreached.is_empty(), "{:?}", report.unreached);
        for wanted in [
            "libraries called",
            "Context7 /",
            "page https://docs.rs/ureq",
            "ctx-7 resolve-library-id",
            "the skill secret-word",
        ] {
            assert!(looked_up.contains(wanted), "{looked_up}");
        }
        assert!(log.contains("marmalade"), "{log}");
        // the tools answered, not only were called
        assert!(!log.contains("\"is_error\":true,\"tool_use_id\""), "{log}");
        println!("{looked_up}");
    }

    #[test]
    fn looking_up_adds_only_the_search_and_the_app_s_own_tools() {
        let mut asking = request(Role::Reviewer);
        asking.reach.lookup = Some(vec!["docs.rs".into()]);
        let args = arguments(&asking, &served(true));
        let value = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
        assert_eq!(value("--tools"), "Read,Grep,Glob,Bash,WebSearch");
        assert_eq!(
            value("--allowedTools"),
            "WebSearch,mcp__docs__find_library,mcp__docs__library_docs,mcp__docs__read_page"
        );
        assert_eq!(value("--input-format"), "stream-json");
        // the isolation is the same
        for flag in ["--restricted", "--safe-mode", "--strict-mcp-config"] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        assert!(
            !unserved(&request(Role::Reviewer))
                .iter()
                .any(|a| a == "--input-format")
        );

        // the run is told of the server first, then of the task
        let servers = served(true).servers;
        let opening = String::from_utf8(opening("Do \"it\"\nnow", &servers)).unwrap();
        let lines: Vec<Value> = opening
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["request"]["sdkMcpServers"], json!(["docs"]));
        assert_eq!(lines[1]["message"]["content"], "Do \"it\"\nnow");
    }

    #[test]
    fn a_run_that_looks_up_must_start_with_exactly_that() {
        let init = json!({"type": "system", "subtype": "init", "apiKeySource": "none",
            "sandbox_enabled": true,
            "mcp_servers": [{"name": "docs", "status": "connected", "source": "sdk"}],
            "tools": ["Bash", "Glob", "Grep", "Read", "StructuredOutput", "WebSearch",
                "mcp__docs__find_library", "mcp__docs__library_docs", "mcp__docs__read_page"]})
        .to_string();
        let starts = |init: &str, looks_up: bool| {
            StreamCheck::new(Role::Planner, Billing::Plan, served(looks_up))
                .line(init.as_bytes())
                .is_continue()
        };
        assert!(starts(&init, true));
        // not where the project doesn't allow it
        assert!(!starts(&init, false));
        // and nothing else in the server's place
        for (from, to) in [
            (r#""name":"docs""#, r#""name":"notion""#),
            (r#""source":"sdk""#, r#""source":"claudeai""#),
            (
                r#"[{"name":"docs""#,
                r#"[{"name":"extra","source":"sdk"},{"name":"docs""#,
            ),
            (r#""WebSearch""#, r#""WebSearch","WebFetch""#),
        ] {
            let other = init.replace(from, to);
            assert_ne!(other, init, "{from}");
            assert!(!starts(&other, true), "{to}");
        }
        // without the tools it was promised, the run is stopped as well
        assert!(!starts(INIT, true));
    }

    #[test]
    fn the_app_answers_for_its_server_once_the_start_passed() {
        let sites = vec!["docs.rs".to_string()];
        let server = docs(&sites);
        let ask = |method: &str, started: bool| -> Value {
            let event = json!({"type": "control_request", "request_id": "r1",
                "request": {"subtype": "mcp_message", "server_name": "docs",
                    "message": {"jsonrpc": "2.0", "id": 1, "method": method,
                        "params": {"name": "nothing", "arguments": {}}}}});
            let (said, _) = answer(&event, &server, started).unwrap();
            serde_json::from_slice(&said).unwrap()
        };
        let listed = ask("tools/list", false);
        assert_eq!(listed["response"]["request_id"], "r1");
        let tools = &listed["response"]["response"]["mcp_response"]["result"]["tools"];
        assert_eq!(tools.as_array().unwrap().len(), 3);
        // no call before the run is known to be what it should be
        assert_eq!(ask("tools/call", false)["response"]["subtype"], "error");
        assert_eq!(ask("tools/call", true)["response"]["subtype"], "success");

        let permission = json!({"type": "control_request", "request_id": "r2",
            "request": {"subtype": "can_use_tool", "tool_name": "WebFetch"}});
        let (said, _) = answer(&permission, &server, true).unwrap();
        let said: Value = serde_json::from_slice(&said).unwrap();
        assert_eq!(said["response"]["subtype"], "error");
        assert!(answer(&json!({"type": "assistant"}), &server, true).is_none());
    }

    #[test]
    fn web_searches_are_noted() {
        let searched = json!({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "Looking."},
            {"type": "tool_use", "name": "WebSearch", "input": {"query": "ureq redirects"}},
        ]}})
        .to_string();
        let report = report(Role::Planner, &[INIT, &searched, DONE]);
        assert_eq!(report.looked_up, ["the web: ureq redirects"]);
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
            let args = unserved(&request(role));
            for flag in ["--restricted", "--safe-mode", "--strict-mcp-config"] {
                assert!(args.iter().any(|a| a == flag), "{flag}");
            }
            let position = args.iter().position(|a| a == "--permission-prompts");
            assert_eq!(args[position.unwrap() + 1], "none");
            let position = args.iter().position(|a| a == "--effort");
            assert_eq!(args[position.unwrap() + 1], "medium");
            assert!(!args.iter().any(|a| a.contains("dangerously")));
            // only a role that runs commands needs the task's folders opened to them
            assert_eq!(args.iter().any(|a| a == "--settings"), role.runs_commands());
        }
    }
}
