package vc

// APIType is an api's protocol.
type APIType string

// The api types.
const (
	HTTP      APIType = "http"
	GraphQL   APIType = "graphql"
	SSE       APIType = "sse"
	WebSocket APIType = "websocket"
	GRPC      APIType = "grpc"
	JSONRPC   APIType = "jsonrpc"
)

// AIFormat is how a model's answer is read.
type AIFormat string

// The built-in answer formats.
const (
	OpenAIChat       AIFormat = "openai-chat"
	OpenAIResponses  AIFormat = "openai-responses"
	Anthropic        AIFormat = "anthropic"
	Gemini           AIFormat = "gemini"
	CustomFormat     AIFormat = "custom"
	OpenAIEmbeddings AIFormat = "openai-embeddings"
)

// PluginFormat is a format a format plugin adds, by the name its manifest gives it (D1442).
// Any name passes here; `vc check` knows it once `vc plugin add` records the plugin (V2302
// before).
func PluginFormat(name string) AIFormat { return AIFormat(name) }

// AIBlock is an `ai` block: the answer's format, its price key, and a custom body's paths. Empty
// fields are left out.
type AIBlock struct {
	Format AIFormat
	Price  string
	Paths  Valueish
}

func (a AIBlock) value() Object {
	return Obj("format", optional(a.Format), "price", optional(a.Price), "paths", orUnset(a.Paths))
}

// FuncRef is a beforeRequest or afterResponse entry: a hook, or an inline Go function (D340).
type FuncRef struct {
	ref any
}

// Func makes a beforeRequest or afterResponse entry.
func Func[F Function](f F) FuncRef { return FuncRef{ref: hookRef(f)} }

func (f FuncRef) vcBuild(ctx buildCtx) (any, error) {
	return Obj("script", f.ref).vcBuild(ctx)
}

// APIBuilder is one api of a *.api.yaml file.
type APIBuilder struct {
	request[APIBuilder]
}

func apiOf(n node) APIBuilder {
	return APIBuilder{request[APIBuilder]{base[APIBuilder]{n: n, make: apiOf}}}
}

// API is an api with its camelCase ID and an optional name: API("create", "Create a user").Post("/users").
func API(id string, name ...string) APIBuilder {
	entries := []entry{{key: "id", value: id}}
	if len(name) > 0 {
		entries = append(entries, entry{key: "name", value: name[0]})
	}
	return apiOf(newNode(defaultLead, entries...))
}

// Type is the api's protocol, over the file's.
func (a APIBuilder) Type(t APIType) APIBuilder { return a.set("type", string(t), replaceIt) }

// Method is the HTTP method: "POST".
func (a APIBuilder) Method(method string) APIBuilder { return a.set("method", method, replaceIt) }

// Path is appended to the file's baseUrl: Path("/users/" + V("userId").String()).
func (a APIBuilder) Path(path string) APIBuilder { return a.set("path", path, replaceIt) }

// Get is a GET, the default: only the path is written, and a method set before is dropped.
func (a APIBuilder) Get(path string) APIBuilder {
	return apiOf(a.n.withAll(captureSite(), entry{key: "method", value: unset{}}, entry{key: "path", value: path}))
}

// Post is a POST to path.
func (a APIBuilder) Post(path string) APIBuilder { return a.Method("POST").Path(path) }

// Put is a PUT to path.
func (a APIBuilder) Put(path string) APIBuilder { return a.Method("PUT").Path(path) }

// Patch is a PATCH to path.
func (a APIBuilder) Patch(path string) APIBuilder { return a.Method("PATCH").Path(path) }

// Delete is a DELETE to path.
func (a APIBuilder) Delete(path string) APIBuilder { return a.Method("DELETE").Path(path) }

// HTTPRetry is transport retry for this api (`http.retry`): a count, or {max, on, methods, backoff}.
func (a APIBuilder) HTTPRetry(retry Valueish) APIBuilder {
	return a.set("http", Obj("retry", retry), mergeIt)
}

// SaveOn is the statuses on which save applies: a code, a list, or a Matcher.
func (a APIBuilder) SaveOn(status Valueish) APIBuilder { return a.set("saveOn", status, replaceIt) }

// Effect is what a call does: read, change or delete.
func (a APIBuilder) Effect(effect string) APIBuilder { return a.set("effect", effect, replaceIt) }

// Cleanup is how to undo a successful call: Cleanup("delete", Obj("userId", Body("$.id"))).
func (a APIBuilder) Cleanup(api string, vars ...Valueish) APIBuilder {
	var with any = unset{}
	if len(vars) > 0 {
		with = vars[0]
	}
	return a.set("cleanup", Obj("call", api, "vars", with), replaceIt)
}

// OperationID is the OpenAPI operation the api was synced from.
func (a APIBuilder) OperationID(id string) APIBuilder { return a.set("operationId", id, replaceIt) }

// BeforeRequest adds request hooks; later calls add more.
func (a APIBuilder) BeforeRequest(refs ...FuncRef) APIBuilder {
	return a.set("beforeRequest", listOf(refs), appendIt)
}

// AfterResponse adds response hooks; later calls add more.
func (a APIBuilder) AfterResponse(refs ...FuncRef) APIBuilder {
	return a.set("afterResponse", listOf(refs), appendIt)
}

// Deprecated marks the api deprecated.
func (a APIBuilder) Deprecated() APIBuilder { return a.set("deprecated", true, replaceIt) }

// GraphQLOperation is a graphql api's operation name and variables; empty fields are left out.
type GraphQLOperation struct {
	OperationName string
	Variables     Valueish
}

// GraphQL is a graphql api's document, text or a FileValue, with its operation.
func (a APIBuilder) GraphQL(document Valueish, op ...GraphQLOperation) APIBuilder {
	var o GraphQLOperation
	if len(op) > 0 {
		o = op[0]
	}
	value := Obj("document", document, "operationName", optional(o.OperationName), "variables", orUnset(o.Variables))
	return a.set("graphql", value, replaceIt)
}

// JSONRPC is a jsonrpc api's method, sent as written, and its params (a map or a list).
func (a APIBuilder) JSONRPC(method string, params ...Valueish) APIBuilder {
	var with any = unset{}
	if len(params) > 0 {
		with = params[0]
	}
	return a.set("jsonrpc", Obj("method", method, "params", with), replaceIt)
}

// GRPC is a grpc api's method on the file's service.
func (a APIBuilder) GRPC(rpc string) APIBuilder { return a.set("grpc", Obj("rpc", rpc), replaceIt) }

// SSE is the api's sse options over the file's: SSE() or SSE(false) to turn reconnect off.
func (a APIBuilder) SSE(reconnect ...bool) APIBuilder {
	return a.set("sse", sseValue(reconnect), replaceIt)
}

// AI is how a model's answer is read, key by key over the file's.
func (a APIBuilder) AI(block AIBlock) APIBuilder { return a.set("ai", block.value(), replaceIt) }

// NoAI reads no model answer: `ai: false`.
func (a APIBuilder) NoAI() APIBuilder { return a.set("ai", false, replaceIt) }

func sseValue(reconnect []bool) Object {
	if len(reconnect) == 0 {
		return Obj()
	}
	return Obj("reconnect", reconnect[0])
}
