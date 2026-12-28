//! What agents can look up, where a project allows it. The app serves these tools itself, over
//! Claude's own input stream: nothing in the sandbox needs network, no launch flag is loosened,
//! and the code here decides what may be asked for.

use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use url::{Host, Url};

use crate::mcp::{self, Reply, Tools};

/// The name agents see the tools under.
pub const SERVER: &str = "docs";

/// Claude's own web search. It goes to Anthropic and gives titles and addresses only.
pub const SEARCH: &str = "WebSearch";

const FIND: &str = "find_library";
const DOCS: &str = "library_docs";
const PAGE: &str = "read_page";

/// The sites a page may be read from until the person says otherwise. A name covers its
/// subdomains. Sites where anyone can publish are left out: what an agent reads there could be
/// written to mislead it.
pub const DEFAULT_SITES: &[&str] = &[
    "angular.dev",
    "code.claude.com",
    "developer.mozilla.org",
    "doc.rust-lang.org",
    "docs.djangoproject.com",
    "docs.github.com",
    "docs.npmjs.com",
    "docs.pytest.org",
    "docs.python.org",
    "docs.rs",
    "expressjs.com",
    "fastapi.tiangolo.com",
    "learn.microsoft.com",
    "nextjs.org",
    "nodejs.org",
    "platform.claude.com",
    "postgresql.org",
    "react.dev",
    "sqlite.org",
    "svelte.dev",
    "tailwindcss.com",
    "tauri.app",
    "typescriptlang.org",
    "vite.dev",
    "vuejs.org",
];

const CONTEXT7: &str = "https://context7.com/api/v2";
/// Where a Context7 key is taken from, if the person has one. Without it fewer questions a
/// month are answered.
const CONTEXT7_KEY: &str = "CONTEXT7_API_KEY";

const WAIT: Duration = Duration::from_secs(30);
/// Bytes read of one answer.
const MOST_DOWNLOADED: u64 = 4_000_000;
/// Characters given to the agent at once.
const MOST_SHOWN: usize = 30_000;
const MOST_REDIRECTS: usize = 5;
/// An address is for finding a page, not for carrying text out.
const LONGEST_ADDRESS: usize = 500;
/// A question, likewise.
const LONGEST_QUESTION: usize = 500;
/// A library's name, likewise.
const LONGEST_NAME: usize = 100;
/// Characters of documentation put in a prompt for one library.
const MOST_PER_LIBRARY: usize = 8_000;

/// One answer from the web.
pub struct Answer {
    pub status: u16,
    /// The content type.
    pub kind: String,
    /// Where it says to go instead.
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// How the app reaches the web; tests fake it.
pub trait Web {
    /// Asks once. Redirects are not followed: the caller checks where they lead.
    fn get(&self, address: &str, key: Option<&str>) -> Result<Answer>;
}

pub struct Http;

impl Web for Http {
    fn get(&self, address: &str, key: Option<&str>) -> Result<Answer> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(WAIT))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .https_only(true)
            .user_agent("bigpace")
            .build()
            .into();
        let mut request = agent.get(address);
        if let Some(key) = key {
            request = request.header("Authorization", &format!("Bearer {key}"));
        }
        let mut response = request.call()?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(String::from)
        };
        let (status, kind, location) = (
            response.status().as_u16(),
            header("content-type").unwrap_or_default(),
            header("location"),
        );
        let body = response
            .body_mut()
            .with_config()
            .limit(MOST_DOWNLOADED)
            .read_to_vec()
            .context("the answer is too large or was cut off")?;
        Ok(Answer {
            status,
            kind,
            location,
            body,
        })
    }
}

/// An address a page may be read from: HTTPS, on one of `sites` or below it, with no login,
/// port or bare IP address.
fn allowed(address: &str, sites: &[String]) -> Result<Url> {
    ensure!(
        address.len() <= LONGEST_ADDRESS,
        "the address is longer than {LONGEST_ADDRESS} characters"
    );
    let url = Url::parse(address).context("that is not a web address")?;
    ensure!(url.scheme() == "https", "only https pages can be read");
    ensure!(
        url.username().is_empty() && url.password().is_none() && url.port().is_none(),
        "the address must not carry a login or a port"
    );
    let Some(Host::Domain(host)) = url.host() else {
        bail!("the address must name a site, not a number");
    };
    ensure!(
        sites
            .iter()
            .any(|site| host == site || host.ends_with(&format!(".{site}"))),
        "{host} is not one of the sites that can be read: {}",
        sites.join(", ")
    );
    Ok(url)
}

