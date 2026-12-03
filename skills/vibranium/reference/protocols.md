# GraphQL, SSE and WebSocket (for agents)

An api file's `type` sets how its apis talk to the server: `http` (the default), `graphql`, `sse` or `websocket`. Tests call them the same way and use the same `expect`, `save` and lifecycle blocks; each type adds a few keys and rejects keys it does not take (V2213, or V2302 for an unknown type). Every block on this page is checked with `vc check` in Vibranium's own test suite.

```yaml title="vibranium.config.yaml"
syntaxVersion: 2
project: shop
vars:
  accountsUrl: http://localhost:7422
  baseUrl: http://localhost:7421      # `vc demo`: SSE at /events, a WebSocket at /ws
profiles:
  - id: local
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

- The body is `query` (text, or `{$file: getUser.graphql}` next to the api file), `variables` and `operationName`. There is no `method`; the request is always a POST to `graphql.path` (an api's own `path` overrides it).
- `graphql.schema: {$file: schema.graphql}` lets `vc check` check each query against the schema.
- `expect.errors`: `none`, `any`, a list of expected errors (`message`, `path`, `code`, `extensions`), or a matcher over the whole list such as `{$some: {code: TIMEOUT}}` or `{$length: 2}`. A `200` with errors passes unless `errors` says otherwise, so state it.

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
      - send: {$type: join}
      - receive: {data: {match: {$type: joined}}}
      - send: {$type: say, text: hello}
      - receive:
          - {data: {match: {$type: message, text: hello}}}
          - {data: {match: {$type: seen}}}
      - send: bye
      - receive: {$type: close, code: 1000, reason: bye}
    expect:
      status: 101
      messages: {$length: 4}
    save:
      memberId: ${response.exchange[1].data.memberId}
```

- `send` takes JSON (sent as text) or a string, and only on a `websocket` api. `receive` takes one check, or a list (a group) whose entries each pair with their own message, in any order. `{$type: close, code, reason}` waits for the close frame.
- `expect.status` is `101` for a successful upgrade. `messages` checks every message received.
- A `receive` still unmet when the stream ends or the `timeout` passes fails the call with V5130, showing the messages received since the last match. A failed upgrade or a non-stream answer is V5131.
