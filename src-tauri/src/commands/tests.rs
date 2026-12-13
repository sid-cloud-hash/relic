
use super::*;

#[test]
fn artifact_ids_are_validated_before_storage_lookup() {
    let invalid = parse_artifact_id("not-a-uuid").unwrap_err();
    assert_eq!(invalid.code, "NotFound");
    assert!(!invalid.message.contains("not-a-uuid"));

    let valid = Uuid::new_v4();
    assert_eq!(parse_artifact_id(&valid.to_string()).unwrap(), valid);
}