/// The documentation tools of one run.
pub struct Server<'a> {
    pub sites: &'a [String],
    pub web: &'a dyn Web,
    pub key: Option<String>,
}

impl Tools for Server<'_> {
    fn server(&self) -> &str {
        SERVER
    }

    fn names(&self) -> Vec<String> {
        [FIND, DOCS, PAGE]
            .map(|tool| format!("mcp__{SERVER}__{tool}"))
            .to_vec()
    }

    fn answer(&self, message: &Value) -> Reply {
        mcp::serve(
            message,
            SERVER,
            || self.tools(),
            |name, arguments| {
                let mut looked_up = None;
                let result = match self.call(name, arguments, &mut looked_up) {
                    Ok(text) => mcp::said(text, false),
                    Err(error) => mcp::said(format!("{error:#}"), true),
                };
                (result, looked_up)
            },
        )
    }
}

impl<'a> Server<'a> {
    pub fn new(sites: &'a [String], web: &'a dyn Web) -> Self {
        let key = std::env::var(CONTEXT7_KEY)
            .ok()
            .filter(|key| !key.trim().is_empty());
        Self { sites, web, key }
    }

    fn tools(&self) -> Value {
        let text = |about: &str| json!({"type": "string", "description": about});
        let tool = |name: &str, about: String, properties: Value, required: Value| {
            json!({"name": name, "description": about,
                "inputSchema": {"type": "object", "properties": properties,
                    "required": required}})
        };
        json!([
            tool(
                FIND,
                "Finds a library in the Context7 documentation index and gives its id.".into(),
                json!({"name": text("The library's name"),
                    "question": text("What you want to know, to rank the matches")}),
                json!(["name", "question"]),
            ),
            tool(
                DOCS,
                format!(
                    "Current documentation and code examples of a library, from Context7. Ask \
                     {FIND} for the id first."
                ),
                json!({"library": text("An id such as /facebook/react, with /version added \
                        where the project pins one that is listed"),
                    "question": text("What you want to know, in a sentence")}),
                json!(["library", "question"]),
            ),
            tool(
                PAGE,
                format!(
                    "Reads a web page as text. Only https pages on these sites and their \
                     subdomains: {}.",
                    self.sites.join(", ")
                ),
                json!({"url": text("The page's address"),
                    "from": {"type": "integer",
                        "description": "Where to go on from, for a page that was cut"}}),
                json!(["url"]),
            ),
        ])
    }

    fn call(
        &self,
        name: &str,
        arguments: &Value,
        looked_up: &mut Option<String>,
    ) -> Result<String> {
        let given = |key: &str| -> Result<&str> {
            let value = arguments[key].as_str().unwrap_or_default().trim();
            ensure!(!value.is_empty(), "give {key}");
            ensure!(
                value.len() <= LONGEST_QUESTION,
                "{key} is longer than {LONGEST_QUESTION} characters"
            );
            Ok(value)
        };
        match name {
            FIND => {
                let (library, question) = (given("name")?, given("question")?);
                *looked_up = Some(format!("Context7 libraries called {library}: {question}"));
                self.find(library, question)
            }
            DOCS => {
                let (library, question) = (given("library")?, given("question")?);
                *looked_up = Some(format!("Context7 {library}: {question}"));
                Ok(shown(&self.docs(library, question)?, 0))
            }
            PAGE => {
                let address = arguments["url"].as_str().unwrap_or_default().trim();
                ensure!(!address.is_empty(), "give url");
                let from = arguments["from"].as_u64().unwrap_or(0) as usize;
                *looked_up = Some(format!("page {address}"));
                Ok(shown(&self.page(address)?, from))
            }
            _ => bail!("there is no tool called {name}"),
        }
    }

    fn context7(&self, address: &str) -> Result<String> {
        let answer = self
            .web
            .get(address, self.key.as_deref())
            .context("Context7 could not be reached")?;
        match answer.status {
            200 => Ok(String::from_utf8_lossy(&answer.body).into_owned()),
            429 => bail!("Context7 has answered as many questions as it will for now"),
            status => bail!(
                "Context7 answered {status}: {}",
                cut(&String::from_utf8_lossy(&answer.body), 300)
            ),
        }
    }

