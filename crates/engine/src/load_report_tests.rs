use super::LoadReport;

#[test]
fn one_iteration_is_singular() {
    let one = LoadReport { iterations: 1, errors: 1, ..LoadReport::default() };
    let text = one.text();
    assert!(text.contains(" · 1 iteration (") && text.contains(" · 1 error"), "{text}");
    let more = LoadReport { iterations: 2, errors: 0, ..LoadReport::default() };
    assert!(more.text().contains(" · 2 iterations (") && more.text().contains(" · 0 errors"), "{}", more.text());
}
