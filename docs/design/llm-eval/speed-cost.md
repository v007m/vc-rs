# LLM endpoint evaluation: research notes for vc (as of Dec 2026)

## 1. Performance metrics and how tools measure them

### Takeaway
TTFT, inter-token latency (ITL), time per output token (TPOT), end-to-end latency (E2EL) and output tokens/s are standard across the benchmark tools. Every one of them except E2EL needs a client that records the arrival time of each streamed chunk, so a buffered HTTP response cannot produce them.

### Cited findings
- **vLLM `vllm bench serve`:**
  - TTFT is the time from sending a request to its first streamed output.
  - ITL is the gap between consecutive streamed outputs, pooled across requests.
  - TPOT = (E2EL − TTFT) / (output tokens − 1).
  - It reports mean, median and P99, chosen with `--percentile-metrics`, plus an `e2el_including_client_queue` metric.
  - Streaming is the default (`--no-stream` turns it off).
  - Datasets include ShareGPT, random, VisionArena, ShareGPT4V/4Video, ASR sets and BFCL tool-calling. — [vLLM docs](https://docs.vllm.ai/en/latest/benchmarking/cli/)
- **GuideLLM:**
  - Reports "full distributions for TTFT, ITL, and end-to-end behavior".
  - Load profiles: sweep, synchronous, concurrent, constant, poisson, throughput, users.
  - Targets OpenAI-compatible servers: `/v1/chat/completions`, `/v1/completions`, `/v1/embeddings`, `/v1/audio/transcriptions`.
  - Can generate synthetic images and videos for vision-model benchmarks. — [GuideLLM repo](https://github.com/vllm-project/guidellm)
- **LLMPerf:**
  - Archived (read-only) on 17 Dec 2025.
  - Counted tokens with `LlamaTokenizer` "regardless of which LLM API is being tested". — [LLMPerf](https://github.com/ray-project/llmperf)
- **Artificial Analysis:**
  - Output speed = output tokens (reasoning tokens included) ÷ time from request to final token. This window includes TTFT.
  - For reasoning models, TTFT is the first *reasoning* token. A separate "time to first answer token" includes the reasoning time.
  - Workloads use about 1K, 10K and 100K input tokens, plus a multi-turn agentic workload that excludes tool run time. All run under concurrent load.
  - Runs every 6 hours. Each run's value is the median of its samples; the published figure averages the run medians over the last 5 days.
  - Token counts come from what the provider reports, falling back to counting the response text. Version 3.0.0 replaced the earlier tiktoken-based count. — [AA methodology](https://artificialanalysis.ai/methodology/performance-benchmarking)
- **MLPerf Inference:**
  - The server scenario uses Poisson arrivals.
  - Llama 3.1-8B limits: TTFT ≤ 2 s and TPOT ≤ 100 ms (server); 0.5 s and 30 ms (interactive).
  - Llama 3.1-405B limits: P99 TTFT 6 s and P99 TPOT 175 ms. — [MLCommons](https://mlcommons.org/?p=3125), [MLCommons](https://mlcommons.org/?p=2670)
  - An HPCwire article gives 80 ms for the 8B limit, which conflicts with MLCommons. MLCommons is the more authoritative source. — [HPCwire](https://www.hpcwire.com/aiwire/2025/09/10/mlperf-inference-v5-1-results-land-with-new-benchmarks-and-record-participation/)

### Inferences
- Token counting differs between tools (provider-reported counts, a fixed tokenizer, or counting the text). vc should use the counts the provider reports, so its numbers are comparable with AA.
- For reasoning models, vc should keep "first token" and "first answer token" as separate measurements.

### Gaps
- I did not verify the exact LLMPerf metric names, or the details of goodput/SLO in vLLM.

## 2. Token counts and cost

### Takeaway
All three major providers return usage in the response body, with separate counts for cached and reasoning tokens. When streaming, usage arrives only at the end (OpenAI, and only if requested) or cumulatively (Anthropic `message_delta`). Cost is token counts multiplied by a per-token price table.

### Cited findings
- **OpenAI Chat Completions:**
  - `usage.prompt_tokens`, `completion_tokens` and `total_tokens`.
  - `prompt_tokens_details.cached_tokens` and `.cache_write_tokens`.
  - `completion_tokens_details.reasoning_tokens`.
  - `audio_tokens`, plus accepted and rejected prediction tokens. Rejected prediction tokens are still billed.
  - With `stream_options.include_usage: true`, one extra chunk arrives before `[DONE]`. It carries the full usage and an empty `choices` array; every other chunk has `usage: null`. If the stream is interrupted, the usage chunk may never arrive. — [OpenAI Chat ref](https://developers.openai.com/api/reference/resources/chat)
- **Anthropic Messages streaming:**
  - Event order: `message_start` (a Message with usage `input_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`), then content blocks (`content_block_start` / `content_block_delta` / `content_block_stop`), then `message_delta`, then `message_stop`. `ping` and `error` events (for example `overloaded_error`) can also appear.
  - "The token counts shown in the `usage` field of the `message_delta` event are *cumulative*."
  - Delta types: `text_delta`, `input_json_delta` (partial tool arguments), `thinking_delta`, `signature_delta`.
  - Usage can include `server_tool_use.web_search_requests`. — [Anthropic streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
- **Gemini `usageMetadata`:**
  - `promptTokenCount`, `cachedContentTokenCount`, `candidatesTokenCount`, `toolUsePromptTokenCount`, `thoughtsTokenCount`, `totalTokenCount`.
  - Per-modality breakdowns (`promptTokensDetails` and others) list TEXT, IMAGE, VIDEO, AUDIO and DOCUMENT counts. — [Gemini API ref](https://aistudio.google.com/api-reference/generate-content)
- **LiteLLM price table:**
  - `model_prices_and_context_window.json` maps each model to USD-per-token rates: `input_cost_per_token`, `output_cost_per_token`, `cache_read_input_token_cost`, `cache_creation_input_token_cost` (for example 3e-06 = $3 per million tokens).
  - The proxy fetches the latest map from GitHub at startup. `LITELLM_LOCAL_MODEL_COST_MAP=True` uses the bundled copy instead. — [LiteLLM cost map](https://docs.litellm.ai/docs/proxy/model_cost_map), [custom pricing](https://docs.litellm.ai/docs/proxy/custom_pricing)
  - A GitHub issue shows custom pricing falling back to the normal input rate when no cache-read rate is set. This is indicative only. — [LiteLLM issue](https://github.com/BerriAI/litellm/issues/27191)
- **OpenAI Responses `previous_response_id`:** "all previous input tokens for responses in the chain are billed as input tokens". — [OpenAI conversation state](https://developers.openai.com/api/docs/guides/conversation-state)

### Inferences
- The same concept uses different field names per provider (cache "write" vs "creation", "thoughts" vs "reasoning"). A small per-provider mapping from usage fields to a common shape would let vc compare cost across providers.

### Gaps
- I did not see LiteLLM's exact cost formula (tiered or long-context pricing).
- I did not read the AA blended-price ratio. The methodology page does not define one.

## 3. OpenTelemetry GenAI semantic conventions

### Takeaway
The conventions now live in their own repository, and every `gen_ai.*` item I checked is still marked **Development**, not Stable. They are usable as a naming vocabulary, but nothing guarantees they will stay unchanged.

### Cited findings
- The opentelemetry.io GenAI pages say the conventions "have moved" to `open-telemetry/semantic-conventions-genai`. That repo's schema URL section reads "TODO". — [OTel spans page](https://opentelemetry.io/docs/specs/semconv/gen-ai/gen-ai-spans/), [repo](https://github.com/open-telemetry/semantic-conventions-genai)
- Span attributes, all marked Development:
  - `gen_ai.operation.name`, `gen_ai.provider.name` (`openai`, `anthropic`, `aws.bedrock`), `gen_ai.response.model`, `gen_ai.response.id`, `gen_ai.response.finish_reasons`.
  - `gen_ai.usage.input_tokens` (includes cached), `gen_ai.usage.output_tokens` (includes reasoning), `gen_ai.usage.cache_read.input_tokens`, `gen_ai.usage.cache_write.input_tokens`, `gen_ai.usage.reasoning.output_tokens`.
  - Opt-in, sensitive: `gen_ai.output.messages`, `gen_ai.system_instructions`, `gen_ai.tool.definitions`.
  - Tool content is captured in `gen_ai.tool.call.arguments` and `gen_ai.tool.call.result`.
  - The span name should be `{gen_ai.operation.name}`.
  - Content capture is controlled by `OTEL_INSTRUMENTATION_GENAI_CAPTURE_CONTENT`.
  - `error.type`, `server.address` and `server.port` are Stable. — [gen-ai-spans.md](https://github.com/open-telemetry/semantic-conventions-genai/blob/main/docs/gen-ai/gen-ai-spans.md)
- Metrics, all histograms in seconds and all marked Development: `gen_ai.client.operation.duration`, `gen_ai.server.request.duration`, `gen_ai.server.time_to_first_token`, `gen_ai.server.time_per_output_token`.
- Agent metrics: `gen_ai.invoke_agent.duration`, `.inference_calls`, `.tool_calls`.
- Token-usage and client time-to-first-chunk metrics are defined in separate "Inference" documents. — [gen-ai-metrics.md](https://github.com/open-telemetry/semantic-conventions-genai/blob/main/docs/gen-ai/gen-ai-metrics.md)

### Gaps
- I could not confirm the exact name of the client token-usage metric (commonly `gen_ai.client.token.usage`) or of the client time-to-first-chunk metric.
- I could not confirm the `gen_ai.request.model` and `gen_ai.conversation.id` definitions, or the date of the move. The fetched page was the `fetch_response` span.

## 4. Provider API shapes

### Takeaway
A single chat turn is a plain JSON POST on every provider. Several things go beyond plain REST:
- Streaming over SSE, with a different event grammar per provider.
- History, which the client must append itself unless it uses server-side state.
- Tool loops, where the client runs the tool and posts the result back.
- Structured output, which is only a request parameter and needs no client helper.

### Cited findings
- **OpenAI Chat Completions:**
  - Assistant `tool_calls` carry `id` and `function.{name,arguments}`. The client replies with a `role: "tool"` message containing `tool_call_id`.
  - `finish_reason` is `"tool_calls"` when the model calls a tool. `parallel_tool_calls` defaults to true.
  - Structured output: `response_format: {type: "json_schema", json_schema: {name, schema, strict}}`.
  - The docs say: "Starting a new project? We recommend trying Responses." — [OpenAI Chat ref](https://developers.openai.com/api/reference/resources/chat)
- **OpenAI Responses:**
  - The client keeps state manually by appending prior turns to `input`. For reasoning models it must append the full `output` array.
  - Alternatives: `previous_response_id`, or the Conversations API (`conversation` ID).
  - `store` saves responses for 30 days by default. — [OpenAI conversation state](https://developers.openai.com/api/docs/guides/conversation-state)
- **Anthropic Messages:** tool arguments stream as `input_json_delta`. Server tools appear as `server_tool_use` blocks. — [Anthropic streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
- **Gemini:**
  - Endpoints: `POST /v1beta/models/{model}:generateContent` and `:streamGenerateContent`.
  - Request shape: `contents[].role` (user or model) and `parts[]`.
  - Tool calls are `functionCall {name, id, args}` and the client answers with `functionResponse {name, id, response}`.
  - Structured output: `responseMimeType` plus `responseJsonSchema`, the recommended field. — [Gemini API ref](https://aistudio.google.com/api-reference/generate-content)
- **Ollama (OpenAI-compatible endpoints):**
  - Supports `/v1/chat/completions`, `/v1/responses` (stateless only: no `previous_response_id` or `conversation`) and `/v1/embeddings`.
  - Supports streaming, `include_usage`, tools, and base64 images but not image URLs.
  - Supports JSON mode. — [Ollama compat](https://docs.ollama.com/api/openai-compatibility)
- vLLM and GuideLLM both target the OpenAI-compatible routes. — [GuideLLM](https://github.com/vllm-project/guidellm)

### Gaps
- I did not fetch the llama.cpp or LM Studio compatibility docs.
- I did not fetch Ollama's native `/api/chat` timing fields (`eval_count`, `eval_duration` and so on).

## 5. Multimodality

### Takeaway
Media inputs are inline base64 or a URL/file reference inside the JSON body, so plain REST with a "file as base64" helper covers them. Judging generated images or audio needs a model in the loop, either a dedicated scorer or a multimodal LLM judge.

### Cited findings
- **Anthropic image input:** source `type` is `base64` (with `media_type`), `url`, or `file` (a Files API `file_id`). Bedrock and Google-managed Vertex accept base64 only (5 MB per image on Bedrock). — [Anthropic vision](https://platform.claude.com/docs/en/build-with-claude/vision)
- **Gemini input:** `inlineData {mimeType, data}` or `fileData {fileUri}`. — [Gemini API ref](https://aistudio.google.com/api-reference/generate-content)
- **OpenAI audio output:**
  - Requested with `modalities: ["text","audio"]` plus an `audio {format, voice}` object.
  - The response carries base64 `data`, `transcript` and `expires_at`. — [OpenAI Chat ref](https://developers.openai.com/api/reference/resources/chat)
- **Image-output evaluation:**
  - CLIPScore (CLIP embedding similarity) is weak on composition, counting and relations.
  - TIFA generates questions from the prompt with an LLM and answers them with a VQA model. — [TIFA](https://arxiv.org/pdf/2303.11897v1)
  - VQAScore asks a VQA model directly whether the image shows the prompt; its authors report better agreement with human ratings. — [VQAScore](https://arxiv.org/pdf/2404.01291), [CMU blog](https://blog.ml.cmu.edu/2024/10/07/vqascore-evaluating-and-improving-vision-language-generative-models)
  - An independent comparison found VQAScore best on complex prompts and TIFA best on numeracy. — [arXiv 2509.21227](https://arxiv.org/html/2509.21227v2)
  - Multimodal LLMs as judges are studied in [arXiv 2505.00759](https://arxiv.org/pdf/2505.00759).
- **Speech-output evaluation:**
  - The common recipe is Whisper-large-v3 transcription scored by WER (CER for Chinese, Japanese and Korean), a WavLM or ECAPA speaker-similarity score, and UTMOS predicted MOS. — [F5-TTS cross-lingual](https://arxiv.org/pdf/2509.14579), [T5Gemma-TTS](https://arxiv.org/pdf/2604.01760)
  - UTMOS outside English is only an approximate proxy. — [T5Gemma-TTS](https://arxiv.org/pdf/2604.01760)
  - MOS-predictor correlation with human ratings drops out of domain. — [TTSDS2](https://arxiv.org/pdf/2506.19441v2)
- **Benchmarks:**
  - MMMU: 11.5K college-level image-text questions across 30 subjects. — [MMMU](https://mmmu-benchmark.github.io)
  - MMMU-Pro removes questions a text-only model can answer, uses up to 10 options, and adds a vision-only setting. Scores fall 16.8–26.9%. — [MMMU-Pro](https://arxiv.org/html/2409.02813v3)

## 6. Multi-model comparison

### Takeaway
The common pattern runs one dataset across N provider configs and shows the results as a side-by-side matrix. Gateways that normalise providers to one schema make the N configs cheap to write.

### Cited findings
- **promptfoo:**
  - Config has `prompts`, `providers` (each with `id`, `label` and `config`) and `tests`.
  - `promptfoo eval` shows a matrix comparing providers.
  - Assertions include `llm-rubric` (judge chosen with `defaultTest.options.provider`), `similar` (embeddings plus a threshold), `contains-json` and `javascript`. — [promptfoo guide](https://www.promptfoo.dev/docs/configuration/guide/)
- **HELM:**
  - Built on standardised scenarios and multi-metric measurement under controlled prompting.
  - The original release covered 30 models on 42 scenarios and released all raw prompts and completions. — [CRFM](https://crfm.stanford.edu/2022/11/17/helm.html), [arXiv 2211.09110](https://arxiv.org/abs/2211.09110v2)
- **LMArena:**
  - Blind pairwise votes are fitted with a Bradley-Terry model to give Elo-style scores.
  - "Style control" adds length and markdown features as covariates. — [LMSYS style control](https://lmsys.org/blog/2024-08-28-style-control), [Arena-Rank](https://news.lmarena.ai/arena-rank)
- LiteLLM's proxy prices requests for every provider from one map. — [LiteLLM](https://docs.litellm.ai/docs/proxy/model_cost_map)

### Gaps
- I did not verify promptfoo's `latency` and `cost` assertion types or its HTTP provider's `transformResponse` and `tokenUsage`.
- I did not fetch OpenRouter's docs.

## Implications for vc

**What a plain REST call already covers:**
- A non-streaming turn on any provider is a POST with a JSON body. vc's per-row datasets can fill prompts and media (base64 or URL).
- Structured output is just request parameters.
- Ollama, vLLM and LM Studio speak the OpenAI shape, so one `api` definition can be re-pointed by base URL.
- Usage fields can be checked with ordinary JSON-path assertions.
- E2E latency is vc's existing response time.

**What needs a helper:**
1. **Streaming metrics.** vc's existing `sse` support needs timestamps per chunk to give TTFT, ITL, TPOT and output tokens/s (following the vLLM definitions). It also needs to rebuild the full message from deltas so assertions run on final text, and to read usage from the final OpenAI chunk or the cumulative Anthropic `message_delta`. Provider event grammars differ, which suits a registry of "stream dialects" (openai-chat, openai-responses, anthropic, gemini). For reasoning models it should also record time to first *answer* token.
2. **History across turns.** A multi-turn test appends each assistant reply, or the whole `output` array for Responses reasoning models, to the next request. The optional alternative is to chain `previous_response_id` or a `conversation` ID, which vc's existing captures can do.
3. **Tool loop.** When `finish_reason` is `tool_calls` (or `stop_reason` is `tool_use`, or Gemini returns a `functionCall`), the client must post a tool result back with the matching ID and loop until the model stops. vc needs a bounded loop with mocked tool results declared in YAML, plus assertions on which tools were called and with what arguments.
4. **Cost.** Map usage to a common shape (input, output, cache read, cache write, reasoning, per-modality) and multiply by a price table, either vendored from LiteLLM's map or user-supplied, with the provider-reported count as the source of truth.
5. **Model in the loop.** An LLM-judge, embedding-similarity, WER or VQA scorer for open-ended text, images and audio. This is a pluggable evaluator, not an HTTP feature.

**Metrics to make first-class:**
- TTFT, time to first answer token, ITL, TPOT, E2E latency and output tokens/s, with p50/p90/p99 under load.
- Input, output, cached and reasoning tokens.
- Cost in USD.
- Finish reason and error rate.

Names should follow the OTel `gen_ai.*` vocabulary (`gen_ai.usage.input_tokens`, `gen_ai.usage.cache_read.input_tokens`, `gen_ai.usage.reasoning.output_tokens` and so on). Treat them as Development-status and subject to change.

For comparing models, reuse vc's dataset expansion as a matrix of models × rows with a side-by-side report.
