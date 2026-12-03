use vc_diagnostics::Code;

use super::super::grpc::tests::{MONEY, ORDERS, api_file, compile};

const BLOCK: &str = "grpc:\n  service: shop.v1.Orders\n  proto: shop/v1/orders.proto\n";

/// The V2320 messages of a `PlaceOrder` call whose `body` is `body`, with the fix titles.
fn found(body: &str) -> Vec<(String, Vec<String>)> {
    let apis = format!("  - id: place\n    grpc: {{rpc: PlaceOrder}}\n    body:\n{body}");
    let compiled = compile(
        &api_file(BLOCK, &apis),
        &[("proto/shop/v1/orders.proto", ORDERS), ("proto/common/money.proto", MONEY)],
    );
    let all = compiled.diagnostics.iter();
    let unfit = all.filter(|found| found.code == Code::V2320);
    unfit.map(|found| (found.message.clone(), found.fixes.iter().map(|fix| fix.title.clone()).collect())).collect()
}

#[test]
fn a_body_that_fits_the_input_message_passes() {
    let body = "      customerId: c-1\n      total: {cents: 1999, currency: EUR}\n      tags: [new, gift]\n      quantities: {apple: 2}\n      status: PLACED\n      gift: true\n      weight: 1.5\n      deliverBy: '2026-12-01T00:00:00Z'\n";
    assert_eq!(found(body), []);
    assert_eq!(
        found("      customer_id: c-1\n      status: 1\n      total: {cents: '1999'}\n"),
        [],
        "proto names, enum numbers and int64 as text"
    );
}

#[test]
fn templates_and_dollar_keys_are_left_to_the_run() {
    let body = "      customerId: ${var.customerId}\n      total: ${var.total}\n      tags: ['${var.tag}']\n      gift: ${var.gift}\n";
    assert_eq!(found(body), []);
    assert_eq!(found("      $file: bodies/order.json\n"), []);
}

#[test]
fn an_unknown_field_is_v2320_with_the_close_field_name() {
    let found = found("      customerID: c-1\n      total: {cents: 1, curency: EUR}\n");
    let messages: Vec<&str> = found.iter().map(|(message, _)| message.as_str()).collect();
    assert_eq!(
        messages,
        ["`customerID` is not a field of `shop.v1.PlaceOrderRequest`", "`curency` is not a field of `shop.v1.Money`"]
    );
    assert_eq!(found[0].1, ["Replace with customerId"]);
    assert_eq!(found[1].1, ["Replace with currency"]);
}

#[test]
fn a_value_of_the_wrong_kind_is_v2320() {
    let body = "      gift: yes please\n      weight: heavy\n      total: {cents: 1.5}\n      tags: one\n      quantities: [1]\n      customerId: {id: 1}\n";
    let messages: Vec<String> = found(body).into_iter().map(|(message, _)| message).collect();
    assert_eq!(
        messages,
        [
            "this value is text, where the message takes a boolean",
            "this value is text, where the message takes a number",
            "this value is a number, where the message takes a whole number",
            "this value is text, where the message takes a list",
            "this value is a list, where the message takes a map",
            "this value is a map, where the message takes text",
        ]
    );
}

#[test]
fn an_enum_value_it_does_not_declare_is_v2320_with_the_close_name() {
    let found = found("      status: SHIPED\n");
    assert_eq!(
        found,
        [(
            "this value is text, where the message takes a value of `shop.v1.Status`".to_owned(),
            vec!["Replace with SHIPPED".to_owned()]
        )]
    );
}

#[test]
fn a_body_that_is_not_a_map_is_v2320() {
    let found = found("      [1, 2]\n");
    assert_eq!(
        found[0].0,
        "this value is a list, where the message takes a `shop.v1.PlaceOrderRequest` message, a map of its fields"
    );
}
