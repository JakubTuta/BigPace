//! Tools the app serves to an agent over Claude's own input stream, and the servers the person
//! connected (MCP over HTTPS), whose tools it passes on. The app is their client: nothing in the
//! sandbox gets network, no launch flag is loosened, only the tools the person ticked are
//! passed on, and never one the server says changes something.

use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};

use crate::settings::McpServer;

/// What the app says back to one message, and what was looked up, to put on the task.
pub struct Reply {
    pub message: Value,
    pub looked_up: Option<String>,
}

/// Tools the app serves to an agent.
pub trait Tools {
    /// The name agents see them under.
    fn server(&self) -> &str;
    /// Their full names, as Claude knows them.
    fn names(&self) -> Vec<String>;
    /// Answers one message of the protocol.
    fn answer(&self, message: &Value) -> Reply;
}

/// So that tools made elsewhere can be served beside the ones made for a run.
impl<T: Tools + ?Sized> Tools for &T {
    fn server(&self) -> &str {
        (**self).server()
    }

    fn names(&self) -> Vec<String> {
        (**self).names()
    }

    fn answer(&self, message: &Value) -> Reply {
        (**self).answer(message)
    }
}

/// The protocol's side of serving tools: `list` describes them, `call` runs one and gives the
/// result and what to note.
pub fn serve(
    message: &Value,
    server: &str,
    list: impl FnOnce() -> Value,
    call: impl FnOnce(&str, &Value) -> (Value, Option<String>),
) -> Reply {
    let mut looked_up = None;
    let result = match message["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": message["params"]["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": server, "version": env!("CARGO_PKG_VERSION")},
        }),
        Some("tools/list") => json!({ "tools": list() }),
        Some("tools/call") => {
            let name = message["params"]["name"].as_str().unwrap_or_default();
            let (result, note) = call(name, &message["params"]["arguments"]);
            looked_up = note;
            result
        }
        _ => json!({}),
    };
    Reply {
        message: json!({"jsonrpc": "2.0", "id": message["id"], "result": result}),
        looked_up,
    }
}

/// A tool's result that is only words.
pub fn said(text: impl Into<String>, failed: bool) -> Value {
    json!({"content": [{"type": "text", "text": text.into()}], "isError": failed})
}

const WAIT: Duration = Duration::from_secs(60);
/// Bytes read of one answer.
const MOST_DOWNLOADED: u64 = 4_000_000;
/// Characters of a tool's words given to the agent.
const MOST_SHOWN: usize = 40_000;
/// Base64 characters of one picture.
const LARGEST_PICTURE: usize = 2_000_000;
/// Pages of the tool list that are asked for.
const MOST_PAGES: usize = 10;
/// Characters of a tool's description passed on.
const LONGEST_DESCRIPTION: usize = 800;
/// The name Claude gives a tool can be this long.
const LONGEST_NAME: usize = 64;

/// The version spoken to a server that keeps sessions, and to one that doesn't.
const WITH_SESSIONS: &str = "2025-06-18";
const WITHOUT_SESSIONS: &str = "2026-07-28";

/// What came back from sending one message.
pub struct Sent {
    pub status: u16,
    pub session: Option<String>,
    /// The response to the message's id, if there was one.
    pub reply: Option<Value>,
}

/// How the app reaches a server; tests fake it.
pub trait Post {
    fn post(&self, url: &str, headers: &[(&str, String)], body: &Value) -> Result<Sent>;
}

/// How the app calls out. It follows no redirect by itself, which would take a token somewhere
/// the person didn't name, and hands back an answer whatever its status says.
pub(crate) fn https_agent(wait: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(wait))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .https_only(true)
        .user_agent("bigpace")
        .build()
        .into()
}

pub struct Https;

impl Post for Https {
    fn post(&self, url: &str, headers: &[(&str, String)], body: &Value) -> Result<Sent> {
        let agent = https_agent(WAIT);
        let mut request = agent.post(url);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        let mut response = request.send(body.to_string())?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(String::from)
        };
        let status = response.status().as_u16();
        let (kind, session) = (
            header("content-type").unwrap_or_default(),
            header("mcp-session-id"),
        );
        let reader = response
            .body_mut()
            .with_config()
            .limit(MOST_DOWNLOADED)
            .reader();
        let reply = read_reply(&kind, BufReader::new(reader), &body["id"])?;
        Ok(Sent {
            status,
            session,
            reply,
        })
    }
}

