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
