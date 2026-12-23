use bigpace_engine::protect::is_test_file;

#[test]
fn rust_test_modules_are_test_files() {
    for path in [
        "src/pipeline/tests.rs",
        "src/tests.rs",
        "src/login_test.rs",
        "src/login_tests.rs",
    ] {
        assert!(is_test_file(path), "{path}");
    }
}

#[test]
fn rust_source_files_with_similar_names_are_not_test_files() {
    for path in ["src/latest.rs", "src/contests.rs", "src/testing.rs"] {
        assert!(!is_test_file(path), "{path}");
    }
}

#[test]
fn architecture_says_which_rust_files_count_as_tests() {
    let line = include_str!("../../../docs/architecture.md")
        .lines()
        .find(|line| line.starts_with("- **Rust.**"))
        .expect("docs/architecture.md has a \"Rust\" line");

    // `tests.rs` as a file name of its own, not only as the end of `_tests.rs`.
    let names_tests_rs = line
        .match_indices("tests.rs")
        .any(|(at, _)| !line[..at].ends_with('_'));
    assert!(names_tests_rs, "tests.rs is missing: {line}");
    for name in ["_test.rs", "_tests.rs"] {
        assert!(line.contains(name), "{name} is missing: {line}");
    }
}
