//! `.proto` texts compiled for the tests, as the engine hands them over: an encoded
//! `FileDescriptorSet` holding the file and everything it imports.

use protox::Compiler;
use protox::file::{ChainFileResolver, File, FileResolver, GoogleFileResolver};

/// The orders service: a unary, a server-streaming, a client-streaming and a bidi rpc.
pub const ORDERS: &str = r#"
syntax = "proto3";
package orders.v1;

enum State {
  STATE_UNSPECIFIED = 0;
  PLACED = 1;
}

message GetOrderRequest { string order_id = 1; }
message Order { string id = 1; State state = 2; int64 total_cents = 3; }
message OrderSummary { int32 count = 1; }

service OrderService {
  rpc GetOrder(GetOrderRequest) returns (Order);
  rpc WatchOrder(GetOrderRequest) returns (stream Order);
  rpc PlaceOrders(stream Order) returns (OrderSummary);
  rpc TrackOrders(stream GetOrderRequest) returns (stream Order);
}
"#;

/// The encoded descriptors of `name`, compiled from `files` (name and text).
pub fn compiled(files: &[(&'static str, &'static str)], name: &str) -> Vec<u8> {
    let mut chain = ChainFileResolver::new();
    chain.add(Texts(files.to_vec()));
    chain.add(GoogleFileResolver::new());
    let mut compiler = Compiler::with_file_resolver(chain);
    compiler.include_imports(true);
    compiler.open_file(name).unwrap();
    compiler.encode_file_descriptor_set()
}

struct Texts(Vec<(&'static str, &'static str)>);

impl FileResolver for Texts {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        let text = self.0.iter().find(|(file, _)| *file == name).map(|(_, text)| *text);
        File::from_source(name, text.ok_or_else(|| protox::Error::file_not_found(name))?)
    }
}
