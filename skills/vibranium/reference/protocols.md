# GraphQL, JSON-RPC, gRPC, SSE and WebSocket (for agents)

An api file's `type` sets how its apis talk to the server: `http` (the default), `graphql`, `jsonrpc`, `grpc`, `sse` or `websocket`. A file's `type` is the default for its apis; one api may set its own. Tests call them the same way and use the same `expect`, `save` and lifecycle blocks; each type adds a few keys and rejects keys it does not take (V2213, or V2302 for an unknown type). Every block on this page is checked with `vc check` in Vibranium's own test suite.

```yaml title="vibranium.config.yaml"
syntaxVersion: 2
project: shop
vars:
  accountsUrl: http://localhost:7422
  ordersUrl: http://localhost:50051   # your gRPC server
  baseUrl: http://localhost:7421      # `vc demo`: JSON-RPC at /rpc, SSE at /events, a WebSocket at /ws
profiles:
  - id: dev
    default: true
```

## GraphQL

```yaml title="services/accounts/accounts.api.yaml"
type: graphql
baseUrl: ${var.accountsUrl}
graphql:
  path: /graphql                   # the default; every api POSTs here
apis:
  - id: getUser
    name: Get a user
    vars:
      userId: "1"
    graphql:
      document: |
        query GetUser($id: ID!) {
          user(id: $id) { id name }
        }
      variables:
        id: ${var.userId}
    expect:
      errors: []                 # no GraphQL errors
      body:
        match:
          data.user.id: ${var.userId}

  - id: getSecretNote
    name: Read a user's secret note
    graphql:
      document: 'query Note($id: ID!) { user(id: $id) { secretNote } }'
      variables:
        id: ${var.userId}
```

```yaml title="services/accounts/users.test.yaml"
name: Accounts
tests:
  - id: getsSecondUser
    name: Gets the second user
    call: accounts#getUser
    vars:                          # change the operation through vars, not a new body
      userId: "2"

  - id: hidesSecretNote
    name: Hides another user's secret note
    call: accounts#getSecretNote
    vars:
      userId: "2"
    expect:
      status: 200
      errors:                      # each entry pairs with one error, in any order
        - code: FORBIDDEN          # read from extensions.code
          path: user.secretNote    # dotted
          message: {$contains: not allowed}
      body:
        match:
          data.user.secretNote: null
```

- An api's `graphql:` block holds `document` (text, or `{$file: getUser.graphql}` next to the api file; literal, no `${}`), `variables` (templates go here) and `operationName`. `body: {query, …}` is the old form (V1019). There is no `method` and no `body` (V2213): the request is always a POST to `graphql.path` (an api's own `path` overrides it). A test changes the operation through `vars`.
- `graphql.schema: {$file: schema.graphql}` (file level) lets `vc check` check each document and its literal variables against the schema (V2314, V2315). Name every operation (V4010). A `body.match` path the document does not select can never pass (V3209, a warning).
- `vc import graphql <schema-url-or-file> --id <fileId>` drafts the api file from SDL or an introspection JSON: one named operation per `Query` and `Mutation` root field, a var per required argument, the schema copied beside it. No tests are written.
- `expect.errors`: `[]` (none), `{$empty: false}` (at least one), a list of expected errors (`message`, `path` dotted, `code` from `extensions.code`, `extensions`; each pairs with one error, in any order), or a matcher over the whole list such as `{$some: {code: TIMEOUT}}` or `{$length: 2}`. `none` and `any` are the old words (V1019). Unwritten, a response with `errors` fails (V5123), so write `errors: []` only to be explicit; a test's `errors` replaces the api's.

## JSON-RPC

```yaml title="services/rpc/rpc.api.yaml"
type: jsonrpc
baseUrl: ${var.baseUrl}
jsonrpc:
  path: /rpc                       # every api POSTs here
apis:
  - id: getUser
    name: Get a user
    vars:
      userId: "1"
    jsonrpc:
      method: users.get            # literal, no `${}`
      params:
        id: ${var.userId}
```

