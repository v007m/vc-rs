package vc

// APIFileBuilder is a *.api.yaml file.
type APIFileBuilder struct {
	varsFile[APIFileBuilder]
}

func apiFileOf(n node) APIFileBuilder {
	return APIFileBuilder{varsFile[APIFileBuilder]{fileKeys[APIFileBuilder]{base: base[APIFileBuilder]{n: n, make: apiFileOf}, kind: APIKind}}}
}

// APIFile is an api file, named name unless it is empty.
func APIFile(name string) APIFileBuilder { return apiFileOf(startFile(name)) }

// Build is the file's tree with the call site of each node, or the first *BuildError.
func (f APIFileBuilder) Build() (BuiltFile, error) { return build(f, newCallbackRegistry()) }

// Type is every api's protocol, unless it writes its own.
func (f APIFileBuilder) Type(t APIType) APIFileBuilder { return f.set("type", string(t), replaceIt) }

// BaseURL is prefixed to every api's path, without a trailing `/`.
func (f APIFileBuilder) BaseURL(url string) APIFileBuilder { return f.set("baseUrl", url, replaceIt) }

// Auth is the file's auth: a name, or written out as a map.
func (f APIFileBuilder) Auth(auth Valueish) APIFileBuilder { return f.set("auth", auth, replaceIt) }

// Headers merges headers into the earlier ones.
func (f APIFileBuilder) Headers(headers Valueish) APIFileBuilder {
	return f.set("headers", headers, mergeIt)
}

// OpenAPISource is the operations `vc sync` keeps and the headers it fetches the spec with;
// empty fields are left out.
type OpenAPISource struct {
	Include    []string
	Operations []string
	Headers    Valueish
}

// OpenAPI is the OpenAPI spec this file syncs from.
func (f APIFileBuilder) OpenAPI(source string, opts ...OpenAPISource) APIFileBuilder {
	var o OpenAPISource
	if len(opts) > 0 {
		o = opts[0]
	}
	value := Obj("openapi", source, "include", optionalList(o.Include), "operations", optionalList(o.Operations), "headers", orUnset(o.Headers))
	return f.set("source", value, replaceIt)
}

// GraphQLEndpoint is a graphql file's endpoint path and schema file; empty fields are left out.
type GraphQLEndpoint struct {
	Path   string
	Schema Valueish
}

// GraphQL is a graphql file's endpoint.
func (f APIFileBuilder) GraphQL(e GraphQLEndpoint) APIFileBuilder {
	return f.set("graphql", Obj("path", optional(e.Path), "schema", orUnset(e.Schema)), replaceIt)
}

// JSONRPC is a jsonrpc file's endpoint path, `/` when empty.
func (f APIFileBuilder) JSONRPC(path string) APIFileBuilder {
	return f.set("jsonrpc", Obj("path", optional(path)), replaceIt)
}

// GRPCService is a grpc file's service, from a .proto file or server reflection.
type GRPCService struct {
	Service    string
	Proto      string
	Reflection bool
}

// GRPC is a grpc file's service; one with neither Proto nor Reflection is a *BuildError.
func (f APIFileBuilder) GRPC(s GRPCService) APIFileBuilder {
	if s.Proto == "" && !s.Reflection {
		return f.set("grpc", invalid{misuse("GRPC needs Proto or Reflection")}, replaceIt)
	}
	return f.set("grpc", Obj("service", s.Service, "proto", optional(s.Proto), "reflection", optional(s.Reflection)), replaceIt)
}

// SSE is an sse file's stream options: SSE() or SSE(false) to turn reconnect off.
func (f APIFileBuilder) SSE(reconnect ...bool) APIFileBuilder {
	return f.set("sse", sseValue(reconnect), replaceIt)
}

// Tools merges how a looped call of any api in the file answers the model's tools.
func (f APIFileBuilder) Tools(tools Valueish) APIFileBuilder { return f.set("tools", tools, mergeIt) }

// AI is how every http and sse api reads a model's answer, unless it writes its own.
func (f APIFileBuilder) AI(block AIBlock) APIFileBuilder {
	return f.set("ai", block.value(), replaceIt)
}

// BeforeRequest adds request hooks for every api; later calls add more.
func (f APIFileBuilder) BeforeRequest(refs ...FuncRef) APIFileBuilder {
	return f.set("beforeRequest", listOf(refs), appendIt)
}

// AfterResponse adds response hooks for every api; later calls add more.
func (f APIFileBuilder) AfterResponse(refs ...FuncRef) APIFileBuilder {
	return f.set("afterResponse", listOf(refs), appendIt)
}

// APIs adds the file's apis; later calls add more.
func (f APIFileBuilder) APIs(apis ...APIBuilder) APIFileBuilder {
	return f.set("apis", listOf(apis), appendIt)
}

// optionalList is an empty list left out of the file.
func optionalList(items []string) any {
	if len(items) == 0 {
		return unset{}
	}
	return listOf(items)
}
