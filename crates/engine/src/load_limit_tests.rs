use serde_json::json;
use vc_loadtest::Unit;

use super::as_written;

#[test]
fn a_share_limit_keeps_its_percentage() {
    assert_eq!(as_written(Unit::SHARE, &json!({"$lt": 0.01})), json!({"$lt": "1%"}));
    assert_eq!(as_written(Unit::SHARE, &json!({"$between": [0.005, 0.5]})), json!({"$between": ["0.5%", "50%"]}));
}

#[test]
fn another_unit_s_limit_is_as_it_was() {
    assert_eq!(as_written(Unit::MS, &json!({"$lt": 30.0})), json!({"$lt": 30.0}));
    assert_eq!(as_written(Unit::PER_SECOND, &json!({"$gte": 20})), json!({"$gte": 20}));
}
