
use super::*;

#[test]
fn file_name_uses_forward_slash_segments() {
    assert_eq!(file_name("src-tauri/src/lib.rs"), "lib.rs");
    assert_eq!(file_name("lib.rs"), "lib.rs");
    assert_eq!(parent_dir("src-tauri/src/lib.rs"), "src-tauri/src");
    assert_eq!(parent_dir("lib.rs"), "");
}

#[test]
fn aliases_and_python_packages_resolve_to_analyzed_files() {
    use crate::detectors::facts::test_support::facts_for;
    let page = facts_for("src/app/page.tsx", FactKind::Code, Some("TypeScript"), 5);
    let header = facts_for(
        "src/components/Header.tsx",
        FactKind::Code,
        Some("TypeScript"),
        5,
    );
    let main = facts_for("pyapp/main.py", FactKind::Code, Some("Python"), 5);
    let billing = facts_for(
        "pyapp/services/billing.py",
        FactKind::Code,
        Some("Python"),
        5,
    );
    let package = facts_for(
        "pyapp/services/__init__.py",
        FactKind::Code,
        Some("Python"),
        1,
    );
    let facts = vec![page, header, main, billing, package];
    let index = ModuleIndex::new(&facts);

    assert_eq!(index.resolve(&facts[0], "@/components/Header"), Some(1));
    assert_eq!(index.resolve(&facts[0], "~/components/Header"), Some(1));
    assert_eq!(index.resolve(&facts[0], "@/missing"), None);
    assert_eq!(index.resolve(&facts[0], "react"), None);
    assert_eq!(index.resolve(&facts[2], "pyapp.services.billing"), Some(3));
    assert_eq!(index.resolve(&facts[2], "pyapp.services"), Some(4));
    assert_eq!(index.resolve(&facts[4], ".billing"), Some(3));
    assert_eq!(index.resolve(&facts[2], "os.path"), None);
}