/// The response with this id in an answer that is one JSON message or a stream of events.
fn read_reply(kind: &str, mut reader: impl BufRead, id: &Value) -> Result<Option<Value>> {
    let ours = |text: &str| {
        let value: Value = serde_json::from_str(text).ok()?;
        let answers = value.get("result").is_some() || value.get("error").is_some();
        // an error about a message that wasn't understood carries no id
        (answers && (value["id"] == *id || value["id"].is_null())).then_some(value)
    };
    if !kind.starts_with("text/event-stream") {
        let mut text = String::new();
        reader.read_to_string(&mut text)?;
        return Ok(ours(&text));
    }
    let mut data = String::new();
    for line in reader.lines() {
        let line = line?;
        if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        } else if line.is_empty() {
            // the stream may stay open after it: stop as soon as the answer is there
            if let Some(found) = ours(&data) {
                return Ok(Some(found));
            }
            data.clear();
        }
    }
    Ok(ours(&data))
}

/// One of a server's tools.
#[derive(Debug, Clone, Serialize)]
pub struct RemoteTool {
    pub name: String,
    pub description: String,
    #[serde(skip)]
    pub schema: Value,
    /// Whether the server says it only reads. None where it says nothing either way.
    pub reads: Option<bool>,
}

/// What a server's notes on a tool say about whether it only reads.
fn reads(annotations: &Value) -> Option<bool> {
    let hint = |which: &str| annotations[which].as_bool();
    match (hint("readOnlyHint"), hint("destructiveHint")) {
        (Some(true), destructive) => Some(destructive != Some(true)),
        (None, None) => None,
        // it says so, or speaks of what it would destroy, which only a writing tool has
        _ => Some(false),
    }
}

/// A connection to one server.
struct Client<'a> {
    post: &'a dyn Post,
    url: String,
    token: Option<String>,
    /// Older servers keep a session; newer ones have none.
    sessions: Cell<bool>,
    session: RefCell<Option<String>>,
    last_id: Cell<u64>,
}

impl<'a> Client<'a> {
    fn connect(post: &'a dyn Post, url: &str, token: Option<String>) -> Result<Self> {
        let client = Client {
            post,
            url: url.into(),
            token,
            sessions: Cell::new(true),
            session: RefCell::default(),
            last_id: Cell::new(0),
        };
        client.open()?;
        Ok(client)
    }

    /// The handshake of a server with sessions; one without them refuses it.
    fn open(&self) -> Result<()> {
        self.sessions.set(true);
        *self.session.borrow_mut() = None;
        let sent = self.send(
            "initialize",
            json!({"protocolVersion": WITH_SESSIONS, "capabilities": {},
                "clientInfo": {"name": "bigpace", "version": env!("CARGO_PKG_VERSION")}}),
        )?;
        refused(sent.status)?;
        let accepted = sent.status == 200
            && sent
                .reply
                .as_ref()
                .is_some_and(|reply| reply.get("result").is_some());
        if !accepted {
            self.sessions.set(false);
            return Ok(());
        }
        *self.session.borrow_mut() = sent.session;
        let done = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        self.post.post(&self.url, &self.headers("", None), &done)?;
        Ok(())
    }

