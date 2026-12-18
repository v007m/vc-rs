use super::{CiLevel, GateUnit, Reducer, SummaryMetric};

#[test]
fn every_word_reads_back_from_its_key() {
    assert!(Reducer::ALL.into_iter().all(|reducer| Reducer::from_key(reducer.key()) == Some(reducer)));
    assert!(SummaryMetric::ALL.into_iter().all(|metric| SummaryMetric::from_key(metric.key()) == Some(metric)));
    assert!(CiLevel::ALL.into_iter().all(|level| CiLevel::from_percent(level.percent()) == Some(level)));
    assert_eq!(Reducer::from_key("pass_rate"), None);
    assert_eq!(SummaryMetric::from_key("errorRate"), None);
    assert_eq!(CiLevel::from_percent(85), None);
}

#[test]
fn shares_plain_numbers_and_latencies_take_their_own_units() {
    assert_eq!(Reducer::PassAll.unit(), GateUnit::Share);
    assert_eq!(Reducer::Excluded.unit(), GateUnit::Share);
    assert_eq!(Reducer::Gap.unit(), GateUnit::Plain);
    assert_eq!(Reducer::Kappa.unit(), GateUnit::Plain);
    assert_eq!(SummaryMetric::Cost.unit(), GateUnit::Plain);
    assert_eq!(SummaryMetric::FirstTokenP95.unit(), GateUnit::Duration);
}

#[test]
fn reducers_and_metrics_serialize_as_their_keys() {
    for reducer in Reducer::ALL {
        assert_eq!(serde_json::to_value(reducer).unwrap(), reducer.key());
    }
    for metric in SummaryMetric::ALL {
        assert_eq!(serde_json::to_value(metric).unwrap(), metric.key());
    }
}
