use std::collections::BTreeSet;

use vc_model::{Date, SourcePath};

use super::{Dated, Listing, Looked, Today};

fn paths(texts: &[&str]) -> BTreeSet<SourcePath> {
    texts.iter().map(|text| SourcePath::new(text).unwrap()).collect()
}

fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

#[test]
fn a_listing_answers_lookups_and_scans_and_records_each_with_its_answer() {
    let listed = paths(&["datasets/a.csv", "datasets/b/c.csv", "datasetsx.csv", "notes.txt"]);
    let listing = Listing::new(&listed);
    assert_eq!((listing.contains("notes.txt"), listing.contains("gone.txt")), (true, false));
    assert_eq!(listing.under("datasets/"), ["datasets/a.csv", "datasets/b/c.csv"]);
    assert_eq!(listing.under("zz/"), Vec::<&str>::new());
    let looked = listing.looked();
    assert_eq!(looked.found.into_iter().collect::<Vec<_>>(), [("gone.txt".into(), false), ("notes.txt".into(), true)]);
    let under: Vec<_> = looked.under.into_iter().collect();
    assert_eq!(
        under,
        [("datasets/".into(), vec!["datasets/a.csv".into(), "datasets/b/c.csv".into()]), ("zz/".into(), vec![])]
    );
    assert_eq!(looked.every, None);
    let listing = Listing::new(&listed);
    assert_eq!(listing.every().len(), 4);
    assert_eq!(listing.looked().every.map(|every| every.len()), Some(4));
}

#[test]
fn what_was_looked_up_holds_until_one_read_would_answer_otherwise() {
    let listed = paths(&["datasets/a.csv", "notes.txt", "x/y.json"]);
    let listing = Listing::new(&listed);
    let _ = (listing.contains("x/y.json"), listing.contains("x/z.json"), listing.under("datasets/"));
    let looked = listing.looked();
    let cases = [
        (&["datasets/a.csv", "x/y.json"][..], true),
        (&["datasets/a.csv", "x/y.json", "notes.txt", "reports/r.html"], true),
        (&["datasets/a.csv"], false),
        (&["datasets/a.csv", "x/y.json", "x/z.json"], false),
        (&["datasets/a.csv", "datasets/b.csv", "x/y.json"], false),
        (&["x/y.json"], false),
    ];
    for (now, holds) in cases {
        assert_eq!(looked.holds(&paths(now)), holds, "{now:?}");
    }
    let every = Listing::new(&listed);
    let _ = every.every();
    let every = every.looked();
    assert!(every.holds(&listed));
    assert!(!every.holds(&paths(&["datasets/a.csv", "notes.txt", "x/y.json", "z.txt"])), "every path was read");
    assert!(Looked::default().holds(&paths(&["anything.txt"])), "nothing was read");
}

#[test]
fn today_records_the_earliest_date_compared_while_nothing_had_passed() {
    let today = Today::new(Some(date("2026-11-03")));
    assert_eq!(today.dated(), Dated::Unread);
    assert_eq!(today.after(date("2026-11-10")), None);
    assert_eq!(today.dated(), Dated::Until(date("2026-11-10")));
    assert_eq!(today.after(date("2026-11-05")), None);
    assert_eq!(today.after(date("2026-11-20")), None);
    assert_eq!(today.dated(), Dated::Until(date("2026-11-05")));
}

#[test]
fn today_records_the_day_something_had_passed_on_whatever_is_compared_after() {
    let today = Today::new(Some(date("2026-11-03")));
    assert_eq!(today.after(date("2026-11-05")), None);
    assert_eq!(today.after(date("2026-11-03")), None, "a date that is today has not passed");
    assert_eq!(today.after(date("2026-11-02")), Some(date("2026-11-03")));
    assert_eq!(today.dated(), Dated::On(date("2026-11-03")));
    assert_eq!(today.after(date("2026-12-01")), None);
    assert_eq!(today.dated(), Dated::On(date("2026-11-03")), "a day something passed on stays");
    let unknown = Today::new(None);
    assert_eq!(unknown.after(date("2026-11-02")), None);
    assert_eq!(unknown.dated(), Dated::Until(date("2026-11-02")));
}

#[test]
fn what_was_dated_holds_on_the_days_that_read_the_same() {
    let cases = [
        (Dated::Unread, None, true),
        (Dated::Unread, Some("2030-01-01"), true),
        (Dated::Until(date("2026-11-05")), None, true),
        (Dated::Until(date("2026-11-05")), Some("2026-11-05"), true),
        (Dated::Until(date("2026-11-05")), Some("2026-11-06"), false),
        (Dated::On(date("2026-11-03")), Some("2026-11-03"), true),
        (Dated::On(date("2026-11-03")), Some("2026-11-04"), false),
        (Dated::On(date("2026-11-03")), None, false),
    ];
    for (dated, today, holds) in cases {
        assert_eq!(dated.holds(today.map(date)), holds, "{dated:?} on {today:?}");
    }
}