    /// The documentation of a library for the app to hand to an agent: the id it was found
    /// under, and what it says. The version is taken where the index lists it.
    pub fn documentation(
        &self,
        library: &str,
        version: &str,
        question: &str,
    ) -> Result<(String, String)> {
        let library = cut(library.trim(), LONGEST_NAME);
        let question = cut(question.trim(), LONGEST_QUESTION);
        ensure!(
            !library.is_empty() && !question.is_empty(),
            "nothing to ask"
        );
        let found = self.search(&library, &question)?;
        let best = found
            .iter()
            .find(|result| result["id"].is_string())
            .with_context(|| format!("Context7 knows no library called {library}"))?;
        let mut id = best["id"].as_str().unwrap_or_default().to_string();
        if let Some(listed) = listed_version(&best["versions"], version) {
            id = format!("{id}/{listed}");
        }
        let text = self.docs(&id, &question)?;
        Ok((id, cut(&text, MOST_PER_LIBRARY)))
    }

    /// What Context7 says about the library of this id.
    fn docs(&self, library: &str, question: &str) -> Result<String> {
        ensure!(
            library.starts_with('/')
                && library
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/._-@".contains(c)),
            "{library} is not a library id: ask {FIND} for one"
        );
        let url = Url::parse_with_params(
            &format!("{CONTEXT7}/context"),
            [("libraryId", library), ("query", question)],
        )?;
        self.context7(url.as_str())
    }

    fn search(&self, library: &str, question: &str) -> Result<Vec<Value>> {
        let url = Url::parse_with_params(
            &format!("{CONTEXT7}/libs/search"),
            [("libraryName", library), ("query", question)],
        )?;
        let mut found: Value = serde_json::from_str(&self.context7(url.as_str())?)
            .context("Context7's answer was not what was expected")?;
        let results = found["results"].take();
        Ok(results.as_array().cloned().unwrap_or_default())
    }

    fn find(&self, library: &str, question: &str) -> Result<String> {
        let mut list = String::new();
        for result in self.search(library, question)?.iter().take(8) {
            let Some(id) = result["id"].as_str() else {
                continue;
            };
            list.push_str(&format!(
                "- {id}: {}. {}\n",
                result["title"].as_str().unwrap_or_default(),
                cut(result["description"].as_str().unwrap_or_default(), 200),
            ));
            let versions: Vec<&str> = result["versions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !versions.is_empty() {
                list.push_str(&format!("  Versions: {}\n", versions.join(", ")));
            }
        }
        ensure!(
            !list.is_empty(),
            "Context7 knows no library called {library}"
        );
        Ok(list)
    }

    /// A page as text, going where it says to only while that is still an allowed site.
    fn page(&self, address: &str) -> Result<String> {
        let mut url = allowed(address, self.sites)?;
        for _ in 0..=MOST_REDIRECTS {
            let answer = self
                .web
                .get(url.as_str(), None)
                .with_context(|| format!("could not read {url}"))?;
            if let Some(next) = answer
                .location
                .filter(|_| (300..400).contains(&answer.status))
            {
                url = allowed(url.join(&next)?.as_str(), self.sites)
                    .with_context(|| format!("{url} sends to {next}"))?;
                continue;
            }
            ensure!(answer.status == 200, "{url} answered {}", answer.status);
            let kind = answer.kind.to_ascii_lowercase();
            return if kind.contains("html") {
                html2text::from_read(answer.body.as_slice(), 100)
                    .map_err(|error| anyhow::anyhow!("could not read the page: {error}"))
            } else if kind.starts_with("text/") || kind.contains("json") || kind.contains("xml") {
                Ok(String::from_utf8_lossy(&answer.body).into_owned())
            } else {
                bail!("{url} is not text: {kind}")
            };
        }
        bail!("{address} redirects too often")
    }
}

