//! What the documentation says about starting a task from a branch.

const CLI: &str = include_str!("../../../docs/cli.md");

#[test]
fn the_command_line_page_shows_how_to_start_from_a_branch() {
    assert!(
        CLI.lines()
            .any(|line| line.contains("task add") && line.contains("--from")),
        "docs/cli.md: no line shows \"task add\" with \"--from\""
    );
}

#[test]
fn the_command_line_page_says_only_commits_count() {
    // a paragraph, list item or table row is one line there
    let says_so = CLI.lines().any(|line| {
        let line = line.to_lowercase();
        line.contains("only commits count")
            || (line.contains("committed")
                && [
                    "not included",
                    "aren't included",
                    "isn't included",
                    "left out",
                ]
                .iter()
                .any(|words| line.contains(words)))
    });
    assert!(
        says_so,
        "docs/cli.md: no line says changes that aren't committed are not included"
    );
}

const GUIDE: &str = include_str!("../../../docs/guide.md");

#[test]
fn the_guide_describes_the_start_from_field() {
    let tasks: Vec<String> = GUIDE
        .lines()
        .skip_while(|line| *line != "## Tasks")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .map(str::to_lowercase)
        .collect();
    let says = |words: &[&str]| {
        tasks
            .iter()
            .any(|line| words.iter().any(|word| line.contains(word)))
    };

    assert!(
        says(&["start from"]),
        "docs/guide.md, Tasks: no line names the \"Start from\" field"
    );
    assert!(
        says(&["base branch"]) && says(&["your branches", "local branches", "local branch"]),
        "docs/guide.md, Tasks: it doesn't say the base branch or one of your branches can be chosen"
    );
    assert!(
        says(&[
            "not included",
            "aren't included",
            "isn't included",
            "left out",
            "only commits count",
        ]),
        "docs/guide.md, Tasks: it doesn't say changes that aren't committed are not included"
    );
}