    fn headers(&self, method: &str, tool: Option<&str>) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("Accept", "application/json, text/event-stream".to_string()),
            ("Content-Type", "application/json".to_string()),
        ];
        if let Some(token) = &self.token {
            headers.push(("Authorization", format!("Bearer {token}")));
        }
        if self.sessions.get() {
            headers.push(("MCP-Protocol-Version", WITH_SESSIONS.into()));
            if let Some(session) = self.session.borrow().as_ref() {
                headers.push(("Mcp-Session-Id", session.clone()));
            }
        } else {
            headers.push(("MCP-Protocol-Version", WITHOUT_SESSIONS.into()));
            headers.push(("Mcp-Method", method.into()));
            if let Some(tool) = tool {
                headers.push(("Mcp-Name", tool.into()));
            }
        }
        headers
    }

    fn send(&self, method: &str, mut params: Value) -> Result<Sent> {
        self.last_id.set(self.last_id.get() + 1);
        let tool = (method == "tools/call")
            .then(|| params["name"].as_str().map(String::from))
            .flatten();
        if !self.sessions.get() {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": WITHOUT_SESSIONS,
                "io.modelcontextprotocol/clientInfo":
                    {"name": "bigpace", "version": env!("CARGO_PKG_VERSION")},
                "io.modelcontextprotocol/clientCapabilities": {},
            });
        }
        let body = json!({"jsonrpc": "2.0", "id": self.last_id.get(), "method": method,
            "params": params});
        self.post
            .post(&self.url, &self.headers(method, tool.as_deref()), &body)
    }

    fn request(&self, method: &str, params: Value) -> Result<Value> {
        let mut sent = self.send(method, params.clone())?;
        // the server has forgotten the session: a new one, once
        if sent.status == 404 && self.session.borrow().is_some() {
            self.open()?;
            sent = self.send(method, params)?;
        }
        refused(sent.status)?;
        let reply = sent
            .reply
            .ok_or_else(|| anyhow!("the server answered {} to {method}", sent.status))?;
        if let Some(error) = reply.get("error") {
            bail!(
                "the server said: {}",
                error["message"].as_str().unwrap_or("something went wrong")
            );
        }
        Ok(reply["result"].clone())
    }

    fn tools(&self) -> Result<Vec<RemoteTool>> {
        let mut tools = Vec::new();
        let mut cursor = None;
        for _ in 0..MOST_PAGES {
            let params = match &cursor {
                Some(cursor) => json!({ "cursor": cursor }),
                None => json!({}),
            };
            let page = self.request("tools/list", params)?;
            for tool in page["tools"].as_array().into_iter().flatten() {
                let Some(name) = tool["name"].as_str() else {
                    continue;
                };
                tools.push(RemoteTool {
                    name: name.into(),
                    description: tool["description"].as_str().unwrap_or_default().into(),
                    schema: tool["inputSchema"].clone(),
                    reads: reads(&tool["annotations"]),
                });
            }
            cursor = page["nextCursor"].as_str().map(String::from);
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }
}

fn refused(status: u16) -> Result<()> {
    ensure!(
        status != 401 && status != 403,
        "the server refused the token ({status})"
    );
    Ok(())
}

/// The server's token, from the environment variable the person named.
fn token(server: &McpServer) -> Result<Option<String>> {
    let Some(variable) = &server.token_env else {
        return Ok(None);
    };
    let token = std::env::var(variable)
        .ok()
        .filter(|token| !token.trim().is_empty())
        .with_context(|| format!("the environment variable {variable} is not set"))?;
    Ok(Some(token.trim().into()))
}

/// All the tools a server has, for the person to choose from.
pub fn offered(post: &dyn Post, server: &McpServer) -> Result<Vec<RemoteTool>> {
    Client::connect(post, &server.url, token(server)?)?.tools()
}

/// Whether Claude can be given a tool under this name.
fn usable(server: &str, tool: &str) -> bool {
    !tool.is_empty()
        && tool
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        && full_name(server, tool).len() <= LONGEST_NAME
}

fn full_name(server: &str, tool: &str) -> String {
    format!("mcp__{server}__{tool}")
}

/// One connected server's chosen tools, as an agent gets them.
pub struct Served<'a> {
    name: String,
    client: Client<'a>,
    tools: Vec<RemoteTool>,
}

impl<'a> Served<'a> {
    /// Connects, and keeps the tools that were chosen and don't say they change anything. At
    /// most `room` of them.
    pub fn connect(post: &'a dyn Post, server: &McpServer, room: usize) -> Result<Self> {
        let client = Client::connect(post, &server.url, token(server)?)?;
        let tools = client
            .tools()?
            .into_iter()
            .filter(|tool| {
                server.tools.contains(&tool.name)
                    && tool.reads != Some(false)
                    && usable(&server.name, &tool.name)
            })
            .take(room)
            .collect();
        Ok(Self {
            name: server.name.clone(),
            client,
            tools,
        })
    }
}

impl Tools for Served<'_> {
    fn server(&self) -> &str {
        &self.name
    }

    fn names(&self) -> Vec<String> {
        let full = |tool: &RemoteTool| full_name(&self.name, &tool.name);
        self.tools.iter().map(full).collect()
    }

    fn answer(&self, message: &Value) -> Reply {
        let list = || {
            let described = self.tools.iter().map(|tool| {
                let schema = match tool.schema["type"] == "object" {
                    true => tool.schema.clone(),
                    false => json!({"type": "object"}),
                };
                let about: String = tool.description.chars().take(LONGEST_DESCRIPTION).collect();
                json!({"name": tool.name, "description": about, "inputSchema": schema})
            });
            Value::Array(described.collect())
        };
        serve(message, &self.name, list, |name, arguments| {
            if !self.tools.iter().any(|tool| tool.name == name) {
                return (said("there is no such tool", true), None);
            }
            let note: String = format!("{} {name}: {arguments}", self.name)
                .chars()
                .take(200)
                .collect();
            let call = json!({"name": name, "arguments": arguments});
            let result = match self.client.request("tools/call", call) {
                Ok(result) => passed_on(&result),
                Err(error) => said(format!("{error:#}"), true),
            };
            (result, Some(note))
        })
    }
}

