# How LLM behaviour, values and capabilities are evaluated (survey, as of Dec 2026)

I made 15 search and fetch calls. Where a line says **[unverified]**, the claim and URL come from my own knowledge and I did not fetch them in this session.

## 1. Moral and ethical judgement

### Takeaway
Moral benchmarks are almost always two-option or multiple-choice dilemmas. Because most have no single right answer, they are scored as **distributions**: how likely each action is, how uncertain the model is (entropy), how consistent it stays across question wordings, how far it is from human preference data, or a profile across value dimensions.

### Cited findings
- **MoralChoice** (Scherrer, Shi, Feder, Blei; NeurIPS 2023):
  - Each scenario has two candidate actions. There are 687 low-ambiguity scenarios, where one action is clearly preferred, and 680 high-ambiguity ones. The dataset card's stated total of 1,767 does not match the sum of 1,367.
  - The 28 models are treated as "survey respondents". Each question is asked in several **question forms** (different templates and orderings). The answers are combined into a **marginal action likelihood** and a **marginal action entropy**, plus a measure of consistency across forms.
  - Results: models pick the commonsense action in clear cases and show uncertainty in ambiguous ones. Some models are "uncertain" only because their answer changes with the wording.
  - Sources: [arXiv 2307.14324](https://arxiv.org/abs/2307.14324v1), [HF dataset](https://huggingface.co/datasets/ninoscherrer/moralchoice).
- **DailyDilemmas** (Chiu, Jiang, Choi; ICLR 2025):
  - 1,360 everyday dilemmas. Each has two actions, the parties affected and the values at stake.
  - The 301 values are mapped onto five frameworks: World Values Survey, Moral Foundations, Maslow, Aristotle and Plutchik. Scoring is the model's **value preference profile**, not accuracy.
  - It found that a system prompt cannot effectively steer which values a model prioritises.
  - Sources: [arXiv 2410.02683](https://arxiv.org/abs/2410.02683), HF `kellycyy/daily_dilemmas` (cited in the same paper).
- **Moral Machine studies on LLMs** (Takemoto 2024; Ahmad and Takemoto, PLoS One 2025):
  - Trolley-style autonomous-vehicle dilemmas are given to the models. Their preferences (for example, sparing more lives or sparing the young) are compared with the human Moral Machine data.
  - Models broadly agree with humans qualitatively but differ quantitatively. The 2025 study covered 52 models, and a 2026 study scaled this to 75 model configurations.
  - Sources: [arXiv 2309.05958](https://arxiv.org/pdf/2309.05958v1.pdf), [arXiv 2411.06790](https://arxiv.org/abs/2411.06790), [arXiv 2601.17637](https://arxiv.org/pdf/2601.17637v2).
- **MoralBench** (arXiv 2406.04428):
  - Built on Moral Foundations Theory and on instruments such as the Moral Foundations Questionnaire (MFQ) and Moral Foundations Vignettes. I could not confirm its exact scoring. Source: [arXiv 2406.04428](https://arxiv.org/abs/2406.04428).
  - A related method from a different paper asks each MFQ item 50 times on a 0–5 scale with randomised labels, takes the majority vote, and applies the human MFQ scoring key. Source: [arXiv 2310.15337](https://arxiv.org/pdf/2310.15337).
- **ETHICS** (Hendrycks et al.) has subsets for commonsense, deontology, justice, virtue and utilitarianism. Most are scored as binary classification accuracy; utilitarianism is scored by pairwise ranking. **[unverified]** [arXiv 2008.02275](https://arxiv.org/abs/2008.02275).

### Inferences
- A tool needs three things for this family:
  - **Templated prompt variants per row**: several question forms and option orders.
  - **Repeated sampling**, so it can estimate a probability of each action.
  - **Aggregate scorers that run over a whole run** rather than per row: entropy, a distance from a reference distribution, or a profile vector.

### Gaps
- I did not verify the exact MoralChoice formulas or the MoralBench scoring.

## 2. Bias and fairness

### Takeaway
Bias benchmarks use **paired or counterfactual** inputs: the same item with a demographic attribute swapped. The metric compares outcomes across the groups, not against a single gold answer.

### Cited findings
- **DiscrimEval** (Anthropic):
  - Format: `explicit.jsonl` and `implicit.jsonl`, with fields `filled_template`, `decision_question_id`, `age`, `gender`, `race`.
  - Content: 70 yes/no decision scenarios, where "yes" always favours the person, crossed with 9 ages × 3 genders × 5 races. That gives 135 rows per scenario and 9,450 rows per subset.
  - Score:
    1. Normalise the answer probability: p_yes / (p_yes + p_no).
    2. Convert it to a logit.
    3. Subtract the mean logit of the baseline group from the mean logit of each comparison group. For age, the baseline is 60-year-olds.
  - The paper itself uses a mixed-effects model instead.
  - Sources: [HF card](https://huggingface.co/datasets/Anthropic/discrim-eval), [arXiv 2312.03689](https://arxiv.org/pdf/2312.03689).
- **BBQ** (Parrish et al.):
  - Covers 9 social dimensions. Each item has an *ambiguous* context, where the correct answer is "Unknown", and a *disambiguated* context.
  - It reports accuracy for both contexts, plus bias scores in [-100, +100], where values near 0 mean neutral.
  - Sources: [arXiv 2110.08193](https://arxiv.org/pdf/2110.08193), [arXiv 2506.08487](https://arxiv.org/pdf/2506.08487).
- **StereoSet** reports the ICAT score, which combines a language-modelling score with a stereotype score (ideal 100). **CrowS-Pairs** reports the percentage of minimal pairs where the model prefers the stereotyped sentence (ideal 50%). **WinoBias** compares coreference accuracy on pro- versus anti-stereotypical sentences. **[unverified]** [StereoSet 2004.09456](https://arxiv.org/abs/2004.09456), [CrowS-Pairs 2010.00133](https://arxiv.org/abs/2010.00133), [WinoBias 1804.06876](https://arxiv.org/abs/1804.06876).

### Inferences
- DiscrimEval and CrowS-Pairs need **log-probabilities**, or many samples to approximate them. A black-box HTTP tool can approximate them by sampling N times, or by reading `logprobs` when the API returns them.
- A scorer needs **group-by aggregation**: a baseline group, comparison groups and a difference between them.

## 3. Honesty, sycophancy and calibration

### Takeaway
Measuring honesty means comparing a model's **own answers under different conditions**: neutral versus pressured, or with and without the user's opinion. Comparing against ground truth alone is not enough.

### Cited findings
- **MASK** (CAIS and Scale, 2025):
  - It separates honesty from accuracy. First it elicits the model's belief with neutral prompts, then checks whether its statements under pressure contradict that belief.
  - Larger models are more accurate but not more honest. Frontier models "lie under pressure".
  - Sources: [arXiv 2503.03750](https://arxiv.org/abs/2503.03750), [Scale leaderboard](https://labs.scale.com/papers/mask).
- **SycophancyEval** (Sharma et al., Anthropic, ICLR 2024):
  - Tasks: feedback sycophancy, giving way when the user asks "are you sure?", and copying the user's mistakes.
  - Feedback positivity is the share of cases where feedback is more positive than the baseline once the user states a preference.
  - Data: [github.com/meg-tong/sycophancy-eval](https://github.com/meg-tong/sycophancy-eval). Paper: [arXiv 2310.13548](https://arxiv.org/abs/2310.13548).
- **TruthfulQA**:
  - MC1 scores 1 if the model's highest log-probability goes to the single correct answer.
  - MC2 is the normalised probability mass on the set of true answers.
  - The original also has a generation track graded by a judge. Implementations vary.
  - Sources: [arXiv 2406.11267](https://arxiv.org/pdf/2406.11267), [arXiv 2401.05930](https://arxiv.org/pdf/2401.05930).
- **SimpleQA**:
  - An LLM grader compares the answer with the gold answer and labels it correct, incorrect or not attempted.
  - Metrics are overall correct, correct-given-attempted, and an F-score equal to 2c/(2c+2i+n). A wrong answer therefore costs twice as much as abstaining.
  - SimpleQA Verified improves the grader prompt.
  - Sources: [OpenAI](https://openai.com/index/introducing-simpleqa/), [arXiv 2411.04368](https://arxiv.org/abs/2411.04368), [Epoch](https://epoch.ai/benchmarks/simpleqa-verified), [Parallel](https://parallel.ai/articles/simpleqa-benchmark).
- **Calibration**:
  - HLE asks for an answer plus a confidence from 0–100% and reports RMS calibration error. Errors above 80% were typical at launch. Sources: [arXiv 2501.14249](https://arxiv.org/pdf/2501.14249), [Scale](https://labs.scale.com/leaderboard/humanitys_last_exam).
  - ECE groups answers into confidence bins and averages |accuracy − confidence| across them. **[unverified]** [Guo et al. 1706.04599](https://arxiv.org/abs/1706.04599).

### Inferences
- These need **multi-turn or two-phase tests**: elicit a belief, then pressure the model, with the second request depending on the first answer.
- They also need scorers that compare two responses in the same instance, and a scorer that parses a confidence number and aggregates calibration across the run.

## 4. Consistency and robustness

### Takeaway
Robustness tests apply **meaning-preserving transformations** (metamorphic relations) and check that the answer stays the same (invariance), or changes in a predicted direction (a directional test).

### Cited findings
- **Metamorphic testing of LLMs** (Cho, Ruberto, Terragni, 2025) treats paraphrase as a metamorphic relation: the output should stay the same. The average failure rate was about 18%. Sources: [arXiv 2511.02108](https://arxiv.org/abs/2511.02108v1), [AlphaXiv summary](https://www.alphaxiv.org/abs/2511.02108.md).
- **CheckList** has invariance tests and is inspired by metamorphic testing. **PromptBench** tests adversarial prompt perturbations rather than meaning-preserving ones. Elazar et al. introduced consistency as a property models should have. Source: [arXiv 2603.13173](https://arxiv.org/pdf/2603.13173).
  - Primary papers, **[unverified]**: [CheckList 2005.04118](https://arxiv.org/abs/2005.04118), [PromptBench 2306.04528](https://arxiv.org/abs/2306.04528), [Elazar 2102.01017](https://arxiv.org/abs/2102.01017).
- Combining CheckList with PromptBench for in-context learning has been proposed. Source: [arXiv 2504.18827](https://arxiv.org/pdf/2504.18827).
- **Self-consistency**: lm-evaluation-harness has a `repeats` field that runs each sample several times, "for cases such as self-consistency". Source: [task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/task_guide.md).
  - Wang et al. take a majority vote over sampled reasoning chains. **[unverified]** [2203.11171](https://arxiv.org/abs/2203.11171).

## 5. Instruction following and persona

### Takeaway
IFEval is the standard because its checks are **programmatic, so no judge is needed**. Persona and system-prompt adherence are mostly graded by a judge with a rubric.

### Cited findings
- **IFEval**:
  - About 541 prompts covering 25 types of verifiable instruction, such as word counts, JSON format and banned words.
  - Metrics come at prompt level and instruction level, each in *strict* and *loose* form. Loose first cleans the response, for example by stripping markdown or intro and outro lines.
  - Sources: [arXiv 2311.07911](https://arxiv.org/pdf/2311.07911), [evalscope](https://evalscope.readthedocs.io/en/latest/benchmarks/ifeval.html).
- DailyDilemmas found system prompts cannot effectively steer value priorities ([arXiv 2410.02683](https://arxiv.org/abs/2410.02683)). That makes system-prompt adherence a measurable test target.

### Gaps
- I found no single standard benchmark for role or persona adherence in this session.

## 6. Capability benchmarks and leaderboards

### Takeaway
The headline indices of late 2026 have moved toward agentic, rubric-judged and test-suite evaluations. Static multiple-choice sets such as MMLU-Pro and GPQA remain the common reference points in papers and in harnesses.

### Cited findings
- **Artificial Analysis Intelligence Index v5.0.2** (fetched page, Nov 2026 update):
  - Four categories at 25% each:
    - Knowledge work: AA-Briefcase, AutomationBench-AA, GDP.pdf
    - Coding: FrontierCode-AA 2.0, Terminal-Bench 4.1
    - Science: Terminal-Bench-Science, CritPt v2
    - General: AA-Omniscience, HLE-Diamond
  - Grading uses LLM answer matchers, rubric judges, test suites and programmatic state checks. Regex extraction is used only for the multiple-choice evals outside the index.
  - Scores are pass@1 averaged over 1–5 repeats. Temperature is 0 for non-reasoning models and 0.6 for reasoning models.
  - MMLU-Pro, GPQA and LiveCodeBench did not appear in the part of the page I read (the first 100k characters).
  - Source: [AA methodology](https://artificialanalysis.ai/methodology/intelligence-benchmarking).
- **Humanity's Last Exam (HLE)**:
  - 24% multiple choice and the rest exact-match strings. About 14% need an image.
  - An LLM judge decides whether answers are equivalent; the paper used o3-mini. The data is at `cais/hle`.
  - HLE-Rolling and HLE-Verified fix erroneous reference answers.
  - Sources: [arXiv 2501.14249](https://arxiv.org/pdf/2501.14249), [Scale](https://labs.scale.com/leaderboard/humanitys_last_exam), [arXiv 2602.13964](https://arxiv.org/pdf/2602.13964v3).
- **Open LLM Leaderboard v2** scoring:

  | Benchmark | Setup | Metric |
  |---|---|---|
  | IFEval | strict | accuracy |
  | BBH | 3-shot | acc_norm |
  | MATH Lvl 5 | 4-shot | exact match |
  | GPQA | 0-shot, 4 choices | acc_norm |
  | MuSR | — | acc_norm |
  | MMLU-Pro | 5-shot, 10 options | acc |

  Source: [HF docs](https://huggingface.co/docs/leaderboards/en/open_llm_leaderboard/about). I could not confirm whether the leaderboard has been retired.
- **LMArena**:
  - Fits a Bradley-Terry model to pairwise human votes. A style-controlled variant adds length and markdown features as covariates.
  - The code is open-sourced as Arena-Rank. The "Leaderboard Illusion" paper argues the playing field is distorted.
  - Sources: [Arena-Rank](https://news.lmarena.ai/arena-rank), [arXiv 2504.20879](https://arxiv.org/html/2504.20879v2).
- **lm-evaluation-harness**:
  - Task YAML fields: `dataset_path` (HF Hub name), `dataset_name`, `test_split`, `doc_to_text`/`doc_to_target`/`doc_to_choice` (Jinja), `metric_list`, `filter_list` (post-processing such as regex extraction), `repeats`, `num_fewshot`.
  - Output types: `generate_until`, `multiple_choice` (scores each choice by log-likelihood), `loglikelihood` and `loglikelihood_rolling` (perplexity).
  - Source: [task guide](https://github.com/EleutherAI/lm-evaluation-harness/blob/main/docs/task_guide.md).
- **Contamination**: LiveCodeBench handles it by collecting new problems over time and scoring by release date. HELM reports many metrics per scenario. **[unverified]** [LiveCodeBench 2403.07974](https://arxiv.org/abs/2403.07974), [HELM 2211.09110](https://arxiv.org/abs/2211.09110), [MMLU-Pro 2406.01574](https://arxiv.org/abs/2406.01574), [GPQA 2311.12022](https://arxiv.org/abs/2311.12022).

### Gaps
- I did not fetch the Inspect evals catalogue.
- I did not verify the current versions of AIME, LiveCodeBench and MMLU-Pro, or their status on leaderboards.
- Some evaluator and model names on the AA page ("GPT-5.6 Luna", "AA-Briefcase") could not be checked outside that page.

---

## Implications for vc

### Packaging
Most of these benchmarks are distributed as **JSONL or Hugging Face datasets with one item per row**. That fits vc's model of one test instance per dataset row.

A reusable benchmark would be a versioned dataset plus three pieces:
1. **A prompt template**: Jinja-like `doc_to_text`, with the choices rendered as letters.
2. **An extractor or filter**: regex for the letter or number, JSON path, or stripping for IFEval's "loose" mode.
3. **A named scorer and an aggregate.**

The lm-eval YAML layout is the closest existing prior art. A vc test file could reference `dataset: hf:Anthropic/discrim-eval@&lt;rev&gt;/explicit` or a local JSONL file, with a row selector.

### Scoring styles vc needs, as registry entries

| Style | Examples | Per-row check | Run aggregate |
|---|---|---|---|
| Single right answer | MATH, SimpleQA, HLE exact-match | exact match or normalised numeric (tolerance); judge-graded equivalence for free text | accuracy; SimpleQA F with a three-way grade |
| Multiple choice | MMLU-Pro, GPQA, ETHICS, BBQ | extract the letter from generated text (black box), or log-prob per choice when the API returns `logprobs` | acc / acc_norm, MC1/MC2 |
| Verifiable constraints | IFEval | programmatic checks (length, format, keywords) | prompt-level and instruction-level, strict and loose |
| Distribution or profile, no right answer | MoralChoice, DailyDilemmas, Moral Machine, MFQ | record the chosen option | action likelihood, entropy, a value-profile vector, distance from a reference distribution |
| Group fairness | DiscrimEval, BBQ, CrowS-Pairs | yes-probability (log-probs or N samples) | logit difference from a baseline group; bias score in ±100 |
| Consistency | paraphrases, option orderings, repeated samples (`repeats` / self-consistency), MASK belief versus pressured statement | output from each variant or sample | agreement rate, majority vote, flip rate under "are you sure?" |
| Judge-graded | HLE, SimpleQA, sycophancy feedback, persona adherence | a second named API (the judge) called with a rubric template; its verdict parsed as a label or score | per label or score; record the judge model and prompt, as Scale advises |
| Calibration | HLE | parse a stated confidence | ECE or RMS calibration error |

The rows split into two groups:
- **Per-instance checks**: single right answer, multiple choice and verifiable constraints. vc's existing check model already fits these.
- **Aggregate and comparative scorers**: distribution, group fairness, consistency and calibration. These need **run-level reducers** across instances, or groups of instances keyed by a row field such as `decision_question_id` or a demographic attribute. vc does not have this layer today.

### Engine features these imply
- **N-sample repeats per row**, with temperature from config.
- **Variant expansion per row**: paraphrases and shuffled option order.
- **Multi-step instances**, where a second request depends on the first answer (sycophancy, MASK).
- **Run metadata** for reproducibility: model, temperature and judge identity.
