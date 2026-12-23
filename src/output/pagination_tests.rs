#![expect(clippy::unwrap_used)]

use super::{PageMetadata, ResultMetadata};

#[test]
fn metadata_omits_inapplicable_cursors_and_preserves_initial_window() {
    for (limit, offset) in [(None, None), (Some(0), Some(0)), (Some(2), Some(10))] {
        let metadata = ResultMetadata::Search(PageMetadata::new(false, limit, offset));
        let value = serde_json::to_value(&metadata).unwrap();
        assert_eq!(value["truncated"], false);
        assert_eq!(value["offset"], offset.unwrap_or(0));
        assert!(value.get("next_offset").is_none());
        assert_eq!(value.get("limit").is_some(), limit.is_some());
        assert!(!metadata.truncated());
    }
    let metadata = ResultMetadata::Search(PageMetadata::new(true, Some(2), Some(10)));
    assert_eq!(serde_json::to_value(&metadata).unwrap()["next_offset"], 12);
    assert!(metadata.truncated());
}
