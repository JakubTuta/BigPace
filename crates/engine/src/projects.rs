//! Adding a project and changing how it is checked, for the command line and the app.

mod add;
mod change;
mod scout;
mod trial;
mod view;

use std::path::Path;

use anyhow::{Result, ensure};

use crate::process::{self, Cancel, capture};

pub use self::add::Found;
pub use self::add::NewProject;
pub use self::add::add;
pub use self::add::build;
use self::add::cleaned;
pub use self::add::existing;
pub use self::add::in_folder;
pub use self::add::inspect;
pub use self::add::keeping;
pub use self::add::refresh_remotes;
use self::add::top;
pub use self::change::Overrides;
pub use self::change::change_branches;
pub use self::change::change_checks;
pub use self::change::change_env_file;
pub use self::change::change_instructions;
pub use self::change::change_lookup;
pub use self::change::change_overrides;
pub use self::change::change_screen;
pub use self::change::change_server;
pub use self::change::change_trusted;
pub use self::change::remember;
pub use self::change::remove;
pub use self::scout::Scouted;
pub use self::scout::scout;
use self::trial::LIMIT;
pub use self::trial::Trial;
pub use self::trial::Tried;
pub(crate) use self::trial::in_trial;
pub(crate) use self::trial::run_trial;
pub use self::trial::try_command;
pub use self::view::ProjectView;
pub use self::view::ServerChoice;
pub(crate) use self::view::branches;
pub(crate) use self::view::ensure_branch;
pub use self::view::views;

/// Git on the user's own repository.
pub(crate) fn git(folder: &Path, args: &[&str]) -> Result<String> {
    let mut command = process::command("git");
    command.arg("-C").arg(folder).args(args);
    let (finished, stdout) = capture(command, b"", LIMIT, &Cancel::default())?;
    ensure!(finished.ok(), "{}", finished.stderr.trim());
    Ok(String::from_utf8_lossy(&stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::trial::TRIAL;
    use super::*;
    use crate::pipeline::tests::LocalSandbox;
    use crate::store::Store;
    use crate::task::Finish;

    fn repository() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("thing");
        fs::create_dir_all(repo.join("src")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        git(&repo, &["config", "user.name", "Me"]).unwrap();
        git(&repo, &["config", "user.email", "me@example.com"]).unwrap();
        fs::write(repo.join("package.json"), r#"{"scripts":{"test":"x"}}"#).unwrap();
        fs::write(repo.join("src/a.js"), "").unwrap();
        git(&repo, &["add", "-A"]).unwrap();
        git(&repo, &["commit", "-qm", "start"]).unwrap();
        (folder, repo)
    }

    fn new(found: Found) -> NewProject {
        NewProject {
            repo: found.repo,
            name: found.name,
            base: found.base,
            checks: found.checks,
            finish: None,
            dev_branch: None,
            gate: Default::default(),
        }
    }

    fn no_login() -> Result<String> {
        anyhow::bail!("not on GitHub")
    }

    #[test]
    fn a_folder_inside_a_repository_is_added_as_the_repository_once() {
        let (folder, repo) = repository();
        let found = inspect(&repo.join("src")).unwrap();
        assert_eq!(found.name, "thing");
        assert_eq!(found.base, "main");
        assert_eq!(found.checks.test, "npm test");
        assert_eq!(found.sources["test"], "package.json");

        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let project = build(new(found), &no_login).unwrap();
        assert_eq!(project.finish, None);
        add(&store, &project).unwrap();
        let mut again = project.clone();
        assert!(add(&store, &again).is_err());
        again.name = "other".into();
        assert!(add(&store, &again).is_err());
        assert!(!views(&store).unwrap()[0].missing);
    }

    #[test]
    fn a_github_remote_added_later_is_noticed() {
        let (folder, repo) = repository();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        add(
            &store,
            &build(new(inspect(&repo).unwrap()), &no_login).unwrap(),
        )
        .unwrap();

        let login = || Ok("Me".to_string());
        refresh_remotes(&store, &login).unwrap();
        assert_eq!(store.project("thing").unwrap().github, None);
        git(
            &repo,
            &["remote", "add", "origin", "https://github.com/me/thing.git"],
        )
        .unwrap();
        refresh_remotes(&store, &login).unwrap();
        let project = store.project("thing").unwrap();
        assert_eq!(project.github.as_deref(), Some("me/thing"));
        assert_eq!(project.dev_branch.as_deref(), Some("dev/me"));
    }

    #[test]
    fn adding_a_project_again_keeps_what_was_chosen_for_it() {
        let (folder, repo) = repository();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let first = build(new(inspect(&repo).unwrap()), &no_login).unwrap();
        add(&store, &first).unwrap();
        let chosen = Overrides {
            max_rounds: Some(5),
            risky_paths: vec!["src".into()],
            ..Overrides::default()
        };
        change_overrides(&store, "thing", chosen).unwrap();

        let found = inspect(&repo).unwrap();
        let before = existing(&store, "Thing", &found.repo).unwrap().unwrap();
        let again = keeping(build(new(found), &no_login).unwrap(), &before);
        assert_eq!(
            (again.max_rounds, again.risky_paths),
            (Some(5), vec!["src".into()])
        );
        assert_eq!(
            in_folder(&store, &first.repo).unwrap().unwrap().name,
            "thing"
        );
        // the name is taken: it is not for a project in another folder
        let (_other, elsewhere) = repository();
        assert!(existing(&store, "thing", &elsewhere).is_err());
        assert!(existing(&store, "another", &first.repo).is_err());
    }

    #[test]
    fn commands_are_tidied_and_a_project_keeps_its_test_command() {
        let (folder, repo) = repository();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let project = build(new(inspect(&repo).unwrap()), &no_login).unwrap();
        add(&store, &project).unwrap();

        let mut checks = project.checks.clone();
        checks.setup = Some("  ".into());
        checks.test = " npm run unit ".into();
        change_checks(&store, "thing", checks.clone()).unwrap();
        let saved = store.project("thing").unwrap().checks;
        assert_eq!((saved.setup, saved.test.as_str()), (None, "npm run unit"));
        checks.test.clear();
        assert!(change_checks(&store, "thing", checks).is_err());
        let pull_request = Overrides {
            finish: Some(Finish::PullRequest),
            ..Overrides::default()
        };
        assert!(change_overrides(&store, "thing", pull_request).is_err());
    }

    #[test]
    fn a_command_is_tried_on_a_copy_that_is_removed_afterwards() {
        let (folder, repo) = repository();
        let project = build(new(inspect(&repo).unwrap()), &no_login).unwrap();
        let sandbox = LocalSandbox::new(folder.path().join("sandbox"));
        let tried = try_command(
            &sandbox,
            &project,
            &Trial {
                setup: None,
                command: Some("npm test".into()),
            },
        )
        .unwrap();
        assert!(tried.passed);
        assert_eq!(sandbox.removed(), [TRIAL]);
        let nothing = Trial {
            setup: None,
            command: Some(" ".into()),
        };
        assert!(try_command(&sandbox, &project, &nothing).is_err());
    }
}