```yaml title="services/rpc/users.test.yaml"
name: Users over JSON-RPC
tests:
  - id: getsSecondUser
    name: Gets the second user
    call: rpc#getUser
    vars:
      userId: "2"
    expect:
      body:
        match:
          result.id: "2"           # body.match reads `result`

  - id: reportsMissingUser
    name: Reports a missing user
    call: rpc#getUser
    vars:
      userId: "0"
    expect:
      error:                       # matched as body.match matches a body
        code: -32001
        message: {$contains: user}
```

- An api's `jsonrpc:` block holds `method` (text, required, never a template) and `params` (a map or a list; templates go here). vc writes `jsonrpc: "2.0"` and a run-unique `id`, and always sends a POST to `jsonrpc.path` (an api's own `path` overrides it). There is no `method` or `body` on the api, and no `body` on a test that calls it (V2213): change the call through `vars`.
- An answer with an `error` fails the call (V5139), since JSON-RPC errors come back as `200`. Write `expect.error` when the error is the point; then an answer with a `result` fails. An error answer runs no `save` and registers no `cleanup`.
- Batches and notifications are not `jsonrpc` apis: write them as plain `http` with a `body`. tRPC is plain `http` too (`GET /trpc/<procedure>?input=…`, `POST` for a mutation).

## Server-sent events (SSE)

```yaml title="services/ticker/ticker.api.yaml"
type: sse
baseUrl: ${var.baseUrl}
apis:
  - id: ticks
    name: Stream ticks
    path: /events
    query:
      count: '4'
    sse:
      reconnect: true              # reconnect with Last-Event-ID when the stream drops
```

```yaml title="services/ticker/stream.test.yaml"
name: Ticker stream
tests:
  - id: streamsFourTicks
    name: Streams four ticks, in order
    call: ticker#ticks
    exchange:
      - receive: {id: '1', data: {equals: 1}}
      - receive: {id: '4', data: {equals: 4}}
    expect:
      status: 200
      messages: {$length: 4}
    save:
      lastTickId: ${response.exchange[1].id}
```

- `exchange` lists what to wait for, in order. Each `receive` waits for the next event its check matches (`id`, `event`, `data`, with matchers) and skips the ones that do not, so heartbeats are harmless. With no `receive`, the call reads until the server closes the stream.
- `expect.messages` checks the whole list of events received. `${response.exchange[i]}` reads the event that matched the i-th entry.

## WebSocket

```yaml title="services/chat/chat.api.yaml"
type: websocket
baseUrl: ${var.baseUrl}
apis:
  - id: room
    name: Join the chat room
    path: /ws
    timeout: 5s
```

```yaml title="services/chat/room.test.yaml"
name: Chat room
tests:
  - id: joinsAndSaysHello
    name: Joins, says hello and leaves
    call: chat#room
    exchange:
      - send: {type: join}
      - receive: {data: {match: {type: joined}}}
      - send: {type: say, text: hello}
      - receive:
          - {data: {match: {type: message, text: hello}}}
          - {data: {match: {type: seen}}}
      - send: bye
      - receive: {type: close, code: 1000, reason: bye}
    expect:
      status: 101
      messages: {$length: 4}
    save:
      memberId: ${response.exchange[1].data.memberId}
```

- `send` takes JSON (sent as text) or a string, and only on a `websocket` api. `receive` takes one check, or a list (a group) whose entries each pair with their own message, in any order. `{type: close, code, reason}` waits for the close frame.
- `expect.status` is `101` for a successful upgrade. `messages` checks every message received.
- A `receive` still unmet when the stream ends or the `timeout` passes fails the call with V5130, showing the messages received since the last match. A failed upgrade or a non-stream answer is V5131.

## gRPC

