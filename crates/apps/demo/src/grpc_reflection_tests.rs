use axum::body::Bytes;
use prost::Message;
use protox::prost_reflect::DescriptorPool;

use super::{Answer, Ask, FILE, NOT_FOUND};
use crate::grpc::frame;
use crate::testing::call;

const PATH: &str = "/grpc.reflection.v1.ServerReflection/ServerReflectionInfo";

async fn reflect(asks: &[Ask]) -> Vec<Answer> {
    let body = Bytes::from(asks.iter().flat_map(|ask| frame(ask).to_vec()).collect::<Vec<_>>());
    let (_, replies, trailers) = call(PATH, "application/grpc", body).await;
    assert_eq!(trailers.0, "0");
    replies.iter().map(|reply| Answer::decode(reply.as_slice()).unwrap()).collect()
}

fn ask(host: &str) -> Ask {
    Ask { host: host.to_owned(), ..Ask::default() }
}

#[tokio::test]
async fn it_lists_the_greeter_and_itself_echoing_the_ask() {
    let listing = Ask { list_services: Some(String::new()), ..ask("localhost:7421") };
    let [answer] = reflect(std::slice::from_ref(&listing)).await.try_into().unwrap();
    let names: Vec<String> =
        answer.list_services_response.unwrap().service.into_iter().map(|named| named.name).collect();
    assert_eq!(names, ["demo.v1.GreeterService", "grpc.reflection.v1.ServerReflection"]);
    assert_eq!((answer.valid_host.as_str(), answer.original_request), ("localhost:7421", Some(listing)));
}

#[tokio::test]
async fn a_demo_symbol_or_the_file_name_gets_the_compiled_proto() {
    let by_symbol = Ask { file_containing_symbol: Some("demo.v1.GreeterService".to_owned()), ..ask("") };
    let by_name = Ask { file_by_filename: Some(FILE.to_owned()), ..ask("") };
    for answer in reflect(&[by_symbol, by_name]).await {
        let files = answer.file_descriptor_response.unwrap().file_descriptor_proto;
        let pool = DescriptorPool::decode(
            protox::prost_reflect::prost_types::FileDescriptorSet {
                file: files.iter().map(|file| Message::decode(file.as_slice()).unwrap()).collect(),
            }
            .encode_to_vec()
            .as_slice(),
        )
        .unwrap();
        let service = pool.get_service_by_name("demo.v1.GreeterService").unwrap();
        assert_eq!(service.methods().map(|method| method.name().to_owned()).collect::<Vec<_>>(), ["SayHello"]);
    }
}

#[tokio::test]
async fn anything_else_is_not_found() {
    let other = Ask { file_containing_symbol: Some("orders.v1.OrderService".to_owned()), ..ask("") };
    let [answer] = reflect(&[other]).await.try_into().unwrap();
    let refusal = answer.error_response.unwrap();
    assert_eq!((refusal.error_code, refusal.error_message.as_str()), (NOT_FOUND, "orders.v1.OrderService not found"));
}

#[tokio::test]
async fn a_body_that_is_not_framed_asks_is_internal() {
    let (_, replies, trailers) = call(PATH, "application/grpc", Bytes::from_static(b"\x00\x00")).await;
    assert_eq!((replies.len(), trailers.0.as_str()), (0, "13"));
}