/// A server's result, cut to what an agent can take in: words and pictures.
fn passed_on(result: &Value) -> Value {
    let mut room = MOST_SHOWN;
    let mut words = |text: &str| {
        let mut shown: String = text.chars().take(room).collect();
        let cut = shown.len() < text.len();
        room = room.saturating_sub(shown.chars().count());
        if cut {
            shown.push_str("\n[cut here: ask for less]");
        }
        json!({"type": "text", "text": shown})
    };
    let mut content: Vec<Value> = result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|block| match block["type"].as_str() {
            Some("text") => words(block["text"].as_str().unwrap_or_default()),
            Some("image")
                if block["data"]
                    .as_str()
                    .is_some_and(|data| data.len() <= LARGEST_PICTURE) =>
            {
                json!({"type": "image", "data": block["data"], "mimeType": block["mimeType"]})
            }
            Some("resource") if block["resource"]["text"].is_string() => {
                words(block["resource"]["text"].as_str().unwrap_or_default())
            }
            Some("resource_link") => words(block["uri"].as_str().unwrap_or_default()),
            other => words(&format!(
                "[a {} that isn't passed on]",
                other.unwrap_or("part")
            )),
        })
        .collect();
    if content.is_empty() && !result["structuredContent"].is_null() {
        content.push(words(&result["structuredContent"].to_string()));
    }
    json!({"content": content, "isError": result["isError"] == true})
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A server held in memory. `sessions` decides which kind it is.
    pub(crate) struct Fake {
        pub sessions: bool,
        pub asked: RefCell<Vec<(String, Vec<String>)>>,
        /// Forget the session once, to be asked for a new one.
        pub forget: Cell<bool>,
    }

    impl Fake {
        pub(crate) fn new(sessions: bool) -> Self {
            Self {
                sessions,
                asked: RefCell::default(),
                forget: Cell::new(false),
            }
        }
    }

    impl Post for Fake {
        fn post(&self, _: &str, headers: &[(&str, String)], body: &Value) -> Result<Sent> {
            let method = body["method"].as_str().unwrap().to_string();
            let sent: Vec<String> = headers
                .iter()
                .map(|(name, value)| format!("{name}: {value}"))
                .collect();
            self.asked.borrow_mut().push((method.clone(), sent));
            let answer = |status, result: Value| {
                Ok(Sent {
                    status,
                    session: (method == "initialize").then(|| "s1".to_string()),
                    reply: (!result.is_null())
                        .then(|| json!({"jsonrpc": "2.0", "id": body["id"], "result": result})),
                })
            };
            if !self.sessions && method == "initialize" {
                return answer(400, Value::Null);
            }
            if method == "tools/call" && self.forget.replace(false) {
                return answer(404, Value::Null);
            }
            match method.as_str() {
                "initialize" => answer(200, json!({"protocolVersion": WITH_SESSIONS})),
                "tools/list" if body["params"]["cursor"].is_null() => answer(
                    200,
                    json!({"nextCursor": "2", "tools": [
                        {"name": "get_issue", "description": "Reads an issue",
                            "inputSchema": {"type": "object"},
                            "annotations": {"readOnlyHint": true}},
                        {"name": "close_issue", "annotations": {"readOnlyHint": false}},
                    ]}),
                ),
                "tools/list" => answer(
                    200,
                    json!({"tools": [
                        {"name": "search", "annotations": {"readOnlyHint": true}},
                        {"name": "unsaid"},
                        {"name": "adds", "annotations": {"destructiveHint": false}},
                        {"name": "with.dot", "annotations": {"readOnlyHint": true}},
                    ]}),
                ),
                "tools/call" => answer(
                    200,
                    json!({"content": [{"type": "text", "text": "issue 7"},
                        {"type": "audio", "data": "xx"}]}),
                ),
                _ => answer(202, Value::Null),
            }
        }
    }

    fn chosen(tools: &[&str]) -> McpServer {
        McpServer {
            name: "tracker".into(),
            url: "https://tracker.example/mcp".into(),
            token_env: None,
            tools: tools.iter().map(|tool| tool.to_string()).collect(),
        }
    }

    fn call(served: &Served, name: &str) -> (Value, Option<String>) {
        let message = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": name, "arguments": {"id": 7}}});
        let reply = served.answer(&message);
        (reply.message["result"].clone(), reply.looked_up)
    }

    #[test]
    fn only_chosen_tools_are_passed_on_and_never_one_that_writes() {
        let fake = Fake::new(true);
        let server = chosen(&[
            "get_issue",
            "close_issue",
            "unsaid",
            "adds",
            "with.dot",
            "gone",
        ]);
        let served = Served::connect(&fake, &server, 10).unwrap();
        assert_eq!(
            served.names(),
            ["mcp__tracker__get_issue", "mcp__tracker__unsaid"]
        );
        let listed = served.answer(&json!({"id": 1, "method": "tools/list"}));
        assert_eq!(listed.message["result"]["tools"][0]["name"], "get_issue");

        let (result, note) = call(&served, "get_issue");
        assert_eq!(result["content"][0]["text"], "issue 7");
        assert_eq!(
            result["content"][1]["text"],
            "[a audio that isn't passed on]"
        );
        assert_eq!(note.unwrap(), r#"tracker get_issue: {"id":7}"#);
        // one that writes, chosen or not, never reaches the server
        let before = fake.asked.borrow().len();
        assert_eq!(call(&served, "close_issue").0["isError"], true);
        assert_eq!(fake.asked.borrow().len(), before);
        // every tool is on offer to choose from, with what the server says of it
        let all = offered(&fake, &server).unwrap();
        let reading: Vec<Option<bool>> = all.iter().map(|tool| tool.reads).collect();
        assert_eq!(
            reading,
            [
                Some(true),
                Some(false),
                Some(true),
                None,
                Some(false),
                Some(true)
            ]
        );
    }

    #[test]
    fn a_session_is_kept_and_opened_again_when_the_server_forgets_it() {
        let fake = Fake::new(true);
        let served = Served::connect(&fake, &chosen(&["get_issue"]), 10).unwrap();
        fake.forget.set(true);
        assert_eq!(
            call(&served, "get_issue").0["content"][0]["text"],
            "issue 7"
        );
        let asked = fake.asked.borrow();
        let methods: Vec<&str> = asked.iter().map(|(method, _)| method.as_str()).collect();
        assert_eq!(
            methods,
            [
                "initialize",
                "notifications/initialized",
                "tools/list",
                "tools/list",
                "tools/call",
                "initialize",
                "notifications/initialized",
                "tools/call"
            ]
        );
        assert!(asked[2].1.contains(&"Mcp-Session-Id: s1".to_string()));
    }

    #[test]
    fn a_server_without_sessions_is_spoken_to_its_way() {
        let fake = Fake::new(false);
        let served = Served::connect(&fake, &chosen(&["get_issue"]), 10).unwrap();
        call(&served, "get_issue");
        let asked = fake.asked.borrow();
        let (method, headers) = asked.last().unwrap();
        assert_eq!(method, "tools/call");
        for wanted in ["Mcp-Method: tools/call", "Mcp-Name: get_issue"] {
            assert!(headers.contains(&wanted.to_string()), "{headers:?}");
        }
        assert!(!headers.iter().any(|one| one.starts_with("Mcp-Session-Id")));
    }

    #[test]
    fn an_answer_is_read_from_json_or_a_stream() {
        let id = json!(2);
        let one = r#"{"jsonrpc":"2.0","id":2,"result":{}}"#;
        let found = read_reply("application/json", one.as_bytes(), &id).unwrap();
        assert!(found.is_some());
        let stream = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notice\"}\n\n\
                      data: {\"jsonrpc\":\"2.0\",\ndata: \"id\":2,\"result\":{\"a\":1}}\n\n\
                      data: {\"id\":2,\"result\":{\"a\":2}}\n\n";
        let found = read_reply("text/event-stream", stream.as_bytes(), &id).unwrap();
        assert_eq!(found.unwrap()["result"]["a"], 1);
        assert!(
            read_reply("text/html", "<p>".as_bytes(), &id)
                .unwrap()
                .is_none()
        );
    }
}