A `grpc` api calls one rpc of a service. The file names the service and where its descriptors come from; each api names its rpc. The request `body` and the reply are proto3 JSON (`int64` as text, enums by name). The `.proto` goes under a `grpc.protoRoots` folder of the config (default `[proto]`).

```protobuf title="proto/shop/v1/orders.proto"
syntax = "proto3";
package shop.v1;

service Orders {
  rpc GetOrder(GetOrderRequest) returns (Order);
  rpc WatchOrder(GetOrderRequest) returns (stream Order);
}

message GetOrderRequest { string order_id = 1; }

message Order {
  string id = 1;
  string status = 2;
}
```

```yaml title="services/orders/orders.api.yaml"
type: grpc
baseUrl: ${var.ordersUrl}
grpc:
  service: shop.v1.Orders
  proto: shop/v1/orders.proto        # or `reflection: true` to ask the server (exactly one)
apis:
  - id: getOrder
    name: Get an order
    grpc: {rpc: GetOrder}
    vars:
      orderId: o-1
    headers:                         # sent as metadata
      x-tenant: acme
    body:
      orderId: ${var.orderId}        # JSON name or proto name (`order_id`)
    expect:
      status: OK                     # the default; a code by name or number
      body:
        match:
          status: PLACED

  - id: watchOrder
    name: Watch an order
    grpc: {rpc: WatchOrder}          # returns (stream Order)
    body:
      orderId: o-1
    exchange:                        # a streaming rpc needs one; a unary rpc takes none
      - receive: {data: {match: {status: SHIPPED}}}
```

```yaml title="services/orders/lookup.test.yaml"
name: Orders
tests:
  - id: getsOrder
    name: Gets an order
    call: orders#getOrder

  - id: reportsMissingOrder
    name: Reports a missing order as NOT_FOUND
    call: orders#getOrder
    vars:
      orderId: missing
    expect:
      replace: true
      status: NOT_FOUND
      statusMessage: {$contains: not found}
      trailers:
        x-request-id: {$exists: true}

  - id: watchesShipment
    name: Sees the order shipped
    call: orders#watchOrder
    expect:
      messages: {$length: {$gte: 1}}
```

- A `grpc` api takes only `id`, `name`, `type`, `grpc`, `vars`, `headers`, `body`, `auth`, `timeout`, `exchange`, `expect`, `save`, `saveOn`, `cleanup`, hooks and `deprecated`. `method`, `path` and `query` are V2213. The call always posts to `/<service>/<rpc>`; an `http(s)` `baseUrl` goes over HTTP/2.
- A file with `grpc` apis needs `grpc.service` and exactly one of `grpc.proto` and `grpc.reflection: true` (V1005, V2201). `rpc:` beside `grpc` keys is the old spelling (V1019): write `grpc: {rpc: GetOrder}`.
- `response.status` is the code name (`OK`, `NOT_FOUND`), `response.statusMessage` the `grpc-message`, `response.trailers` the trailing metadata, `response.body` the reply. `expect.status` and `saveOn` take a name or number and default to `OK`; an HTTP status on a `grpc` api, or a code name on another type, is V2303. `statusMessage` and `trailers.<name>` take matchers.
- With a `.proto`, `vc check` checks the service and rpc (V2319), the `body` fields and values (V2320) and that streaming rpcs have an `exchange` (V2321). With `reflection: true` those checks wait for the run (V5135), and a server without reflection is V5136.
- Streams: each `receive` matches the next message as `{data: …}` (or `{error: …}` for a frame that does not decode). A client or bidi stream lists its `send` items first. `response.body` is null; `messages`, `status`, `statusMessage` and `trailers` cover the whole stream.
- `vc import grpc shop/v1/orders.proto --id orders` (or `grpc://host:50051`, which asks by reflection) drafts the api file: one api per rpc with a zero-value `body`, and an `exchange` stub for a streaming rpc. Fill them in. `vc demo start` serves `demo.v1.GreeterService` with reflection on :7421.
- Agents policy: a gRPC call is a `change` unless the api sets `effect:`.
