# Scoring LLM outputs: methods and the statistics that make scores trustworthy (as of Dec 2026)

I couldn't fetch the arXiv abstract pages in full, so I read the full MT-Bench and G-Eval PDFs locally. Numbers below come from primary sources unless marked as a search snippet.

## 1. Deterministic checks (exact, normalized, regex, contains, JSON Schema, numeric tolerance)

### Takeaway
Deterministic checks are cheap, reproducible and easy to debug, but they reject valid rewordings. They are the right default for structured output, tool calls, classification labels and regression suites. They are not enough for open-ended prose.

### Cited Findings
- Anthropic groups "code-based graders" (string match, binary tests, static analysis, tool-call and transcript checks) as fast, cheap, objective, reproducible and easy to debug. The weaknesses it lists are being "brittle to valid variations", lacking nuance and being limited for subjective tasks (post dated 9 Jan 2026). — [Anthropic, Demystifying evals](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents)
- OpenAI's `string_check` has four operations: `eq`, `neq`, `like` (contains, case-sensitive) and `ilike` (contains, case-insensitive). The `python` grader runs `grade(sample, item) -&gt; float` in a sandbox with no network, a 2-minute limit and 2 GB of memory. Invalid output scores 0. The page also says hosted Evals graders shut down on 30 Nov 2026 and points users to Promptfoo. — [OpenAI graders](https://developers.openai.com/api/docs/guides/graders)
- Promptfoo's deterministic set includes:
  - text: `equals`, `contains`/`icontains`, `contains-any`/`-all`, `regex`, `starts-with`
  - structure: `is-json` with an optional JSON Schema, `contains-json`, `is-sql`, `is-xml`
  - calls and agents: `is-valid-openai-tools-call`, `tool-call-f1`, and trajectory checks (`tool-used`, `tool-args-match`, `tool-sequence`, `step-count`)
  - limits: `latency`, `cost`, `word-count`, `finish-reason`, `is-refusal`
  - escape hatches: custom `javascript`/`python` checks and a `webhook` that returns pass plus an optional 0–1 score
  - Any type can be negated with a `not-` prefix. — [Promptfoo assertions](https://www.promptfoo.dev/docs/configuration/expected-outputs/)
- On TriviaQA, a plain "contains" substring baseline beat about half of the LLM evaluators tested. — [Eugene Yan, Evaluating the Effectiveness of LLM-Evaluators](https://eugeneyan.com/writing/llm-evaluators/)

### Inferences
- Vibranium (vc)'s existing `expect` matchers (equality, regex, JSON Schema, numeric comparison) already cover this tier. LLM scoring adds new scorers to it; it does not replace it.

### Gaps
- I found no standard default for numeric tolerance or normalization rules (case, whitespace, Unicode). Each framework picks its own.

## 2. Reference-based metrics and embedding similarity

### Takeaway
BLEU, ROUGE and BERTScore correlate weakly with human judgment on open-ended text. Thresholds are set per tool, not by any principled rule.

### Cited Findings
- On SummEval, averaged over the four quality dimensions, BERTScore reaches Spearman 0.225 and Kendall 0.175. G-Eval with GPT-4 reaches 0.514 and 0.418. The paper says BLEU and ROUGE correlate weakly with humans, "especially for tasks requiring creativity and diversity." — [G-Eval](https://arxiv.org/abs/2303.16634)
- OpenAI's `text_similarity` grader offers `fuzzy_match` (rapidfuzz), `bleu`, `gleu`, `meteor` and `rouge_1`–`rouge_5`/`rouge_l`, each with a user-set `pass_threshold`. The page gives no recommended values; its example uses 0.5. — [OpenAI graders](https://developers.openai.com/api/docs/guides/graders)
- Promptfoo's default thresholds are 0.75 for `rouge-*` and 0.5 for `bleu`/`gleu`/`meteor`. — [Promptfoo assertions](https://www.promptfoo.dev/docs/configuration/expected-outputs/)
- Promptfoo's `similar` assertion uses embedding cosine similarity with OpenAI `text-embedding-3-large` by default. Its examples use `threshold: 0.8` (search snippet; I couldn't confirm that 0.8 is the default). — [Promptfoo similar](https://www.promptfoo.dev/docs/configuration/expected-outputs/similar)
- In "Judging the Judges", a lexical metric still ranked nine models reasonably, even though its per-item scores were poor. — [Thakur et al. 2024/25](https://arxiv.org/abs/2406.12624)

### Inferences
- Similarity metrics are better for ranking models or spotting drift than for pass/fail on a single item. A cosine score from one embedding model can't be compared with another model's, so the embedding model must be pinned along with the threshold.

### Gaps
- I found no authoritative, model-independent cosine threshold. Embedding model choice beyond vendor defaults was not covered by any primary source I read.

## 3. LLM-as-judge methods, open and small judges, and rubric quality

### Takeaway
The main judge formats are single-answer rubric grading, pairwise comparison and reference-guided grading, usually with chain-of-thought (CoT). Current practice favours binary pass/fail with a written critique over 1–5 scales.

### Cited Findings
- **G-Eval (2023):**
  - The model first generates its own evaluation steps (auto-CoT), then fills in a form ("Coherence (1-5)… Evaluation Form (scores ONLY)").
  - The final score is the probability-weighted sum Σ p(sᵢ)·sᵢ. Plain integer scores produce "many ties" and low variance.
  - GPT-4 returned no logprobs, so the authors sampled n=20 at temperature 1 to estimate the probabilities.
  - The authors flag a possible bias toward LLM-written text.
  
  — [G-Eval](https://arxiv.org/abs/2303.16634)
- **MT-Bench / Chatbot Arena (Zheng et al. 2023):**
  - Three judge formats: pairwise, single-answer grading (the judge "directly assign[s] a score") and reference-guided grading.
  - GPT-4 agrees with humans 85% of the time (non-tie). Humans agree with each other 81%.
  - On 10 math questions, the failure rate was 14/20 with the default prompt, 6/20 with CoT and 3/20 with reference-guided grading.
  
  — [Zheng et al.](https://arxiv.org/abs/2306.05685)
- **Prometheus 2 (EMNLP 2024):**
  - 7B and 8x7B models built on Mistral and Mixtral. A direct-assessment model and a pairwise model are trained separately, then their weights are merged.
  - Inputs: instruction, response, reference answer, and a rubric describing each score from 1 to 5. Output: `Feedback: … [RESULT] n`.
  - Pearson correlation with GPT-4 is about 0.66–0.69 for 8x7B. That is at least 0.2 higher than Prometheus 1.
  
  — [Prometheus 2](https://arxiv.org/abs/2405.01535). For Prometheus 1, removing the reference answer caused the largest drop in performance. — [Eugene Yan](https://eugeneyan.com/writing/llm-evaluators/)
- **Small judges:**
  - Atla Selene Mini (8B, Llama-3.1, released Jan 2025) does 1–5 scoring, binary, classification and pairwise, and outputs a critique plus a score. Atla says it beats GPT-4o-mini, Glider, Flow Judge and Prometheus 2 across 11 benchmarks; this is a vendor claim. — [Atla](https://huggingface.co/blog/AtlaAI/selene-1-mini)
  - Patronus Lynx (8B/70B) is a hallucination judge tested on HaluBench (15k items), reported to beat GPT-4o (search snippet). — [Patronus Lynx](https://patronus.ai/blog/lynx-state-of-the-art-open-source-hallucination-detection-model)
  - Glider is a 3B judge for user-defined criteria (search snippet). — [Patronus products](https://patronus.ai/products)
- Fine-tuned judges "behaved like task-specific classifiers": they generalised poorly to other evaluation formats and scored below random on the LLMBar fairness set. A panel of smaller models (PoLL) beat GPT-4 alone on human correlation at about one-seventh of the cost. — [Eugene Yan](https://eugeneyan.com/writing/llm-evaluators/)
- **What makes a good rubric:**
  - One pass/fail verdict plus a detailed critique; uncalibrated 1–5 scales "are not actionable". Few-shot examples drawn from expert critiques. — [Hamel Husain](https://hamel.dev/blog/posts/llm-judge/)
  - One isolated judge per rubric dimension, and an "Unknown" escape hatch so the judge doesn't invent an answer. — [Anthropic](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents)
  - Few-shot examples of strong, fair and weak answers, and balanced labels so the judge can't win by guessing the majority. — [OpenAI graders](https://developers.openai.com/api/docs/guides/graders)
  - Direct scoring suits objective criteria; pairwise suits subjective ones. — [Eugene Yan](https://eugeneyan.com/writing/llm-evaluators/)

### Gaps
- I did not fetch Flow Judge's documentation. No independent head-to-head comparison of small judges turned up.

## 4. Judge biases, mitigations and agreement measures

### Takeaway
Position, verbosity, self-preference and leniency biases are well documented. The standard fixes are swapping answer order, using a judge from a different model family, references, CoT, and measuring the judge against human labels with chance-corrected metrics.

### Cited Findings
- **Position bias:** when the two answers were swapped, GPT-4 stayed consistent 65.0% of the time, GPT-3.5 46.2% and Claude-v1 23.8% (Claude-v1 favoured the first answer 75% of the time). Few-shot prompting raised GPT-4 to 77.5%. The paper's fix is to judge both orders and count a win only if it holds in both; otherwise call it a tie. — [Zheng et al.](https://arxiv.org/abs/2306.05685)
- **Verbosity bias:** under the "repetitive list" attack, Claude-v1 and GPT-3.5 failed 91.3% of the time and GPT-4 8.7%. — same source
- **Self-preference:** GPT-4 gave itself about a 10% higher win rate and Claude-v1 about 25%; GPT-3.5 did not favour itself. — same source
- **Leniency:** judges lean lenient, are sensitive to prompt length and complexity, and can be up to 5 points off human scores. The authors say to report more than percent agreement. — [Thakur et al.](https://arxiv.org/abs/2406.12624)
- **Agreement measures:**
  - Kappa corrects for chance but can over-penalise ordinal scales. Spearman and Kendall run higher and can look optimistic. In UMBRELA, kappa was 0.3–0.5 while tau and rho were 0.8–0.9. Llama-3-8B reached 80% agreement but kappa 0.62. — [Eugene Yan](https://eugeneyan.com/writing/llm-evaluators/)
  - Report true positive rate (TPR) and true negative rate (TNR) separately: a judge that always passes scores 95% agreement when only 5% of items fail. — [Hamel Husain](https://hamel.dev/blog/posts/llm-judge/)
- **Surveys and newer work:**
  - Surveys classify biases into presentation-related and social-related groups. Swapping order is the most common mitigation, and mitigations are usually tested one at a time. — [Survey 2411.15594](https://arxiv.org/abs/2411.15594), [2412.05579](https://arxiv.org/abs/2412.05579), [CALM 2410.02736](https://arxiv.org/abs/2410.02736)
  - A 2026 EMNLP Findings paper tests bias-aware prompting and self-debiasing (abstract only). — [2610.24320](https://arxiv.org/abs/2610.24320)

## 5. Reproducibility

### Takeaway
Temperature 0 does not make outputs deterministic on served models. To reproduce a result you need a pinned judge snapshot, recorded sampling parameters and cached verdicts.

### Cited Findings
- Nondeterminism at temperature 0 comes mainly from kernels that aren't batch-invariant, so results depend on server load. Floating-point concurrency alone doesn't explain it.
  - Qwen3-235B at temperature 0 gave 80 distinct completions out of 1,000, diverging at token 103.
  - Batch-invariant kernels made all 1,000 identical, at roughly 1.6–2× the runtime (26 s → 42–55 s).
  
  — [Thinking Machines, Sep 2025](https://thinkingmachines.ai/blog/defeating-nondeterminism-in-llm-inference/)
- Don't lower the temperature to reduce variance. It can shift variance into the per-question means, add bias or change the expected score. Resample instead. — [Miller 2024](https://arxiv.org/html/2411.00640v1)
- OpenAI's `score_model` grader takes exact model snapshot names and `sampling_params` (`seed`, `temperature`, `top_p`, `reasoning_effort`). Reasoning models don't accept `temperature`. Output is clamped to `range`; non-numeric output scores 0. — [OpenAI graders](https://developers.openai.com/api/docs/guides/graders)
- Model graders are "non-deterministic, more expensive than code". — [Anthropic](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents)

### Gaps
- I didn't verify any primary source on verdict caching keys or on judge cost per 1k items.

## 6. Statistics

### Takeaway
Treat an eval as an experiment: report standard errors, cluster them when questions are related, compare models with paired differences, and resample rather than lowering the temperature. Pick pass@k or pass^k depending on whether one success is enough or every run must succeed.

### Cited Findings
- **Standard error and confidence interval** (all from Miller 2024):
  - SE = √(Var(s)/n). For binary scores, SE = √(p(1−p)/n). The 95% CI is mean ± 1.96·SE.
  - Bootstrapping is unnecessary for a simple mean when n is large.
  - Using the Bernoulli formula on fractional scores gives intervals that are too wide.
  
  — [Miller, "Adding Error Bars to Evals"](https://arxiv.org/html/2411.00640v1)
- **Clustered SE:** use it when questions share a passage or are translations of one item. It inflated SE 3.05× on DROP, 1.88× on MGSM and 1.10× on RACE-H. Report the number of clusters. — same source
- **Resampling:** taking K answers per question shrinks within-question variance to σ²/K. For binary scores, K=2 cuts total variance by 1/3 and K=4 by 1/2, with a ceiling of 2/3. Average the K answers per question; don't pool all K·N answers as if they were independent. — same source
- **Comparing two models:** use the paired SE on per-question differences, √(Var(s_A−s_B)/n). With correlation 0.5, this cuts variance by 1/3. Report the difference, SE, CI and correlation. — same source
- **Power:** n = (z_{α/2}+z_β)²·(ω² + σ²_A/K_A + σ²_B/K_B)/δ². Detecting a 3-point difference at 80% power needs about 969 questions. — same source
- **pass@k and pass^k:**
  - pass@k is the chance of at least one success in k tries, so it rises with k. pass^k is the chance that all k tries succeed, so it falls (0.75³ ≈ 42%). — [Anthropic](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents)
  - τ-bench introduced pass^k for reliability; GPT-4o's pass^8 was below 25% in its retail domain. — [τ-bench](https://arxiv.org/abs/2406.12045)
  - The unbiased pass@k estimator is 1 − C(n−c,k)/C(n,k) over n samples, c of them correct. — [Chen et al. 2021](https://arxiv.org/abs/2107.03374)
- **Thresholds and scoring modes:**
  - Capability evals start with low pass rates. Regression evals should sit near 100%. Scoring can be weighted (combined score must reach a threshold), binary (every grader must pass) or a mix. — [Anthropic](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents)
  - Promptfoo computes a weighted average with a per-test `threshold`; a weight of 0 means the assertion must pass but doesn't count toward the score. `assert-set` groups take their own threshold. — [Promptfoo](https://www.promptfoo.dev/docs/configuration/expected-outputs/)

### Gaps
- I did not confirm the exact pass^k estimator formula in τ-bench from the page itself; it is commonly given as C(c,k)/C(n,k).

## 7. Human review

### Takeaway
Humans still define what "correct" means and keep the judge honest. Their labels become few-shot examples and a held-out test set for the judge, and review is repeated after model changes.

### Cited Findings
- **Hamel Husain's process:**
  - One principal domain expert gives pass/fail plus a critique. Start with about 30 examples.
  - Split the labelled data: 10–20% train (few-shot examples), 40–45% dev, 40–45% test.
  - Aim for 30–50 examples per label in each split, and about 100 per failure mode. Below 60 examples, the confidence intervals are too wide to be useful.
  - Repeat after model updates, and sample likely failures plus some random items.
  
  — [Hamel Husain (updated Sep 2026)](https://hamel.dev/blog/posts/llm-judge/)
- **LangSmith "Align Evaluator":** human corrections from an annotation queue are stored automatically as few-shot examples (5 by default). The alignment score is the share of items where judge and human agree. — [LangSmith docs](https://docs.langchain.com/langsmith/create-few-shot-evaluators)
- Once the grading system is stable, occasional human review is usually enough. — [Anthropic](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents)
- LLM judges correlate better with non-expert annotators than with experts, so reported agreement may be inflated. — [Eugene Yan](https://eugeneyan.com/writing/llm-evaluators/)

## Implications for a generic scorer interface

**Inputs a scorer needs:**
- `output`: the actual response, plus an extracted path or field
- optional `reference` (gold answer or schema), `input`/context (the request, retrieved documents) and `candidates` (for pairwise or best-of)
- `criteria`/`rubric`: the text, a per-level description or a binary question, and few-shot examples
- `threshold` and `weight`
- for model-based scorers: a judge spec with a pinned model snapshot, sampling params (seed, temperature or reasoning effort), prompt version, scale or labels, whether to use logprobs, and whether to swap order for pairwise
- run controls: `samples` (K), aggregation (mean, pass@k, pass^k, all/any) and a cluster key

**What a score result should hold:**
- a normalised `score` in [0,1], plus the `raw` value (label, integer or probability distribution)
- `pass` as a boolean
- a verdict of `unknown`/`error`, kept separate from fail: non-numeric judge output should not silently become 0
- `reasoning`/critique text
- `scorer` kind and version, judge model snapshot and prompt hash
- per-sample values and their aggregate
- cost, tokens and latency
- a `cacheKey` (output + scorer config + judge snapshot) so a verdict can be replayed
- an optional human label and override

**Suite-level aggregates:**
- mean ± SE (clustered when clusters are declared), 95% CI, and n and cluster count
- paired difference with its SE when comparing against a baseline
- for each judge: agreement with human labels (TPR, TNR and kappa)

**Design consequences:**
- Deterministic matchers and LLM judges should share one result type. A test then combines them with the same weighted, all-must-pass or mixed modes.
- Running a judge more than once (K samples, or both answer orders) should be a framework concern, not something each judge prompt handles.
