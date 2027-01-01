package vc

// ToolResult answers every call of a tool with the same result: a value, a template over
// ToolValue, or a FileValue.
func ToolResult(value Valueish) Object { return Obj("result", value) }

// ToolResults answers one call per result, in order; the last repeats.
func ToolResults(values ...Valueish) Object {
	if len(values) == 0 {
		return Object{err: misuse("ToolResults needs at least one result")}
	}
	return Obj("results", values)
}

// ToolCallOptions are a tool call's vars and the result rendered over its response.
type ToolCallOptions struct {
	Vars   Valueish
	Result Valueish
}

// ToolCall answers a tool with a project api run with `tool` bound:
// ToolCall("orders#cancel", ToolCallOptions{Vars: Obj("orderId", ToolValue("args.orderId"))}).
// The api's change or delete is sent only where the profile's agents.call allows it (D1375).
func ToolCall(api string, opts ...ToolCallOptions) Object {
	var o ToolCallOptions
	if len(opts) > 0 {
		o = opts[0]
	}
	return Obj("call", api, "vars", orUnset(o.Vars), "result", orUnset(o.Result))
}

// ToolError tells the model the tool failed, with this text.
func ToolError(text string) Object { return Obj("error", text) }

// SimUserOptions are a simulated user's most messages and the text that ends the conversation.
type SimUserOptions struct {
	Turns int
	Stop  string
}

// SimUser is `loop.user` (D1371): a model api playing the user from scenario:
// SimUser("users#customer", "You want a refund.", SimUserOptions{Turns: 6}).
func SimUser(api string, scenario Valueish, opts ...SimUserOptions) Object {
	var o SimUserOptions
	if len(opts) > 0 {
		o = opts[0]
	}
	return Obj("api", api, "scenario", scenario, "turns", optional(o.Turns), "stop", optional(o.Stop))
}
