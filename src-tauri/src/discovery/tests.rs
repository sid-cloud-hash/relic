
use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/relic-mini-repo")
}

fn temp_root(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("relic-discovery-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&root).expect("create temp scan root");
    root
}

#[test]
fn discovery_skips_dependency_output_and_does_not_follow_symlinks() {
    let result = discover(&fixture_root(), ScanLimits::for_test()).unwrap();
    assert!(result
        .files
        .iter()
        .all(|file| !file.relative_path.starts_with("node_modules/")));
    assert!(result.files.iter().all(|file| !file.is_symlink));
}

#[test]
fn discovery_lists_fixture_files_with_relative_forward_slash_paths() {
    let result = discover(&fixture_root(), ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    for expected in [
        "package.json",
        "README.md",
        "src/client.ts",
        "src/client.test.ts",
        ".env.example",
    ] {
        assert!(paths.contains(&expected), "missing {expected} in {paths:?}");
    }
    assert!(!result.partial);
    assert_eq!(result.limits, ScanLimits::for_test());
    assert_eq!(result.stats.files_included, result.files.len());
    assert!(result.stats.files_found >= result.stats.files_included);
    assert!(result.stats.bytes_included > 0);
    assert_eq!(result.stats.paths_skipped_non_utf8, 0);
    assert!(result
        .files
        .iter()
        .all(|file| !file.relative_path.contains('\\')));
    assert!(result
        .files
        .iter()
        .all(|file| !file.relative_path.starts_with('/')));
    assert!(result
        .files
        .iter()
        .all(|file| !file.relative_path.contains(":/")));
}

#[test]
fn discovery_marks_partial_when_the_file_limit_is_hit() {
    let limits = ScanLimits {
        max_files: 1,
        ..ScanLimits::for_test()
    };
    let result = discover(&fixture_root(), limits).unwrap();

    assert!(result.partial);
    assert_eq!(result.files.len(), 1);
}

#[test]
fn discovery_marks_partial_when_the_byte_limit_is_hit() {
    let limits = ScanLimits {
        max_total_bytes: 1,
        ..ScanLimits::for_test()
    };
    let result = discover(&fixture_root(), limits).unwrap();

    assert!(result.partial);
    assert!(result.files.is_empty());
}

#[test]
fn discovery_marks_partial_when_the_entry_budget_is_hit() {
    let root = temp_root("entries");
    for index in 0..20 {
        fs::create_dir_all(root.join(format!("empty-{index}"))).unwrap();
    }
    let limits = ScanLimits {
        max_entries: 5,
        ..ScanLimits::for_test()
    };

    let result = discover(&root, limits).unwrap();
    assert!(result.partial);
    assert!(result.files.is_empty());

    fs::remove_dir_all(&root).ok();
}

#[test]
fn pruned_entries_count_against_the_entry_budget() {
    let root = temp_root("pruned-entries");
    for name in ["node_modules", "target", "dist", "build", ".next", ".nuxt"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    fs::write(root.join("main.ts"), "export const a = 1;\n").unwrap();
    let limits = ScanLimits {
        max_entries: 4,
        ..ScanLimits::for_test()
    };

    let result = discover(&root, limits).unwrap();
    assert!(result.partial);
    assert!(result.stats.entries_seen <= 4);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn discovery_marks_partial_when_the_time_budget_is_already_spent() {
    let limits = ScanLimits {
        max_elapsed: Duration::ZERO,
        ..ScanLimits::for_test()
    };
    let result = discover(&fixture_root(), limits).unwrap();

    assert!(result.partial);
    assert!(result.files.is_empty());
}

#[test]
fn discovery_keeps_a_regular_file_named_like_a_skipped_directory() {
    let root = temp_root("named-target");
    fs::write(root.join("target"), "a source file\n").unwrap();
    fs::write(root.join("README.md"), "# hi\n").unwrap();

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();
    assert!(paths.contains(&"target"));

    fs::remove_dir_all(&root).ok();
}

#[test]
fn discovery_skips_linked_files_and_directories_when_links_can_be_created() {
    let root = temp_root("links");
    let outside = temp_root("links-outside");
    fs::write(outside.join("secret.txt"), "outside content\n").unwrap();
    fs::write(root.join("local.txt"), "local content\n").unwrap();
    let linked_file = root.join("linked-file.txt");
    let linked_dir = root.join("linked-dir");

    #[cfg(windows)]
    {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        if symlink_file(outside.join("secret.txt"), &linked_file).is_err()
            || symlink_dir(&outside, &linked_dir).is_err()
        {
            fs::remove_dir_all(&root).ok();
            fs::remove_dir_all(&outside).ok();
            return;
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::symlink;
        if symlink(outside.join("secret.txt"), &linked_file).is_err()
            || symlink(&outside, &linked_dir).is_err()
        {
            fs::remove_dir_all(&root).ok();
            fs::remove_dir_all(&outside).ok();
            return;
        }
    }

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();
    assert_eq!(paths, vec!["local.txt"]);

    fs::remove_dir_all(&root).ok();
    fs::remove_dir_all(&outside).ok();
}

#[test]
fn discovery_marks_partial_and_prunes_below_the_depth_limit() {
    let limits = ScanLimits {
        max_depth: 1,
        ..ScanLimits::for_test()
    };
    let result = discover(&fixture_root(), limits).unwrap();

    assert!(result.partial);
    assert!(result
        .files
        .iter()
        .all(|file| !file.relative_path.starts_with("src/")));
    assert!(result
        .files
        .iter()
        .any(|file| file.relative_path == "README.md"));
}

#[test]
fn discovery_rejects_missing_roots_and_non_directories() {
    let missing = fixture_root().join("does-not-exist");
    assert!(matches!(
        discover(&missing, ScanLimits::for_test()),
        Err(ScanError::RootNotFound)
    ));

    let file = fixture_root().join("package.json");
    assert!(matches!(
        discover(&file, ScanLimits::for_test()),
        Err(ScanError::RootNotDirectory)
    ));

    assert!(matches!(
        discover(Path::new("relative-root"), ScanLimits::for_test()),
        Err(ScanError::RootNotAbsolute)
    ));
}

#[test]
fn discovery_rejects_a_linked_root_when_links_can_be_created() {
    let outside = temp_root("linked-root-target");
    fs::write(outside.join("README.md"), "# hi\n").unwrap();
    let linked_root =
        std::env::temp_dir().join(format!("relic-discovery-linked-root-{}", Uuid::new_v4()));

    #[cfg(windows)]
    let created = std::os::windows::fs::symlink_dir(&outside, &linked_root).is_ok();
    #[cfg(not(windows))]
    let created = std::os::unix::fs::symlink(&outside, &linked_root).is_ok();

    if created {
        assert!(matches!(
            discover(&linked_root, ScanLimits::for_test()),
            Err(ScanError::RootIsLink)
        ));
        fs::remove_file(&linked_root).ok();
    }

    fs::remove_dir_all(&outside).ok();
}

#[test]
fn discovery_skips_build_outputs_and_flags_binary_files() {
    let root = temp_root("skip");
    fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    fs::create_dir_all(root.join("target/debug")).unwrap();
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::create_dir_all(root.join("build")).unwrap();
    fs::create_dir_all(root.join(".next/cache")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir_all(root.join(".venv/lib")).unwrap();
    fs::create_dir_all(root.join("__pycache__")).unwrap();
    fs::create_dir_all(root.join("coverage")).unwrap();
    fs::create_dir_all(root.join("vendor/pkg")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();

    fs::write(root.join("node_modules/pkg/index.js"), "ignore me").unwrap();
    fs::write(root.join("target/debug/app.exe"), "ignore me").unwrap();
    fs::write(root.join("dist/out.js"), "ignore me").unwrap();
    fs::write(root.join("build/out.js"), "ignore me").unwrap();
    fs::write(root.join(".next/cache/data"), "ignore me").unwrap();
    fs::write(root.join(".git/config"), "ignore me").unwrap();
    fs::write(root.join(".venv/lib/site.py"), "ignore me").unwrap();
    fs::write(root.join("__pycache__/mod.pyc"), "ignore me").unwrap();
    fs::write(root.join("coverage/report.html"), "ignore me").unwrap();
    fs::write(root.join("vendor/pkg/lib.rs"), "ignore me").unwrap();
    fs::write(root.join(".DS_Store"), "ignore me").unwrap();
    fs::write(root.join("assets/logo.bin"), [0u8, 159, 146, 150]).unwrap();
    fs::write(root.join("src_main.rs"), "fn main() {}\n").unwrap();

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    assert_eq!(paths, vec!["assets/logo.bin", "src_main.rs"]);
    assert!(result.files[0].is_binary);
    assert!(!result.files[1].is_binary);
    assert!(!result.partial);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn discovery_skips_a_git_pointer_file() {
    let root = temp_root("git-file");
    fs::write(root.join(".git"), "gitdir: ../actual-git-dir\n").unwrap();
    fs::write(root.join("README.md"), "# hi\n").unwrap();

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    assert!(result.files.iter().all(|file| file.relative_path != ".git"));
    assert_eq!(result.files.len(), 1);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn discovery_never_reads_more_than_the_per_file_limit() {
    let root = temp_root("oversized");
    fs::write(root.join("small.txt"), b"abc").unwrap();
    fs::write(root.join("large.txt"), vec![b'a'; 128]).unwrap();

    let limits = ScanLimits {
        max_file_bytes: 16,
        max_total_bytes: 4096,
        ..ScanLimits::for_test()
    };
    let result = discover(&root, limits).unwrap();

    assert!(result.partial);
    assert!(result
        .files
        .iter()
        .all(|file| file.relative_path != "large.txt"));
    assert!(result.files.iter().all(|file| file.size_bytes <= 16));

    fs::remove_dir_all(&root).ok();
}

#[test]
fn scan_error_display_is_safe_and_has_no_root_path() {
    let error = discover(Path::new("relic-missing-root"), ScanLimits::for_test()).unwrap_err();
    let text = format!("{error} {error:?}");
    assert!(!text.contains("relic-missing-root"));
    assert!(!text.contains(":\\"));
}

#[test]
fn a_cancelled_discovery_stops_without_partial_output() {
    let cancelled_through = Arc::new(AtomicU64::new(1));
    let cancellation = ScanCancellation::new(1, Arc::clone(&cancelled_through));

    let error = discover_with_cancel(&fixture_root(), ScanLimits::for_test(), Some(&cancellation))
        .unwrap_err();

    assert_eq!(error, ScanError::Cancelled);
    assert!(!format!("{error:?}").contains(":\\"));
}

#[test]
fn a_later_generation_is_not_cancelled_by_an_earlier_request() {
    let cancelled_through = Arc::new(AtomicU64::new(1));

    assert!(ScanCancellation::new(1, Arc::clone(&cancelled_through)).is_cancelled());
    assert!(!ScanCancellation::new(2, cancelled_through).is_cancelled());
}

#[test]
fn exclusions_prune_matching_directories_and_files_case_insensitively() {
    let root = temp_root("exclusions");
    fs::create_dir_all(root.join("src/generated")).unwrap();
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("docs/generated")).unwrap();
    fs::write(root.join("src/main.ts"), "export const a = 1;\n").unwrap();
    fs::write(root.join("src/generated/types.ts"), "export type A = 1;\n").unwrap();
    fs::write(root.join("docs/guide.md"), "# Guide\n").unwrap();
    fs::write(root.join("docs/generated/api.md"), "# API\n").unwrap();
    fs::write(root.join("README.md"), "# Readme\n").unwrap();

    let options = ScanOptions::from_exclusions(vec![
        "GENERATED".to_string(),
        "docs/generated".to_string(),
        "readme.md".to_string(),
    ])
    .unwrap();
    let result =
        discover_with_options(&root, ScanLimits::for_test(), &options, None, None).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    assert_eq!(paths, vec!["docs/guide.md", "src/main.ts"]);
    assert_eq!(result.stats.directories_excluded, 2);
    assert_eq!(result.stats.files_skipped_excluded, 1);
    assert!(!result.partial);
    assert_eq!(result.stats.files_included, result.files.len());

    fs::remove_dir_all(&root).ok();
}

#[test]
fn scan_options_reject_unsafe_or_ambiguous_exclusions() {
    for entries in [
        vec![String::new()],
        vec!["/etc".to_string()],
        vec!["..".to_string()],
        vec!["docs/../private".to_string()],
        vec!["docs//private".to_string()],
        vec!["docs\\private".to_string()],
        vec!["C:private".to_string()],
        vec!["bad\nname".to_string()],
        vec!["a".repeat(MAX_EXCLUSION_CHARS + 1)],
        (0..=MAX_EXCLUSIONS)
            .map(|index| format!("entry-{index}"))
            .collect(),
    ] {
        assert!(
            ScanOptions::from_exclusions(entries.clone()).is_err(),
            "expected rejection of {entries:?}"
        );
    }

    assert_eq!(
        ScanOptions::from_exclusions(vec![String::new()]),
        Err(ScanOptionsError::EmptyExclusion)
    );
    assert_eq!(
        ScanOptions::from_exclusions(vec!["docs/../private".to_string()]),
        Err(ScanOptionsError::InvalidSegment)
    );
    assert_eq!(
        ScanOptions::from_exclusions(vec!["/etc".to_string()]),
        Err(ScanOptionsError::AbsoluteExclusion)
    );
}

#[test]
fn duplicate_exclusions_collapse_to_one_entry() {
    let options = ScanOptions::from_exclusions(vec![
        "SRC".to_string(),
        "src".to_string(),
        " assets ".to_string(),
    ])
    .unwrap();

    assert_eq!(options.exclusions.len(), 2);
}

#[test]
fn discovery_preserves_unusual_but_valid_unicode_names() {
    let root = temp_root("unicode-names");
    for name in ["space name.txt", "emoji-🙂.md", "hash#file$.ts"] {
        fs::write(root.join(name), "content\n").unwrap();
    }

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    assert_eq!(
        paths,
        vec!["emoji-🙂.md", "hash#file$.ts", "space name.txt"]
    );
    assert_eq!(result.stats.paths_skipped_non_utf8, 0);

    fs::remove_dir_all(&root).ok();
}

#[cfg(unix)]
#[test]
fn discovery_skips_non_utf8_names_instead_of_collapsing_them() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let root = temp_root("non-utf8");
    let invalid = OsString::from_vec(vec![b'n', b'o', b'n', 0x80, b'.', b't', b'x', b't']);
    fs::write(root.join(&invalid), "content\n").unwrap();
    fs::write(root.join("valid.txt"), "content\n").unwrap();

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    assert_eq!(paths, vec!["valid.txt"]);
    assert_eq!(result.stats.paths_skipped_non_utf8, 1);
    assert!(result.partial);

    fs::remove_dir_all(&root).ok();
}

#[cfg(unix)]
#[test]
fn discovery_skips_control_characters_in_names_without_failing_the_scan() {
    let root = temp_root("control-name");
    fs::write(root.join("odd\nname.txt"), "content\n").unwrap();
    fs::write(root.join("valid.txt"), "content\n").unwrap();

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    assert_eq!(paths, vec!["valid.txt"]);
    assert_eq!(result.stats.paths_skipped_control, 1);
    assert!(result.partial);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn same_file_name_in_different_directories_is_not_deduplicated() {
    let root = temp_root("same-names");
    fs::create_dir_all(root.join("a")).unwrap();
    fs::create_dir_all(root.join("b")).unwrap();
    fs::write(root.join("a/index.ts"), "export {};\n").unwrap();
    fs::write(root.join("b/index.ts"), "export {};\n").unwrap();

    let result = discover(&root, ScanLimits::for_test()).unwrap();
    let paths: Vec<&str> = result
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();

    assert_eq!(paths, vec!["a/index.ts", "b/index.ts"]);
    assert_eq!(result.stats.duplicate_paths_skipped, 0);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn discovery_emits_path_free_progress_for_the_walk() {
    let mut events = Vec::new();
    let result = discover_with_options(
        &fixture_root(),
        ScanLimits::for_test(),
        &ScanOptions::default(),
        None,
        Some(&mut |progress| events.push(progress)),
    )
    .unwrap();

    assert!(!events.is_empty());
    assert!(events
        .iter()
        .all(|event| event.phase == ScanPhase::Discovering));
    let last = events.last().unwrap();
    assert_eq!(last.files_found, result.files.len());
    assert_eq!(last.bytes_found, result.stats.bytes_included);
    assert!(last.entries_seen >= last.files_found);
}
