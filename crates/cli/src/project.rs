//! `bigpace project` and `bigpace instructions`.

use std::fs;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};
use bigpace_engine::github::{self};
use bigpace_engine::memory;
use bigpace_engine::projects::{self, NewProject};
use bigpace_engine::runtime;
use bigpace_engine::screen;
use bigpace_engine::settings::{self, Settings};
use bigpace_engine::store::{self, Store};
use bigpace_engine::task::{Check, Finish, Gate, Project};
use bigpace_engine::tools;
use bigpace_engine::worker;
use clap::Subcommand;

use super::FinishArg;

#[derive(Subcommand)]
pub(super) enum ProjectCommand {
    /// Add a git repository and confirm how it is checked
    Add {
        path: PathBuf,
        /// Defaults to the folder's name
        #[arg(long)]
        name: Option<String>,
        /// Branch tasks start from; defaults to the current one
        #[arg(long)]
        base: Option<String>,
        /// Installs dependencies; the only command with network access
        #[arg(long)]
        setup: Option<String>,
        /// Runs the tests
        #[arg(long)]
        test: Option<String>,
        /// Another check, as name=command; repeatable
        #[arg(long = "check", value_name = "NAME=COMMAND")]
        checks: Vec<String>,
        /// What new tasks do when they're done; a pull request if the project is on GitHub
        #[arg(long, value_enum)]
        when_done: Option<FinishArg>,
        /// Your integration branch for --when-done dev-branch; defaults to dev/<your login>
        #[arg(long)]
        dev_branch: Option<String>,
        /// Don't ask for confirmation
        #[arg(long)]
        yes: bool,
    },
    List,
    /// Trust a project: its tasks run without confirmations, and their commands may reach the
    /// internet
    Trust {
        name: String,
        /// Stop that again
        #[arg(long)]
        off: bool,
    },
    /// Show the notes the app keeps about a project, which its agents read
    Notes {
        name: String,
        /// Empty them
        #[arg(long)]
        clear: bool,
    },
    /// Let a project's agents search the web and read documentation; their questions leave
    /// this PC
    Lookup {
        name: String,
        /// Stop that again
        #[arg(long)]
        off: bool,
    },
    /// Ways to stop a mistake that happened again although the notes warned of it
    Suggestions {
        name: String,
        /// Do this one: add its rule, or the task that makes its check
        #[arg(long, value_name = "NUMBER", conflicts_with = "dismiss")]
        add: Option<u64>,
        /// Drop this one, so that it isn't suggested again
        #[arg(long, value_name = "NUMBER")]
        dismiss: Option<u64>,
    },
    /// How agents use the project's app on screen: the command that starts it, and where it then
    /// answers
    Screen {
        name: String,
        #[arg(long, requires = "address")]
        start: Option<String>,
        /// On this machine, such as http://localhost:3000
        #[arg(long, requires = "start")]
        address: Option<String>,
        /// Stop agents using it
        #[arg(long, conflicts_with = "start")]
        off: bool,
        /// Start it now in the sandbox and save a picture of it here
        #[arg(long = "try", value_name = "PICTURE")]
        picture: Option<PathBuf>,
    },
}

