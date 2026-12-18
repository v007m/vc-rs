# Evaluating tool use, agents, multi-turn conversations, MCP and RAG grounding: survey for a vc scorer model

## 1. Tool calling (BFCL)

### Takeaway
BFCL checks a tool call deterministically. It parses the call into an AST and compares it to a "possible answer" that maps each function name to its parameters, with a list of accepted values per parameter. Multi-turn tests in v3/v4 also compare the backend state after each turn and require a minimal sequence of calls to be present.

### Cited Findings
- **Categories:** simple, multiple, parallel, parallel-multiple and relevance detection. Relevance detection means the model should make no call when no function fits. There are also Java, JavaScript and REST sets. — [BFCL blog](https://gorilla.cs.berkeley.edu/blogs/8_berkeley_function_calling_leaderboard.html)
- **AST rules:**
  - The function name must match.
  - Every required parameter must be present. A parameter missing from the function doc counts as a hallucination.
  - Booleans must match exactly. Python accepts an int for a float; Java and JavaScript do not.
  - Lists are order-sensitive unless permutations are allowed. Dict key order is ignored.
  - Strings are compared case-insensitively, ignoring whitespace and some punctuation, and listed aliases are accepted.
  - An optional parameter may be omitted only if the possible answer includes `""`.
  - — [BFCL blog](https://gorilla.cs.berkeley.edu/blogs/8_berkeley_function_calling_leaderboard.html)
- **Expected-call format:** `{"calculate_triangle_area": {"base": [10], "height": [5], "unit": ["units","unit"]}}`. Each parameter maps to a list of acceptable values. — [BFCL blog](https://gorilla.cs.berkeley.edu/blogs/8_berkeley_function_calling_leaderboard.html)
- **Parallel and multiple calls:** each produced call is matched to a possible answer in any order, and the score is all-or-nothing. — [BFCL blog](https://gorilla.cs.berkeley.edu/blogs/8_berkeley_function_calling_leaderboard.html)
- **Executable checks:**
  - Exact match, a "real-time" numeric match within 20%, or a structural match (types, list lengths, dict keys).
  - For REST calls: the call runs successfully, the response type matches, and the JSON keys agree with the ground truth.
  - — [BFCL blog](https://gorilla.cs.berkeley.edu/blogs/8_berkeley_function_calling_leaderboard.html)
- **v3 multi-turn grading.** Two checks run at the end of every turn, and an entry passes only if both pass in every turn.
  - **State-based:** the backend state is compared with the ground-truth state, excluding `_private` attributes. Any path that reaches that state passes.
  - **Response-based:** the model's calls must contain the ground truth's "minimal viable execution path" as a subset. This covers read-only calls, which the state check cannot see.
  - **Step limit:** more than 20 steps in one turn force-terminates the turn and fails the entry.
  - **Categories:** base, missing parameters (the model should ask for clarification), missing functions, long-context and composite.
  - — [BFCL v3 blog](https://gorilla.cs.berkeley.edu/blogs/13_bfcl_v3_multi_turn.html)
- **v4 additions:**
  - 100 human-written multi-hop web-search questions — [v4 web search](https://gorilla.cs.berkeley.edu/blogs/15_bfcl_v4_web_search.html)
  - Memory tests on three backends: key-value store, vector store and recursive summarisation — [v4 memory](https://gorilla.cs.berkeley.edu/blogs/16_bfcl_v4_memory.html)
  - Format-sensitivity tests, where the output should not change with the prompt's format — [v4 prompt variation](https://gorilla.cs.berkeley.edu/blogs/17_bfcl_v4_prompt_variation.html)

### Inferences
- The "parameter → list of accepted values" form fits YAML in vc well. Irrelevance is simply an expectation of zero tool calls.

### Gaps
- The v4 score weighting (multi-turn 30%, agentic 40%) comes only from a third-party guide and was not verified.

## 2. Agent trajectories and outcomes

### Takeaway
There are two families of evaluation:
1. **Trajectory matching:** exact, in-order, any-order, subset/superset, precision and recall over tool calls, with an adjustable rule for how strictly arguments must match.
2. **Outcome/state checks:** compare the final database or environment state, run tests or check exact answers.

Outcome checks are treated as authoritative. Reference trajectories are treated as only one acceptable path.

### Cited Findings
- **LangChain AgentEvals:**
  - `trajectory_match_mode` is strict, unordered, subset or superset.
  - `tool_args_match_mode` is exact (default), ignore, subset or superset.
  - Per-tool overrides can be `"exact"`, `"ignore"`, a list of fields that must match, or a custom comparator. Overrides win over the mode.
  - Input is OpenAI-style messages with `tool_calls[].function.{name, arguments}`.
  - There is also an LLM-judge trajectory evaluator that works with or without a reference, and graph-trajectory matching for LangGraph.
  - — [agentevals](https://github.com/langchain-ai/agentevals)
- **Vertex AI trajectory metrics:**
  - `trajectory_exact_match`, `trajectory_in_order_match` (extra calls allowed), `trajectory_any_order_match`, `trajectory_precision`, `trajectory_recall` and `trajectory_single_tool_use`.
  - Inputs are `predicted_trajectory` and `reference_trajectory`, each a list of `{tool_name, tool_input}`.
  - Final-response evaluation is scored separately, along with `latency_in_seconds` and `failure`.
  - — [Vertex agent eval](https://docs.cloud.google.com/vertex-ai/generative-ai/docs/models/evaluation-agents)
- **DeepEval Tool Correctness:**
  - Inputs are `tools_called` and `expected_tools`, as `ToolCall{name, input_parameters, output}`. By default only names are compared; `evaluation_params` can add INPUT_PARAMETERS and OUTPUT.
  - Options are `should_consider_ordering` and `should_exact_match`.
  - Score = correctly used tools ÷ total tools called.
  - An optional LLM check against `available_tools` judges tool selection, and the final score is the minimum of the two.
  - — [DeepEval tool correctness](https://deepeval.com/docs/metrics-tool-correctness)
  - DeepEval's trajectory metrics are Task Completion, Step Efficiency, Plan Adherence and Plan Quality. Its component metrics are Tool Correctness and Argument Correctness. — [DeepEval metrics](https://deepeval.com/docs/metrics-introduction)
- **Ragas agent metrics:** Tool Call Accuracy, Tool Call F1, Agent Goal Accuracy and Topic Adherence. — [Ragas metrics](https://docs.ragas.io/en/stable/concepts/metrics/available_metrics/)
- **Azure Foundry agent evaluators:**
  - Task Adherence, Task Completion, Intent Resolution, Task Navigation Efficiency (the step sequence compared with an optimal path), Tool Call Accuracy, Tool Selection, Tool Input Accuracy, Tool Output Utilization and Tool Call Success.
  - They can run at `turn` or `conversation` level; conversation level needs `messages` format.
  - — [Azure built-in evaluators](https://learn.microsoft.com/azure/foundry/concepts/built-in-evaluators)
- **tau-bench:**
  - An LLM plays the user. Success means the final database state equals an annotated goal state.
  - It introduced **pass^k**, reliability over k trials. GPT-4o solved fewer than 50% of tasks, and its retail pass^8 was below 25%.
  - — [tau-bench paper](https://arxiv.org/abs/2406.12045)
- **tau2-bench:**
  - Reward is the product of the components listed in `reward_basis`; the default is `[DB, COMMUNICATE]`.
  - **DB:** a hash of the agent's end-state DB is compared with the state produced by replaying the gold `actions` on a fresh environment. Any trajectory that reaches an equivalent state passes.
  - **`communicate_info`:** facts the agent must tell the user, checked by a semantic LLM judge or by substring match.
  - `env_assertions` and `nl_assertions` (an LLM judge, experimental) count only when listed in the basis.
  - Action matching against the reference is diagnostic unless `ACTION` is in the basis.
  - — [tau2 evaluation.md](https://github.com/sierra-research/tau2-bench/blob/main/docs/evaluation.md)
  - Domains are airline, retail and telecom, among others. The user simulator gets a persona block. — [tau2-bench repo](https://github.com/sierra-research/tau2-bench)
- **Other benchmarks:**
  - GAIA has 466 questions; humans scored 92% against 15% for GPT-4 with plugins. — [GAIA](https://arxiv.org/abs/2311.12983)
  - WebArena grades functional correctness. The best GPT-4 agent reached 14.41% against 78.24% for humans. — [WebArena](https://arxiv.org/abs/2307.13854)
  - SWE-bench applies the patch in Docker; an instance is "resolved" when the required tests pass. — [SWE-bench eval guide](https://www.swebench.com/SWE-bench/guides/evaluation/)
  - OSWorld-Verified has annotators confirm that each task's automated evaluation function is accurate. Output-only grading is open to reward hacking. — [arXiv 2604.06132](https://arxiv.org/html/2604.06132v3)

### Inferences
- **Budgets:** Vertex reports latency and BFCL caps steps at 20 per turn. Step and cost budgets are therefore ordinary numeric thresholds, not a separate scorer.

### Gaps
- The exact pass^k formula was not on the abstract page fetched. It is commonly given as the mean of C(c,k)/C(n,k) over tasks, but this is unverified here.
- AgentBench was not researched.
- GAIA's quasi-exact-match normaliser, SWE-bench's FAIL_TO_PASS/PASS_TO_PASS lists, and WebArena's and OSWorld's per-task evaluator scripts are not confirmed from primary pages.

## 3. Multi-turn conversations

### Takeaway
A conversation test case is a list of turns, each with a role and content, plus optional per-turn retrieval context and tool calls, a scenario, an expected outcome and the chatbot's role. Simulators generate the user turns from the scenario and a persona.

### Cited Findings
- **DeepEval `ConversationalTestCase`:**
  - Fields: `turns`, `scenario`, `expected_outcome`, `expected_tools`, `context`, `chatbot_role` (used by Role Adherence), and `expectations` (must/must_not conditions).
  - A `Turn` has `role`, `content`, and optionally `retrieval_context` and `tools_called` on assistant turns.
  - The conversation simulator generates turns from a golden's scenario and user persona.
  - — [DeepEval multi-turn](https://deepeval.com/docs/evaluation-multiturn-test-cases)
- **DeepEval conversational metrics:** Knowledge Retention, Role Adherence, Conversation Completeness, Conversation Relevancy and Turn Relevancy. — [DeepEval metrics](https://deepeval.com/docs/metrics-introduction)
  - Knowledge Retention = assistant turns without knowledge attrition ÷ total assistant turns, scored by an LLM judge. — [Knowledge retention](https://deepeval.com/docs/metrics-knowledge-retention)
- **Azure:** Customer Satisfaction is a conversation-level evaluator scored on six dimensions. A Rubric evaluator scores a whole conversation against weighted criteria and normalises the result to 0–1. — [Azure evaluators](https://learn.microsoft.com/azure/foundry/concepts/built-in-evaluators)
- tau-bench and tau2-bench simulate the user with an LLM, as covered in section 2.

### Gaps
- DeepEval's MCP-specific turn fields (`mcp_tools_called` and similar) and its MCP metrics were not confirmed on the pages fetched.

## 4. MCP

### Takeaway
MCP servers themselves are tested at the protocol level (MCP Inspector; `tools/list`, `tools/call`). Agents that use MCP are benchmarked against live servers, and the benchmarks differ on whether they grade by execution or by LLM judge. The main attack surface is tool descriptions, which can carry hidden instructions ("tool poisoning").

### Cited Findings
- **MCP Inspector:** the reference tool. It offers a web client, a CLI (scriptable, for CI, with JSON output; for example `--method tools/call --tool-name get_weather --tool-arg city=Boston`) and a TUI. It supports load testing with CI thresholds and the 2026-07-28 protocol era. — [MCP Inspector](https://modelcontextprotocol.io/docs/tools/inspector)
- **MCP-Bench** (ICLR 2026): 28 live MCP servers and 250 tools, scored on tool-level schema use plus trajectory-level planning and completion, across 20 LLMs. — [MCP-Bench](https://arxiv.org/pdf/2508.20453)
- **MCP-Universe:** 6 domains and 11 servers, with **execution-based** evaluators rather than an LLM judge. GPT-5 reached 44.16%. Its authors criticise MCPEval for relying on an LLM judge. — [MCP-Universe](https://arxiv.org/abs/2508.14704)
- **Tool poisoning:**
  - Scanners such as mcpscan and Snyk MCP-Scan look for injection phrasing and invisible Unicode in tool descriptions — [mcpscan](https://pypi.org/project/mcpscan-cli/); [Snyk](https://labs.snyk.io/resources/detect-tool-poisoning-mcp-server-security/)
  - Hash-pinning of tool definitions catches "rug pulls", where a definition changes after approval — [aiguard](https://docs.rs/aiguard-scanner-mcp)
  - A study of 7 clients against 4 attack types finds poisoning the most common client-side vulnerability — [arXiv 2603.22489](https://arxiv.org/html/2603.22489v1)
  - Static scans miss descriptions that are loaded dynamically — [dev.to](https://dev.to/coppersundev/mcp-tool-poisoning-what-static-scanners-miss-2idg)

### Gaps
- MCPEval's design comes only second-hand, from the two papers above.
- The MCP spec's own security guidance (for example, treating tool annotations as untrusted) was not fetched.
- The scanner sources are vendor or blog pages, and their accuracy was not checked.

## 5. RAG and grounding

### Takeaway
Most RAG metrics follow the same pattern: split the answer into claims, then check each claim against the retrieved contexts (faithfulness/groundedness) or against a reference answer (correctness, noise sensitivity). Retrieval metrics compare the retrieved contexts with the question and the reference.

### Cited Findings
- **Ragas:**
  - Faithfulness = supported claims ÷ total claims. Inputs: `user_input`, `response`, `retrieved_contexts`.
  - A variant replaces the LLM verifier with Vectara **HHEM-2.1-Open**, a small open-source T5 classifier.
  - — [Ragas faithfulness](https://docs.ragas.io/en/stable/concepts/metrics/available_metrics/faithfulness/)
  - Noise Sensitivity = incorrect claims ÷ total claims (lower is better), with relevant and irrelevant modes. Inputs: `user_input`, `reference`, `response`, `retrieved_contexts`. — [Ragas noise sensitivity](https://docs.ragas.io/en/stable/concepts/metrics/available_metrics/noise_sensitivity/)
  - Other Ragas metrics: Context Precision, Context Recall, Context Entities Recall, Response Relevancy, Factual Correctness, Exact Match, String Presence, BLEU/ROUGE/chrF, and the NVIDIA metrics Answer Accuracy, Context Relevance and Response Groundedness. — [Ragas metrics](https://docs.ragas.io/en/stable/concepts/metrics/available_metrics/)
- **TruLens RAG triad:**
  - Context relevance: query and each retrieved chunk.
  - Groundedness: response and context, checked claim by claim.
  - Answer relevance: query and response.
  - No reference answer is needed.
  - — [TruLens](https://www.trulens.org/getting_started/core_concepts/rag_triad/)
- **Ragas compared with the triad:** Ragas context recall and noise sensitivity need a `reference`, so they cannot run without one. The triad runs without a reference. This contrast is drawn from the two sources above.
- **DeepEval:** the retriever is scored with Contextual Relevancy, Precision and Recall; the generator with Answer Relevancy and Faithfulness, which uses `retrieval_context`. — [DeepEval metrics](https://deepeval.com/docs/metrics-introduction)
- **Azure:**
  - Groundedness: an LLM judge scoring 1–5, default pass at 3. Inputs: response and context, with query optional.
  - Groundedness Pro: pass/fail from the Content Safety service, with no model deployment. Inputs: query, response, context.
  - Also Retrieval, Document Retrieval (needs ground truth), Relevance and Response Completeness.
  - — [Azure RAG evaluators](https://learn.microsoft.com/azure/foundry/concepts/evaluation-evaluators/rag-evaluators); [GroundednessPro SDK](https://learn.microsoft.com/en-us/python/api/azure-ai-evaluation/azure.ai.evaluation.groundednessproevaluator?view=azure-python)
- **Vertex check-grounding API:**
  - A 0–1 support score for an answer against the supplied facts.
  - Citations are filtered by a threshold (default 0.6). Per-claim scores are optional.
  - Experimental anti-citations give a contradiction score.
  - Latency is under 500 ms.
  - — [Vertex check grounding](https://docs.cloud.google.com/generative-ai-app-builder/docs/check-grounding)
- **Patronus Lynx:** an open hallucination detector (8B and 70B) that needs no reference answer, released with HaluBench (15k samples). It is reported to beat GPT-4o on HaluBench. — [Lynx paper](https://arxiv.org/abs/2407.08488v2); [Patronus docs](https://docs.patronus.ai/docs/hallucination-detection)

### Gaps
- No dedicated citation-accuracy benchmark was found; Vertex citations are the closest.
- The formulas and input pages for Ragas context precision and recall were not fetched.

---

## Implications for vc

**What a test must extract from an HTTP response** (via JSON paths declared on the api or test):
1. **`toolCalls`**: an ordered list of `{name, args}`. Optionally each call also carries `output`, `error` and `turn`. This is enough for every trajectory and AST scorer.
2. **`answer`**: the final text.
3. **`contexts`**: the list of retrieved chunk texts, optionally with IDs or sources for citation checks.
4. **`citations`**: optional, as answer span → context ID.
5. **State**: not taken from the response. It is read by follow-up api calls (a DB or env endpoint), the way tau2's DB hash and BFCL's state check work. vc's existing chained api steps and `expect` already cover this.
6. **Usage**: `steps`, `tokens`, `cost` and `latency`, for budget thresholds.
7. **Multi-turn data**: `turns[]` of `{role, content, toolCalls, contexts}`, built by running one instance per turn or by reading a transcript.

**Generic scorers to build in.** These are deterministic and need no model:
- **`toolCall` matcher** in the BFCL style:
  - name match; per-argument lists of accepted values; type strictness; case/whitespace normalisation for strings; optional-argument rules.
  - an argument mode of `exact | subset | superset | ignore`, with per-tool overrides.
  - "no call" for irrelevance.
- **`trajectory` matcher** with modes `exact | inOrder | anyOrder | subset | superset`, plus precision and recall scores and a `mustInclude`/`mustNotInclude` check for a single tool. This merges the Vertex and AgentEvals modes.
- **Budgets:** max steps, tokens, cost and latency.
- **Repeat-k aggregation:** pass@k and pass^k across repeated instances of the same dataset row.
- **String scorers:** exact or normalised match, contains (substring `communicate_info`), regex, BLEU/ROUGE, and numeric tolerance (BFCL's ±20% real-time match).
- **Retrieval set metrics** when expected context IDs are given: context precision and recall by ID, and citation-in-retrieved-set.

**Pluggable model-based scorers.** These should sit behind a registry entry, not be built in:
- Claim-level faithfulness and groundedness, answer relevancy, noise sensitivity
- Knowledge retention and role adherence
- Rubric/NL assertions
- External detectors: HHEM, Lynx, Azure GroundednessPro, Vertex check-grounding

They all share one input shape, `{question, answer, contexts, reference?, turns?}`, so a single "judge" interface with adapters covers them.

**MCP:**
- An MCP server under test is a JSON-RPC api (`tools/list`, `tools/call`). Expected results go in `expect`, and the tool schemas can be validated with JSON Schema.
- A built-in description lint is generic and cheap: hidden Unicode, injection phrasing, and a hash pin to catch definition drift.
