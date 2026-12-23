//! What the documentation says about the integration branch.

use std::fs;
use std::path::Path;

#[test]
fn the_guide_says_the_integration_branch_is_kept_up_to_date() {
    let guide = include_str!("../../../docs/guide.md");
    // a paragraph, list item or table row is one line there
    let says_so = guide.lines().any(|line| {
        (line.contains("integration branch") || line.contains("dev/<you>"))
            && line.contains("up to date")
    });
    assert!(
        says_so,
        "docs/guide.md: no line about the integration branch says it is kept \"up to date\""
    );
}

#[test]
fn a_decision_records_keeping_the_integration_branch_up_to_date() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/decisions");
    let recorded = fs::read_dir(folder).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let number = name.split('-').next().and_then(|n| n.parse::<u32>().ok());
        // records up to 0038 were written before this
        number.is_some_and(|number| number > 38)
            && fs::read_to_string(&path)
                .unwrap()
                .to_lowercase()
                .contains("integration branch")
    });
    assert!(
        recorded,
        "no new record in docs/decisions/ is about the integration branch"
    );
}