/// The version in `listed` that is the one asked for: the same, or a release of it.
fn listed_version<'a>(listed: &'a Value, asked: &str) -> Option<&'a str> {
    let plain = |version: &str| {
        let version = version
            .trim()
            .trim_start_matches(['^', '~', '=', '>', '<', ' ', 'v']);
        version.replace('_', ".")
    };
    let asked = plain(asked);
    let mut parts = asked.split('.');
    let major = parts.next().filter(|part| !part.is_empty())?;
    let minor = parts.next().map(|minor| format!("{major}.{minor}"));
    let listed: Vec<&str> = listed
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    // the exact one, or else the latest release of the closest that is listed: the index gives
    // them in no order
    let number = |version: &&str| -> Vec<u64> {
        plain(version)
            .split(['.', '-'])
            .map_while(|part| part.parse().ok())
            .collect()
    };
    [Some(asked.as_str()), minor.as_deref(), Some(major)]
        .into_iter()
        .flatten()
        .find_map(|wanted| {
            let release = format!("{wanted}.");
            let exact = listed.iter().copied().find(|one| plain(one) == wanted);
            exact.or_else(|| {
                let releases = listed.iter().copied();
                releases
                    .filter(|one| plain(one).starts_with(&release))
                    .max_by_key(number)
            })
        })
}