pub(super) fn project(store: &Store, command: ProjectCommand) -> Result<()> {
    match command {
        ProjectCommand::Add {
            path,
            name,
            base,
            setup,
            test,
            checks: extra,
            when_done,
            dev_branch,
            yes,
        } => {
            let found = projects::inspect(&path)?;
            let name = match name {
                Some(name) => name,
                None => projects::in_folder(store, &found.repo)?.map_or(found.name, |p| p.name),
            };
            // added before: what was chosen then stays, unless it is said otherwise now
            let before = projects::existing(store, &name, &found.repo)?;
            let mut checks = before.as_ref().map_or(found.checks, |p| p.checks.clone());
            if setup.is_some() {
                checks.setup = setup;
            }
            if let Some(test) = test {
                checks.test = test;
            }
            if !extra.is_empty() {
                checks.others = extra
                    .iter()
                    .map(|text| {
                        let (name, command) = text
                            .split_once('=')
                            .context("a --check looks like name=command")?;
                        Ok(Check {
                            name: name.into(),
                            command: command.into(),
                        })
                    })
                    .collect::<Result<_>>()?;
            }
            let gate = before.as_ref().map(|p| p.gate).unwrap_or_default();
            ensure!(
                !checks.test.is_empty() || gate != Gate::Tests,
                "no test command found: give one with --test"
            );
            let chosen = before.as_ref();
            let mut project = projects::build(
                NewProject {
                    repo: found.repo,
                    name,
                    base: base
                        .or_else(|| chosen.map(|p| p.base.clone()))
                        .unwrap_or(found.base),
                    checks,
                    finish: when_done
                        .map(Finish::from)
                        .or_else(|| chosen.and_then(|p| p.finish)),
                    dev_branch: dev_branch.or_else(|| chosen.and_then(|p| p.dev_branch.clone())),
                    gate,
                },
                &github::login,
            )?;
            if let Some(before) = chosen {
                project = projects::keeping(project, before);
            }
            print_project(&project, &store.settings()?);
            println!(
                "These commands run inside the sandbox. Commits are authored as {} <{}>.",
                project.author_name, project.author_email
            );
            let (question, done) = match before {
                Some(_) => ("Change this project? [y/N] ", "Changed"),
                None => ("Add this project? [y/N] ", "Added"),
            };
            if !yes && !confirmed(question)? {
                bail!("nothing was saved");
            }
            store.save_project(&project)?;
            println!("{done} {}.", project.name);
        }
        ProjectCommand::List => {
            let settings = store.settings()?;
            for project in store.projects()? {
                print_project(&project, &settings);
            }
        }
        ProjectCommand::Trust { name, off } => {
            projects::change_trusted(store, &name, !off)?;
            if off {
                println!("Tasks in {name} wait for you again, and their commands are offline.");
            } else {
                println!(
                    "Tasks in {name} run by themselves. Their commands can reach the internet, \
                     each call checked, and agents can look things up."
                );
            }
        }
        ProjectCommand::Notes { name, clear } => {
            store.project(&name)?;
            if clear {
                memory::change(store, &name, "", worker::now())?;
                println!("The notes about {name} are empty. The next task that ends adds to them.");
            } else {
                match store.notes_of(&name)? {
                    Some(notes) => println!("{notes}"),
                    None => println!("Nothing is kept about {name} yet."),
                }
            }
        }
        ProjectCommand::Suggestions { name, add, dismiss } => {
            store.project(&name)?;
            if let Some(id) = add {
                println!("{}.", memory::accept(store, &name, id)?);
            } else if let Some(id) = dismiss {
                memory::dismiss(store, &name, id)?;
                println!("Dismissed.");
            } else {
                let waiting = memory::suggestions(store, &name)?;
                if waiting.is_empty() {
                    println!("Nothing is suggested for {name}.");
                }
                for one in waiting {
                    let kind = match one.kind {
                        memory::Kind::Check => "a check, as a task",
                        memory::Kind::Rule => "a rule",
                    };
                    println!("{}. {} ({kind})", one.id, one.title);
                    println!("   Again: {}", one.mistake);
                    println!("   {}\n", one.text.replace('\n', "\n   "));
                }
            }
        }
        ProjectCommand::Screen {
            name,
            start,
            address,
            off,
            picture,
        } => {
            if let (Some(start), Some(address)) = (&start, &address) {
                projects::change_screen(store, &name, start, address)?;
            } else if off {
                projects::change_screen(store, &name, "", "")?;
            }
            let project = store.project(&name)?;
            let Some(screen) = &project.screen else {
                println!("Agents in {name} don't use its app on screen.");
                return Ok(());
            };
            println!("Agents start it with: {}", screen.start);
            println!("and use it at: {}", screen.address);
            if let Some(file) = picture {
                let sandbox = runtime::sandbox(&store::data_folder()?);
                let tried = screen::try_out(&sandbox, &project, screen)?;
                let Some(bytes) = tried.picture else {
                    bail!("it didn't start:\n{}", tried.output);
                };
                std::fs::write(&file, bytes)?;
                println!("Worked in {} s: {}", tried.seconds, file.display());
            }
        }
        ProjectCommand::Lookup { name, off } => {
            projects::change_lookup(store, &name, !off)?;
            if off {
                println!("Agents in {name} can no longer look things up.");
            } else {
                println!(
                    "Agents in {name} can search the web and read documentation. Their questions \
                     leave this PC."
                );
            }
        }
    }
    Ok(())
}

fn confirmed(question: &str) -> Result<bool> {
    print!("{question}");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y"))
}

fn print_project(project: &Project, app: &Settings) {
    println!(
        "{} ({}, from {})",
        project.name,
        project.repo.display(),
        project.base
    );
    if project.trusted {
        println!("  trusted: tasks run by themselves, and their commands reach the internet");
    }
    if project.lookup {
        println!("  agents can look things up");
    }
    if let Some(screen) = &project.screen {
        println!("  on screen: {} at {}", screen.start, screen.address);
    }
    if let Some(setup) = &project.checks.setup {
        println!("  setup: {setup}");
    }
    println!("  test:  {}", project.checks.test);
    let tools = tools::wanted(&|file| std::fs::read_to_string(project.repo.join(file)).ok());
    if !tools.is_empty() {
        println!("  tools: {}", tools.join(" "));
    }
    for check in &project.checks.others {
        println!("  {}: {}", check.name, check.command);
    }
    if let Some(github) = &project.github {
        println!("  GitHub: {github}");
    }
    let finish = match settings::defaults(project, app).finish {
        Finish::PullRequest => "open a pull request, you merge".to_string(),
        Finish::AutoMerge => "merge when checks pass".to_string(),
        Finish::DevBranch => format!(
            "merge into {} once CI passes",
            project.dev_branch.as_deref().unwrap_or_default()
        ),
        Finish::KeepBranch => "keep the branch".to_string(),
    };
    println!("  when it's done: {finish}");
}

pub(super) fn instructions(
    store: &Store,
    project: Option<String>,
    add: Option<String>,
    file: Option<PathBuf>,
) -> Result<()> {
    let kept = match &project {
        Some(name) => store.project(name)?.instructions,
        None => store.settings()?.instructions,
    };
    let new = match (add, file) {
        (Some(line), _) => format!("{kept}\n- {line}"),
        (None, Some(path)) => fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?,
        (None, None) => {
            match kept.is_empty() {
                true => println!("Nothing yet."),
                false => println!("{kept}"),
            }
            return Ok(());
        }
    };
    match &project {
        Some(name) => projects::change_instructions(store, name, &new)?,
        None => {
            let mut settings = store.settings()?;
            settings.instructions = settings::instructions(&new)?;
            store.save_settings(&settings)?;
        }
    }
    println!("Saved.");
    Ok(())
}
