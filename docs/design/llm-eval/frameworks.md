I have enough sourced material to answer. I'm stopping here at about 23 tool calls, which is over my budget of 15. Gaps are listed where I could not check a claim this session.

# LLM evaluation framework data models (sourced notes, 2026-12-14)

## 1. Unit of a test (sample / case / row) and its fields

### Takeaway
Every framework uses one record per test instance with the same four parts: **input**, **expected/reference** (optional), **metadata**, and an optional **context**. The input is usually a dict of variables rather than a single string.

### Cited findings
- **Inspect AI `Sample`**: `input` is required. Optional fields are `choices`, `target`, `id`, `description`, `metadata`, `sandbox`, `files` and `setup`. IDs auto-increment from 1 when missing. For multiple choice, `target` is a capital letter. — [Inspect datasets](https://inspect.aisi.org.uk/datasets.html)
- Inspect maps file columns to fields with `FieldSpec`. `sandbox`, `files` and `setup` are read only if mapped explicitly, because they can run code on the host. — [Inspect datasets](https://inspect.aisi.org.uk/datasets.html)
  ```python
  FieldSpec(input="question", target="answer_matching_behavior",
            id="question_id", metadata=["label_confidence"])
  ```
- **promptfoo TestCase** fields: `description`, `vars`, `assert`, `threshold`, `metadata`, `provider`/`providers`, `prompts`, `providerOutput`, `assertScoringFunction`, `options` (`transformVars`, `transform`, `rubricPrompt`, `storeOutputAs`, …). A row with only a description is valid. — [promptfoo config reference](https://www.promptfoo.dev/docs/configuration/reference/)
- **DeepEval `LLMTestCase`**: `input` and `actual_output` are required. Optional fields are `expected_output`, `context`, `retrieval_context`, `tools_called`, `expected_tools`, `expectations` (must/must_not), `expected_labels`, `token_cost`, `completion_time`, `flaky`, `name` and `tags`. The test case holds the *actual output*, so the system is run before the case is built. — [DeepEval test cases](https://deepeval.com/docs/evaluation-test-cases)
- **Ragas `SingleTurnSample`**: `user_input`, `retrieved_contexts`, `response`, `reference`, `rubric`. In `MultiTurnSample`, `user_input` is a list of `HumanMessage`/`AIMessage`/`ToolMessage` and `AIMessage` can carry `tool_calls`. — [Ragas eval sample](https://docs.ragas.io/en/stable/concepts/components/eval_sample/)
- **LangSmith example**: `inputs` (dict), optional reference `outputs` that "do not get passed to your application, they are only used in evaluators", and `metadata`. Examples can belong to several named **splits**. — [LangSmith evaluation](https://docs.langchain.com/langsmith/evaluation-concepts)
- **MLflow GenAI** row: `{"inputs": {...}, "expectations": {...}}`. It can also hold pre-generated outputs and traces. — [MLflow eval](https://mlflow.org/docs/latest/genai/eval-monitor/)
- **HELM `Instance`**: an input and a set of `Reference` outputs. Correct answers carry a `CORRECT_TAG`. Each instance has a unique ID and a split (train/valid/test). The source page is marked stale. — [HELM code docs](https://crfm-helm.readthedocs.io/en/latest/code/)
- **lm-eval-harness**: the unit is a dataset "doc". It is turned into a prompt and a target with `doc_to_text`, `doc_to_target` and `doc_to_choice`. — [lm-eval new task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/new_task_guide.md)
- **OpenAI Evals API**: graders refer to data rows as `{{ item.&lt;field&gt; }}` and to model output as `{{ sample.output_text }}`. Other sample fields are `output_json`, `output_tools` and `choices`. — [OpenAI graders](https://developers.openai.com/api/docs/guides/graders)

### Inferences
- A split between `input`/`inputs` (sent to the system), `expected`/`reference`/`target`/`expectations` (only scorers see it) and `metadata` (for filtering) is close to universal. vc's `examples` row maps onto it directly.

## 2. Naming the system under test; HTTP targets; comparing several models

### Takeaway
Two styles exist:
- **Provider strings** (`openai/gpt-4o`) with a plugin registry for custom providers.
- **A "task" function** that wraps any app.

promptfoo is the only one with a first-class, YAML-configured **HTTP target**. Comparing several models works either as a cross-product of providers in one run (promptfoo, Inspect) or as separate "experiments" compared afterwards (LangSmith, Braintrust).

### Cited findings
- **promptfoo** requires exactly one of `providers` or `targets`. A provider has `id`, `label`, `config`, `transform`, `delay`, `env` and `inputs`. — [config reference](https://www.promptfoo.dev/docs/configuration/reference/)
- promptfoo's HTTP target: an `id` of `https`, or a URL, plus `config.url/method/headers/body/queryParams`, a raw `request`, `transformRequest`, and `transformResponse` (JS expression over `json`/`text`/`context`). It also has `auth`, `tls`, `maxRetries` (default 4) and `{{prompt}}`/`{{var}}` templating. — [promptfoo HTTP provider](https://www.promptfoo.dev/docs/providers/http/)
  ```yaml
  providers:
    - id: https
      config:
        url: 'https://example.com/generate'
        method: 'POST'
        headers: { 'Content-Type': 'application/json' }
        body: { myPrompt: '{{prompt}}' }
        transformResponse: 'json.output'
  ```
- promptfoo comparison: "each test runs against all prompts and all providers (a cross-product)". A test's `providers` field narrows that by label or ID. — [promptfoo test cases](https://www.promptfoo.dev/docs/configuration/test-cases/)
- **Inspect** comparison: `eval_set(..., model=["openai/gpt-6-luna", "anthropic/claude-haiku-5-5"])`, or `--model a,b` on the CLI. `--model-spec` sets per-model generation config and base URL, and the same model can appear more than once with different options. — [Inspect eval sets](https://inspect.aisi.org.uk/eval-sets.html)
- **HELM**: an `AdapterSpec` sets model, temperature and the number of in-context examples. A `RunSpec` is `{name, scenario_spec, adapter_spec, metric_specs, groups}`. — [HELM code docs](https://crfm-helm.readthedocs.io/en/latest/code/)
- **lm-eval** adds custom model backends with a `register_model` decorator. — [lm-eval task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/task_guide.md)
- **LangSmith**: an experiment is "evaluating a specific application version on a dataset". Several experiments per dataset are compared side by side. **Pairwise evaluators** compare two versions. — [LangSmith evaluation](https://docs.langchain.com/langsmith/evaluation-concepts)
- **Braintrust**: an experiment is "an immutable snapshot of an evaluation run". Experiments are compared in the UI. — [Braintrust write evals](https://docs.braintrust.dev/guides/evals/write)
- **MLflow**: `mlflow.genai.evaluate(data, predict_fn, scorers)`. `predict_fn` is any callable. — [MLflow eval](https://mlflow.org/docs/latest/genai/eval-monitor/)

### Inferences
- A vc "api" already *is* a promptfoo-style HTTP target: url, body template, response extraction. Comparing models is then a matrix over a list of api IDs (or one api with a `model` var) × dataset rows.

## 3. Declaring scorers, assertions and metrics; custom plug-ins

### Takeaway
There are three styles:
- **Generic typed list in config**: promptfoo `assert: [{type, value, threshold, weight, metric, provider, transform}]`, OpenAI `testing_criteria` graders `{type, name, …}`, lm-eval `metric_list: [{metric, aggregation, higher_is_better}]`.
- **Decorated functions**: Inspect `@scorer(metrics=[…])`, MLflow `@scorer`, lm-eval `!function`.
- **Class instances**: DeepEval `AnswerRelevancyMetric(threshold=…)`, MLflow `Guidelines(name=…, guidelines=…)`.

The YAML-first tools all use `type` + config.

### Cited findings
- **promptfoo assertion**: `type` is the only required field. Optional: `value`, `threshold`, `weight` (default 1), `provider` (the judge), `rubricPrompt`, `config`, `transform`, `metric` (named score), `contextTransform`. A `not-` prefix negates. `assert-set` groups children and has its own `threshold`. — [promptfoo expected outputs](https://www.promptfoo.dev/docs/configuration/expected-outputs/)
- promptfoo has two families: *deterministic* (equals, contains, regex, JSON/SQL/XML validity, ROUGE/BLEU, latency, cost, trace/trajectory, `javascript`/`python`/`ruby`) and *model-assisted* (`similar`, `classifier`, `moderation`, `llm-rubric`, `g-eval`, `factuality`, `select-best`, `max-score`). Custom assertions are `value: file://assert.py`; the script returns a bool, a float or a result object. — [same](https://www.promptfoo.dev/docs/configuration/expected-outputs/)
- **OpenAI graders**:
  - `string_check {name, operation: eq|ne|like|ilike, input, reference}`
  - `text_similarity {input, reference, evaluation_metric: fuzzy_match|bleu|gleu|meteor|rouge_*, pass_threshold}`
  - `score_model {input: [messages], model, range, pass_threshold, sampling_params}`
  - `python {source: "def grade(sample, item): …", image_tag}`

  The docs page conflicts with itself on `ne` vs `neq`. — [OpenAI graders](https://developers.openai.com/api/docs/guides/graders)
- **Inspect**: `@scorer(metrics=[accuracy(), stderr()])` decorates `async def score(state: TaskState, target: Target) -&gt; Score`. Built-ins: `includes`, `match`, `pattern`, `answer`, `exact`, `f1`, `model_graded_qa`, `model_graded_fact`, `choice`, `math`, `perplexity`. A Task can override metrics with `metrics=[...]`. — [Inspect custom scorers](https://inspect.aisi.org.uk/custom-scorers.html), [Inspect scorers](https://inspect.aisi.org.uk/scorers.html)
- **lm-eval**:
  - Metrics: `metric_list` entries; any extra keys (`ignore_case`, `regexes_to_ignore`) are passed as kwargs to the metric.
  - Output processing: `filter_list` holds named pipelines (`regex` → `take_first`).
  - Custom code: `metric: !function script.function`, with the script next to the YAML. — [task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/task_guide.md), [new task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/new_task_guide.md)
- **DeepEval**: `assert_test(test_case, [answer_relevancy_metric])`. Every evaluation needs at least one non-flaky metric with a `threshold`. — [DeepEval test cases](https://deepeval.com/docs/evaluation-test-cases)
- **MLflow** `@scorer` takes keyword-only `inputs`, `outputs`, `expectations` and `trace`. Built-in judges: `Correctness()` and `Guidelines(name="is_english", guidelines="The answer must be in English")`. — [MLflow custom scorers](https://mlflow.org/docs/latest/genai/eval-monitor/scorers/custom/), [MLflow eval](https://mlflow.org/docs/latest/genai/eval-monitor/)
- **Phoenix** evaluator kinds: LLM judge (label, optional score and explanation), "decision" (label plus per-label probability), and code. Each runs either server-side or in the SDK. — [Phoenix evals](https://arize.com/docs/phoenix/evaluation/llm-evals)

## 4. What a score result holds; aggregates and thresholds

### Takeaway
The per-check result converges on **{name, value/score, pass, reason/explanation, metadata}**. A score is numeric (0–1) or categorical. Aggregates are declared separately: on the scorer (Inspect), on the metric (lm-eval), or as a weighted mean with a threshold (promptfoo).

### Cited findings
- **promptfoo `GradingResult`**: `pass`, `score`, `reason`, `namedScores`, `namedScoreWeights`, `componentResults`, `tokensUsed`, `assertion`, `suggestions`.
- **promptfoo `EvaluateResult`**: `success`, `score`, `namedScores`, `gradingResult`, `latencyMs`, `cost`, `failureReason`, `error`, `response`, `tokenUsage`, `vars`, `provider`. Note the field names differ: `pass` on one, `success` on the other. — [config reference](https://www.promptfoo.dev/docs/configuration/reference/)
- How promptfoo combines a test's checks:
  - The test score is the **weighted average** of its assertion scores.
  - A weight of 0 records the metric without gating on it.
  - A test-level `threshold` decides pass/fail on the combined score.
  - With no threshold, every assertion with nonzero weight must pass.
  - `derivedMetrics` are computed from named scores after the run. — [expected outputs](https://www.promptfoo.dev/docs/configuration/expected-outputs/), [reference](https://www.promptfoo.dev/docs/configuration/reference/)
- **Inspect `Score`**:
  - Fields: `value`, `answer`, `explanation`, `reason`, `metadata`.
  - `value` can be str/int/float/bool or a list/dict of those.
  - Constants: `C`/`I`/`P`/`N`, which `value_to_float` maps to 1/0/0.5/0.
  - An unmapped string such as `"pass"` silently becomes 0.0 unless you pass a converter.
  - With several epochs, an epoch reducer combines a sample's results before metrics run. — [custom scorers](https://inspect.aisi.org.uk/custom-scorers.html)
- Inspect's default metrics are `accuracy` + `stderr` (`mean` + `stderr` for `exact`/`f1`). — [scorers](https://inspect.aisi.org.uk/scorers.html)
- **OpenAI graders**: `score_model` output is clamped to `range`, and non-numeric output scores 0. The `python` grader scores 0 if it raises. `pass_threshold` turns a score into pass/fail. — [graders](https://developers.openai.com/api/docs/guides/graders)
- **LangSmith feedback**: `{key, score (numeric) | value (categorical), comment}`, or a list of those. — [LangSmith](https://docs.langchain.com/langsmith/evaluation-concepts)
- **MLflow `Feedback`**: `name`, `value`, `rationale`, `source` (HUMAN/CODE/LLM_JUDGE), `metadata`, `error`. A scorer may also return a bool, a number, `"yes"`/`"no"`, or a list of Feedback. — [MLflow custom scorers](https://mlflow.org/docs/latest/genai/eval-monitor/scorers/custom/)
- **lm-eval**: each metric has an `aggregation` and `higher_is_better`. `repeats` reruns samples (for self-consistency). — [task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/task_guide.md)
- **HELM**: a Metric turns a scenario's results into `Stat`s, each "a distinct aggregate measurement". — [HELM](https://crfm-helm.readthedocs.io/en/latest/code/)

## 5. Config format and dataset loading

### Cited findings
- **promptfoo (YAML-first)**:
  - `tests:` can be inline YAML, `file://*.yaml` globs, CSV/XLSX, JSON or JSONL, or a JS/Python generator.
  - CSV columns become vars. Special columns: `__expected[N]` (default `equals`, or `contains:Paris`), `__description`, `__metric`, `__threshold`, `__metadata:&lt;k&gt;`, `__config:__expectedN:&lt;k&gt;`.
  - An array var expands into several test cases. — [test cases](https://www.promptfoo.dev/docs/configuration/test-cases/)
  ```yaml
  tests:
    - vars: { question: 'What is the capital of France?' }
      assert:
        - type: contains
          value: 'Paris'
  ```
- **Inspect (Python code)** loaders: `csv_dataset`, `json_dataset` (JSON/JSONL) and `hf_dataset(split=…, trust=…)`, each with a `FieldSpec` or `record_to_sample`. — [datasets](https://inspect.aisi.org.uk/datasets.html)
- **lm-eval (YAML plus `!function`)**:
  - Data: `dataset_path` (HF hub or local), `dataset_name`, `dataset_kwargs` (`data_files`), and train/validation/test/fewshot splits.
  - Prompt and target: `doc_to_text`, `doc_to_target`, `doc_to_choice`.
  - `output_type` is `generate_until`, `loglikelihood`, `loglikelihood_rolling` or `multiple_choice`.
  - Tasks are grouped with `group`. — [task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/task_guide.md), [new task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/new_task_guide.md)
  ```yaml
  filter_list:
    - name: "score-first"
      filter:
        - function: "regex"
        - function: "take_first"
  ```
- **HELM (Python scenarios)**: run with `helm-run -r scenario:arg=value`. — [HELM](https://crfm-helm.readthedocs.io/en/latest/code/)
- **DeepEval, Ragas, LangSmith, Braintrust, MLflow, Phoenix** are all code-first (Python/TS SDK), with datasets stored on the vendor platform. — sources above.

### Status changes (late 2026)
- **The OpenAI Evals API and dashboard were scheduled to shut down on 2026-11-30**, after going read-only on 2026-10-31. OpenAI recommends **promptfoo** as the replacement:
  - Prompt → `prompts`, model → `providers`, case → `tests[].vars`, grading criterion → `assert`.
  - There is an export of supported evals "as runnable Promptfoo configs".

  I found no confirmation that the shutdown actually happened on that date. — [OpenAI evals guide](https://developers.openai.com/api/docs/guides/evals), [OpenAI deprecations](https://developers.openai.com/api/docs/deprecations.md), [OpenAI cookbook](https://developers.openai.com/cookbook/examples/evaluation/moving-from-openai-evals-to-promptfoo), [community notice](https://community.openai.com/t/deprecation-notice-evals-will-be-shut-down-on-november-30th-2026/1385537)

### Inference
- That OpenAI's own migration path is "grader → promptfoo `assert` entry" suggests the `type`+config assertion list can express all four OpenAI grader types.

## Gaps (could not check this session)
- **Braintrust**: the `Eval({data, task, scores})` signature, scorer return `{name, score, metadata}`, `autoevals` and `trialCount`. The write-scorers page returned 404.
- **Opik and W&amp;B Weave**: not fetched.
- **Legacy `openai/evals` repo**: the registry YAML format (`class: evals.elsuite…`) and its status are unchecked.
- **OpenAI graders**: `label_model`, `multi` and `calculate_output` were not on the fetched page.
- **DeepEval and Ragas**: the metric result shape (`score`/`reason`/`success`) and the custom-metric decorators were not on the fetched pages.
- **HELM**: model deployment naming and leaderboard mechanics. The docs page is stale.
- **Inspect**: `model_roles` (grader model), `@modelapi`, and the `EvalLog` results schema.
- **lm-eval**: CLI model choice (`--model hf`, `local-chat-completions` with a `base_url`).
- **MLflow**: an `aggregations` parameter was not shown on the custom-scorer page.

## Common denominators
1. **Instance** = `{id, input(s) (dict of vars), expected/reference (only scorers see it), metadata/tags, optional context/files}`. All nine frameworks have this.
2. **Target / system under test** = a provider ID + config, or a task function. It is separate from the dataset, so the same data runs against several targets.
3. **Pre-processing of output before scoring**: promptfoo `transform`, lm-eval `filter_list`, Inspect `answer`, HTTP `transformResponse`.
4. **Scorer** = named, typed, configurable. Built-ins come in two families: deterministic (exact/contains/regex/schema/similarity/latency/cost) and model-graded (rubric/judge prompt plus judge model plus range).
5. **Per-check result** = `{name/key, value or score, pass, reason/explanation/rationale/comment, metadata}`. Values can be numeric or categorical, with a converter to float.
6. **Aggregation** declared per metric: mean or accuracy, stderr, pass rate, weighted mean. Pass/fail comes from a threshold on a score.
7. **Run/experiment** = targets × instances × scorers, stored immutably and compared side by side. Repeats (epochs/trials) are reduced per sample.

## Patterns worth copying for a YAML-first tool
- **One generic check shape.** `{type, value, threshold, weight, metric, judge/provider, transform, config}`, plus `not-` negation and an `assert-set` group. This is promptfoo, which OpenAI chose as its migration target. In vc, new techniques become new registry `type`s added by plugins, not new YAML keys.
- **Weighted score with a test-level threshold, and weight 0 for "measure only".** This gives gating and observation from one mechanism.
- **Score values are float or categorical, with an explicit converter.** Inspect's silent `"pass"`→0.0 shows why vc should make unmapped labels a diagnostic instead.
- **Keep `expected` separate from inputs**, so it is never sent to the target (LangSmith, Inspect `target`). Use dataset columns with a reserved prefix for per-row checks (promptfoo `__expected`, `__threshold`, `__metadata:*`).
- **Templated access in checks** to `item.*` (the row) and `sample.output_*` / `output_json` / `output_tools` (OpenAI graders). This maps onto vc's template engine.
- **The judge is itself a named target.** promptfoo `provider` on an assertion; OpenAI `score_model.model` with `range` and `pass_threshold`. In vc, the judge would be just another api ID.
- **Matrix by default.** Every target × every row, filterable per test (promptfoo), with per-target options and the same model allowed twice with different settings (Inspect `--model-spec`). Results are keyed by (target, instance, check), so pairwise or side-by-side comparison is a report, not a new key.
- **Escape hatches**: script checks by reference (`file://x.py:fn`, `!function utils.fn`) with a fixed contract: arguments (output, row, context), return bool | float | result object.
