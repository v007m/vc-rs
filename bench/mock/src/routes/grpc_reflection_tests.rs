use prost_reflect::{DescriptorPool, DynamicMessage, Value};

use super::{FILE, answered, compiled, message, text};

fn ask(pool: &DescriptorPool, field: &str, asked: &str) -> DynamicMessage {
    let fields = vec![("host", Value::String("mock".to_owned())), (field, Value::String(asked.to_owned()))];
    message(pool, "ServerReflectionRequest", fields).unwrap()
}

fn field(reply: &DynamicMessage, name: &str) -> Option<DynamicMessage> {
    let value = reply.has_field_by_name(name).then(|| reply.get_field_by_name(name)).flatten()?;
    value.as_message().cloned()
}

#[test]
fn a_symbol_of_the_package_or_the_file_by_name_is_answered_with_the_file_and_the_request_echoed() {
    let pool = compiled().unwrap();
    let file = pool.get_file_by_name(FILE).unwrap().encode_to_vec();
    for found in [ask(&pool, "file_containing_symbol", "orders.v1.OrderService"), ask(&pool, "file_by_filename", FILE)]
    {
        let reply = answered(&pool, found.clone()).unwrap();
        assert_eq!(text(&reply, "valid_host").as_deref(), Some("mock"));
        assert_eq!(field(&reply, "original_request"), Some(found));
        let sent = field(&reply, "file_descriptor_response").unwrap();
        let files = sent.get_field_by_name("file_descriptor_proto").unwrap().as_list().unwrap().to_vec();
        assert_eq!(files, [Value::Bytes(file.clone().into())]);
    }
}

#[test]
fn anything_else_is_not_found() {
    let pool = compiled().unwrap();
    for (kind, asked) in [("file_containing_symbol", "shop.v1.Carts"), ("file_by_filename", "other.proto")] {
        let error = field(&answered(&pool, ask(&pool, kind, asked)).unwrap(), "error_response").unwrap();
        assert_eq!(error.get_field_by_name("error_code").unwrap().as_i32(), Some(5));
        assert_eq!(text(&error, "error_message"), Some(format!("{asked} not found")));
    }
}

#[test]
fn list_services_names_the_orders_and_the_reflection_service() {
    let pool = compiled().unwrap();
    let listed = field(&answered(&pool, ask(&pool, "list_services", "")).unwrap(), "list_services_response").unwrap();
    let services = listed.get_field_by_name("service").unwrap().as_list().unwrap().to_vec();
    let names: Vec<_> = services.iter().filter_map(|service| text(service.as_message()?, "name")).collect();
    assert_eq!(names, ["orders.v1.OrderService", "grpc.reflection.v1.ServerReflection"]);
}