/// The first `most` characters.
fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// As much of a long text as is given at once, from a character on.
fn shown(text: &str, from: usize) -> String {
    let mut part: String = text.chars().skip(from).take(MOST_SHOWN).collect();
    let end = from + part.chars().count();
    if text.chars().nth(end).is_some() {
        part.push_str(&format!(
            "\n[cut here: call again with from={end} for the rest]"
        ));
    }
    part
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    #[derive(Default)]
    struct Fake {
        /// Status, content type, location and body by address.
        pages: HashMap<String, (u16, &'static str, Option<&'static str>, String)>,
        asked: RefCell<Vec<(String, Option<String>)>>,
    }

    impl Web for Fake {
        fn get(&self, address: &str, key: Option<&str>) -> Result<Answer> {
            self.asked
                .borrow_mut()
                .push((address.into(), key.map(String::from)));
            let (status, kind, location, body) = self.pages.get(address).context("no such page")?;
            Ok(Answer {
                status: *status,
                kind: (*kind).into(),
                location: location.map(String::from),
                body: body.clone().into_bytes(),
            })
        }
    }

    fn sites() -> Vec<String> {
        vec!["docs.rs".into(), "rust-lang.org".into()]
    }

    fn call(web: &Fake, name: &str, arguments: Value) -> (String, bool, Option<String>) {
        let sites = sites();
        let server = Server {
            sites: &sites,
            web,
            key: Some("secret".into()),
        };
        let reply = server.answer(&json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}}));
        assert_eq!(reply.message["id"], 7);
        let result = &reply.message["result"];
        (
            result["content"][0]["text"].as_str().unwrap().into(),
            result["isError"].as_bool().unwrap(),
            reply.looked_up,
        )
    }

    #[test]
    fn only_https_pages_of_listed_sites_can_be_read() {
        for fine in [
            "https://docs.rs/ureq",
            "https://doc.rust-lang.org/std/",
            "https://DOCS.RS/x?y=1",
        ] {
            assert!(allowed(fine, &sites()).is_ok(), "{fine}");
        }
        for refused in [
            "http://docs.rs/ureq",
            "https://example.com/",
            // ends like a listed name, but is another site
            "https://evildocs.rs/",
            "https://docs.rs.example.com/",
            "https://docs.rs@example.com/",
            "https://me:pw@docs.rs/",
            "https://docs.rs:8443/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "file:///etc/passwd",
            "docs.rs",
        ] {
            assert!(allowed(refused, &sites()).is_err(), "{refused}");
        }
        let long = format!("https://docs.rs/?q={}", "a".repeat(LONGEST_ADDRESS));
        assert!(allowed(&long, &sites()).is_err());
    }

    #[test]
    fn a_page_is_read_as_text_and_a_redirect_is_followed_only_to_a_listed_site() {
        let mut web = Fake::default();
        web.pages.insert(
            "https://docs.rs/a".into(),
            (302, "", Some("/b"), String::new()),
        );
        web.pages.insert(
            "https://docs.rs/b".into(),
            (
                200,
                "text/html; charset=utf-8",
                None,
                "<html><body><h1>Title</h1><p>Body text</p></body></html>".into(),
            ),
        );
        web.pages.insert(
            "https://docs.rs/out".into(),
            (301, "", Some("https://example.com/steal"), String::new()),
        );
        let (text, failed, looked_up) = call(&web, PAGE, json!({"url": "https://docs.rs/a"}));
        assert!(!failed, "{text}");
        assert!(
            text.contains("Title") && text.contains("Body text"),
            "{text}"
        );
        assert!(!text.contains("<p>"));
        assert_eq!(looked_up.unwrap(), "page https://docs.rs/a");

        let (text, failed, _) = call(&web, PAGE, json!({"url": "https://docs.rs/out"}));
        assert!(failed && text.contains("example.com"), "{text}");
        let asked = web.asked.borrow();
        assert!(!asked.iter().any(|(address, _)| address.contains("example")));
        // the key is for Context7 alone
        assert!(asked.iter().all(|(_, key)| key.is_none()));
    }

    #[test]
    fn a_long_page_is_given_in_parts() {
        let mut web = Fake::default();
        web.pages.insert(
            "https://docs.rs/long".into(),
            (200, "text/plain", None, "x".repeat(MOST_SHOWN + 10)),
        );
        let (first, _, _) = call(&web, PAGE, json!({"url": "https://docs.rs/long"}));
        assert!(first.ends_with(&format!("from={MOST_SHOWN} for the rest]")));
        let arguments = json!({"url": "https://docs.rs/long", "from": MOST_SHOWN});
        let (rest, _, _) = call(&web, PAGE, arguments);
        assert_eq!(rest, "x".repeat(10));
    }

    #[test]
    fn context7_is_searched_and_read() {
        let mut web = Fake::default();
        web.pages.insert(
            "https://context7.com/api/v2/libs/search?libraryName=ureq&query=redirects".into(),
            (
                200,
                "application/json",
                None,
                json!({"results": [{"id": "/algesten/ureq", "title": "ureq",
                    "description": "An HTTP client", "versions": ["3.0.12"]}]})
                .to_string(),
            ),
        );
        web.pages.insert(
            "https://context7.com/api/v2/context?libraryId=%2Falgesten%2Fureq&query=stop+them"
                .into(),
            (200, "text/plain", None, "max_redirects(0)".into()),
        );
        let (found, failed, _) = call(&web, FIND, json!({"name": "ureq", "question": "redirects"}));
        assert!(!failed, "{found}");
        assert!(found.contains("- /algesten/ureq: ureq. An HTTP client"));
        assert!(found.contains("3.0.12"));
        let arguments = json!({"library": "/algesten/ureq", "question": "stop them"});
        let (docs, failed, looked_up) = call(&web, DOCS, arguments);
        assert!(!failed, "{docs}");
        assert_eq!(docs, "max_redirects(0)");
        assert_eq!(looked_up.unwrap(), "Context7 /algesten/ureq: stop them");
        assert_eq!(web.asked.borrow()[0].1.as_deref(), Some("secret"));
    }

    #[test]
    fn what_can_not_be_done_is_said_to_the_agent() {
        let web = Fake::default();
        for (name, arguments) in [
            (DOCS, json!({"library": "ureq", "question": "x"})),
            (
                DOCS,
                json!({"library": "/a/b", "question": "y".repeat(LONGEST_QUESTION + 1)}),
            ),
            (FIND, json!({"name": "ureq"})),
            (PAGE, json!({})),
            ("write_file", json!({})),
        ] {
            let (said, failed, _) = call(&web, name, arguments);
            assert!(failed && !said.is_empty(), "{name}: {said}");
        }
        assert!(web.asked.borrow().is_empty(), "nothing was sent anywhere");
    }

    #[test]
    fn the_tools_are_listed_with_the_sites() {
        let sites = sites();
        let web = Fake::default();
        let server = Server::new(&sites, &web);
        let reply = server.answer(&json!({"id": 1, "method": "tools/list"}));
        let tools = reply.message["result"]["tools"].as_array().unwrap();
        let names: Vec<String> = tools
            .iter()
            .map(|tool| format!("mcp__{SERVER}__{}", tool["name"].as_str().unwrap()))
            .collect();
        assert_eq!(names, server.names());
        assert!(
            tools[2]["description"]
                .as_str()
                .unwrap()
                .contains("docs.rs")
        );
    }

    #[test]
    fn the_listed_version_closest_to_the_project_s_is_taken() {
        let listed = json!(["v14.2.1", "v15.1.8", "v14.3.0", "v1_2"]);
        for (asked, taken) in [
            ("14.2.1", Some("v14.2.1")),
            ("^14.3", Some("v14.3.0")),
            ("14.9.0", Some("v14.3.0")),
            ("~15", Some("v15.1.8")),
            ("14", Some("v14.3.0")),
            ("1.2", Some("v1_2")),
            ("13.0", None),
            ("", None),
            ("latest", None),
        ] {
            assert_eq!(listed_version(&listed, asked), taken, "{asked}");
        }
    }
}
