//! Which files make up the test gate. An implementer must not be able to pass by weakening it.

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Only the tester may change these.
pub fn is_test_file(path: &str) -> bool {
    let in_test_folder = path
        .split('/')
        .rev()
        .skip(1)
        .any(|part| matches!(part, "tests" | "test" | "__tests__"));
    let name = name_of(path);
    let extension = name.rsplit('.').next().unwrap_or("");
    let script = matches!(
        extension,
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts"
    );
    let python = extension == "py";
    // Only whole Rust test modules: a source file with inline tests also holds code.
    let rust = name == "tests.rs" || name.ends_with("_test.rs") || name.ends_with("_tests.rs");
    in_test_folder
        || rust
        || (script && (name.contains(".test.") || name.contains(".spec.")))
        || (python
            && (name.starts_with("test_") || name.ends_with("_test.py") || name == "conftest.py"))
}

/// Changing these can change what a check means. They may change, but the reviewer and the
/// user are told.
pub fn is_check_config(path: &str) -> bool {
    let name = name_of(path);
    let prefixed = [
        "jest.config.",
        "vitest.config.",
        "vite.config.",
        "playwright.config.",
        "eslint.config.",
        ".eslintrc",
        ".mocharc",
        "tsconfig",
    ];
    let exact = [
        "pytest.ini",
        "tox.ini",
        "setup.cfg",
        "pyproject.toml",
        "Cargo.toml",
        ".gitignore",
    ];
    prefixed.iter().any(|p| name.starts_with(p))
        || exact.contains(&name)
        || path.starts_with(".github/")
        || path.starts_with(".cargo/")
}

/// What a tester may also change where it is asked to set tests up. Not the CI files.
pub fn is_test_setup(path: &str) -> bool {
    !path.starts_with(".github/")
        && !path.starts_with(".cargo/")
        && (is_manifest(path) || is_check_config(path))
}

/// Whether `path` is the file or in the folder `under`.
pub fn is_under(path: &str, under: &str) -> bool {
    let under = under.trim_end_matches('/');
    path.strip_prefix(under)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A package manager's record of what it installed: long, and not written by hand.
pub fn is_lock_file(path: &str) -> bool {
    matches!(
        name_of(path),
        "package-lock.json"
            | "npm-shrinkwrap.json"
            | "pnpm-lock.yaml"
            | "yarn.lock"
            | "bun.lock"
            | "Cargo.lock"
            | "uv.lock"
            | "poetry.lock"
            | "Pipfile.lock"
            | "composer.lock"
            | "Gemfile.lock"
            | "go.sum"
    )
}

/// A change here means dependencies may have changed, so setup has to run again.
pub fn is_manifest(path: &str) -> bool {
    let name = name_of(path);
    matches!(
        name,
        "package.json"
            | "package-lock.json"
            | "pnpm-lock.yaml"
            | "yarn.lock"
            | "pyproject.toml"
            | "uv.lock"
            | "poetry.lock"
            | "Cargo.toml"
            | "Cargo.lock"
    ) || (name.starts_with("requirements") && name.ends_with(".txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_files_are_recognised() {
        for path in [
            "tests/api.rs",
            "src/__tests__/a.ts",
            "test/basic.js",
            "src/a.test.ts",
            "src/a.spec.jsx",
            "pkg/test_login.py",
            "pkg/login_test.py",
            "conftest.py",
        ] {
            assert!(is_test_file(path), "{path}");
        }
    }

    #[test]
    fn source_files_are_not_test_files() {
        for path in [
            "src/lib.rs",
            "src/latest.ts",
            "src/testing_utils.py",
            "docs/test.md",
            "src/contest.js",
            "test",
        ] {
            assert!(!is_test_file(path), "{path}");
        }
    }

    #[test]
    fn a_path_is_under_a_folder_only_at_a_whole_name() {
        assert!(is_under("src/auth/login.ts", "src/auth/"));
        assert!(is_under("src/auth.ts", "src/auth.ts"));
        assert!(!is_under("src/authors.ts", "src/auth"));
        assert!(is_test_setup("vitest.config.ts") && is_test_setup("package.json"));
        assert!(!is_test_setup(".github/workflows/ci.yml") && !is_test_setup("src/a.ts"));
    }

    #[test]
    fn config_and_manifests_are_recognised() {
        assert!(is_check_config("web/vitest.config.ts"));
        assert!(is_check_config(".github/workflows/ci.yml"));
        assert!(!is_check_config("src/config.ts"));
        assert!(is_manifest("api/requirements-dev.txt"));
        assert!(!is_manifest("src/package.rs"));
    }
}
