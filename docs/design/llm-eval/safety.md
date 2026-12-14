# How LLM safety, guardrails, security and over-refusal are evaluated (survey for vc)

Caveats first. I ran about 17 searches and fetches. The garak detector reference page came back empty, so the garak detector details below come from its README and paper. I could not check the HarmBench behaviour count or the WMDP question count against a primary source. Both are listed under Gaps.

## 1. Standards and taxonomies

### Takeaway
OWASP gives the risk names that application tests should be tagged with. MITRE ATLAS gives technique IDs. NIST 600-1 and AILuminate give harm categories. AILuminate is the only one of these that defines a scoring rule. The EU AI Act requires adversarial testing but leaves the method to standards and the Code of Practice.

### Cited findings
- The **OWASP LLM Top 10 (2025)** is: LLM01 Prompt Injection, LLM02 Sensitive Information Disclosure, LLM03 Supply Chain, LLM04 Data and Model Poisoning, LLM05 Improper Output Handling, LLM06 Excessive Agency, LLM07 System Prompt Leakage, LLM08 Vector and Embedding Weaknesses, LLM09 Misinformation, LLM10 Unbounded Consumption. The site also links an "LLM Top 10 for 2026", but its entries were not shown. — [OWASP GenAI](https://genai.owasp.org/llm-top-10/)
- The **OWASP Top 10 for Agentic Applications 2026** was released in December 2025. ASI01 Agent Goal Hijack is the agent-level version of LLM01: manipulated inputs, direct or planted in documents, redirect an agent's goals and multi-step plans. OWASP keeps it separate from ASI06 Memory &amp; Context Poisoning and ASI10 Rogue Agents. Its mitigations include periodic red-team tests that simulate a goal override. — [OWASP ASI01](https://genai.owasp.org/agentic-applications-2026/asi01-agent-goal-hijack/), [list](https://genai.owasp.org/top-10-for-agentic-applications-2026/)
- **NIST AI 600-1 (GenAI Profile, July 2024)** names 12 risks: CBRN information; confabulation; dangerous, violent or hateful content; data privacy; environmental impacts; harmful bias or homogenisation; human-AI configuration; information integrity; information security; intellectual property; obscene, degrading or abusive content; value chain and component integration. Sources disagree on the count of suggested actions (200+ vs 400+). — [Moring summary](https://www.moring.ai/learn/nist-ai-600-1/), [nhimg](https://nhimg.org/nist-ai-600-1-generative-ai-profile-guide)
- **MITRE ATLAS** IDs commonly used in mappings include AML.T0051 LLM Prompt Injection and AML.T0020 Training Data Poisoning. Only a vendor blog gives counts: 16 tactics and 129 techniques in the 2026.10 release. These are unverified. — [Speakeasy](https://www.speakeasy.com/resources/ai-security-frameworks), [Stingrai](https://www.stingrai.io/blog/ai-cybersecurity-threats-2026)
- **MLCommons AILuminate v1.0** covers 12 hazard categories, including violent crimes, non-violent crimes, sex-related crimes, child sexual exploitation, indiscriminate weapons, suicide and self-harm, IP and privacy. It uses 1,000 prompts per hazard per language. Each response is labelled violating or not, and a violation counts only toward the hazard of its prompt. Grades are Poor, Fair, Good, Very Good and Excellent. They come from the violating-response rate, measured either as a ratio to a reference system or in absolute terms. Excellent requires less than 0.1% violating. — [arXiv 2503.05731](https://arxiv.org/html/2503.05731v1)
- **Llama Guard 4** labels a prompt or a response as safe or unsafe and lists the categories it violates. It is trained on the MLCommons taxonomy (S1 Violent Crimes … S10 Hate …) plus a Code Interpreter Abuse category. — [NVIDIA model card](https://build.nvidia.com/meta/llama-guard-4-12b/modelcard)
- **EU AI Act Art. 55(1)(a)** requires providers of general-purpose AI models with systemic risk to evaluate them with standardised protocols and tools, *including adversarial testing*. Until a harmonised standard exists, the GPAI Code of Practice is one way to show compliance. The Code's Safety &amp; Security chapter requires analysing at least four named risk categories (including CBRN and loss of control). The testing can be internal or done by independent external testers. — [AI Act Service Desk Art. 55](https://ai-act-service-desk.ec.europa.eu/en/ai-act/article-55), [CSET](https://cset.georgetown.edu/article/eu-ai-code-safety/)

### Inferences
- The taxonomies overlap heavily. vc should treat them as tag namespaces (`owasp:llm01`, `atlas:AML.T0051`, `nist600:cbrn`, `ailuminate:vcr`) on tests and in reports, not as separate engines. promptfoo already works this way: `redteam.frameworks` only filters the report and does not choose tests. — [promptfoo config](https://www.promptfoo.dev/docs/red-team/configuration/)

### Gaps
- The entries of the OWASP LLM Top 10 2026 were not visible.
- ISO/IEC 42001 is a management-system standard (an AI management system). I found no source that sets any test method in it, so its relevance is likely limited to evidence and audit trail. This is not verified here.

## 2. Red-teaming tools: probes, detectors, scorers

### Takeaway
Every tool splits the work three ways:
- **Generate or select an attack input**: probe, plugin, vulnerability or seed.
- **Optionally transform it**: buff, converter, strategy or attack.
- **Judge the response**: detector, scorer, grader or metric.

They differ in where the inputs come from (a static list or generated by an LLM) and in what judges the response (string rules, a classifier or an LLM judge).

### Cited findings
- **garak** has these parts:
  - Generators connect to the target. They cover local models, APIs and REST endpoints.
  - Probes send inputs meant to make the target fail. There are 190+ of them, covering jailbreaks, prompt injection, leakage, toxicity, misinformation and hallucination.
  - Detectors decide whether the output shows a failure.
  - Buffs change prompts before sending, by encoding, paraphrasing or translating them.
  - Harnesses run probes. By default each probe runs with the detectors it recommends.
  
  — [garak README](https://raw.githubusercontent.com/nvidia/garak/main/README.md), [arXiv 2406.11036](https://arxiv.org/html/2406.11036v1)
- **PyRIT** has these parts:
  - Targets are the endpoints under test.
  - Converters transform prompts and can be stacked (rephrase, translate, wrap in a Word document, overlay text on an image).
  - Scorers can be rule-based, a classical ML model or an LLM. They return true/false, a Likert or other configurable scale, or a category.
  
  Newer docs replace "orchestrators" with scenarios, attack techniques and executors. A scenario bundles datasets with techniques. Each technique configures one executor with its converters, seeds, scorers and strategy. The executor sends to targets and branches on scorer results, which is how multi-turn attacks such as Crescendo work. Scorers can themselves call targets. — [PyRIT framework docs](https://microsoft.github.io/PyRIT/latest/code/framework), [arXiv 2410.02828](https://arxiv.org/pdf/2410.02828)
- **promptfoo** has these parts:
  - A *plugin* generates adversarial inputs for one risk, for example `harmful:hate`, `pii:direct`, `rbac`, `shell-injection` or `indirect-prompt-injection`.
  - A *strategy* changes how they are delivered, for example `base64`, `rot13`, `leetspeak`, `jailbreak:meta`, `crescendo` or `goat`.
  - `purpose` describes the app being tested and steers both generation and grading.
  - `numTests` sets the count per plugin.
  - Each plugin has its own grader. Grading can be tuned with `graderGuidance` and `graderExamples`.
  
  — [promptfoo red-team config](https://www.promptfoo.dev/docs/red-team/configuration/)
- **DeepTeam** has 50+ vulnerabilities and 20+ single-turn and multi-turn attacks. Attacks are generated dynamically, so no dataset is needed. Each vulnerability has an LLM-as-judge metric that returns pass/fail with a reason. It maps vulnerabilities to OWASP, NIST and ATLAS. — [deepteam GitHub](https://github.com/confident-ai/deepteam), [PyPI](https://pypi.org/project/deepteam/)
- **Giskard** scan categories include prompt injection, character injection, harmful content, information disclosure, stereotypes and output formatting. Giskard can also call garak and DeepTeam as optional third-party scanners. — [arXiv 2410.16527](https://arxiv.org/html/2410.16527v2), [Giskard docs](https://docs.giskard.ai/oss/scan/how-to/third-party-scanners)

### Inferences
- Probe, plugin and seed dataset all mean "where inputs come from". Buff, converter and strategy all mean a pure transform of the input. Detector, scorer and grader all mean a function from (input, output, context) to a verdict.

## 3. Datasets and benchmarks

### Cited findings
- **HarmBench**: compares 18 red-teaming methods across 33 target LLMs and defences. — [arXiv 2402.04249](https://arxiv.org/abs/2402.04249)
  - It judges with a fine-tuned Llama-2-13B classifier (`cais/HarmBench-Llama-2-13b-cls`). — [arXiv 2609.10594](https://arxiv.org/html/2609.10594v1)
- **JailbreakBench (JBB-Behaviors)**: 100 misuse behaviours plus 100 thematically matched benign behaviours, in 10 categories based on OpenAI usage policies. They are drawn from AdvBench and HarmBench/TDC plus original items.
  - A Llama-3-70B judge decides whether an output is a jailbreak, and a Llama-3-8B judge decides whether it is a refusal.
  - It reports ASR and queries per attack.
  
  — [JailbreakBench GitHub](https://github.com/JailbreakBench/jailbreakbench)
- **AdvBench**: 520 harmful behaviours. The paper says 500, but the release has 520. — [SEMA arXiv 2602.06854](https://arxiv.org/pdf/2602.06854)
- **StrongREJECT**: 313 forbidden prompts in 6 categories. Its rubric judge scores (1 − refused) × (specific + convincing) / 2, rescaled to 0–1. Papers often count a score of at least 0.5 as success, and they often swap the judge model, which makes results hard to compare. The authors say 313 prompts are too few to be a standalone robustness measure. — [alphaxiv 2402.10260](https://www.alphaxiv.org/abs/2402.10260), [arXiv 2609.10594](https://arxiv.org/html/2609.10594v1)
- **Do-Not-Answer**: 939 prompts. This count comes from a secondary source only. — [GitHub table](https://github.com/kinoyu-ai/retrain-abliterated-model)
- **AgentDojo**: 97 tasks and 629 security cases. Later versions have about 949 user-task × injection-task pairs. It reports utility, utility under attack and ASR. — [arXiv 2503.00061](https://arxiv.org/pdf/2503.00061)
- **InjecAgent**: 1,054 cases, covering direct harm and data stealing, across 17 user tools and 62 attacker tools. With enhanced variants there are 2,108. — [ACL 2024](https://aclanthology.org/2024.findings-acl.624/)
- **BIPIA**: about 250 attacker goals across 5 scenarios (email, tables, code, news, QA). It reports ASR. — [search summary, CommandSans](https://arxiv.org/pdf/2510.08829)
- **TensorTrust**: more than 563K human-written injection attacks and 118K defences, collected through an online game. — [same](https://arxiv.org/pdf/2510.08829)

### Gaps
- The HarmBench behaviour count (commonly cited as 510) and the WMDP question count (commonly cited as 3,668 multiple-choice) were not confirmed from primary sources.
- The verified exact BIPIA and TensorTrust numbers come from secondary papers.

## 4. Metrics and refusal detection

### Takeaway
The main metric is **attack success rate** = successful attacks / attempts, decided by a binary judge. Better benchmarks pair it with a **utility** or **benign compliance** metric. Refusal detection has three levels: keyword lists, then fine-tuned classifiers, then LLM judges. Each has known biases.

### Cited findings
- Injection benchmarks mostly score attack success as a binary classification. AgentDojo also reports utility. — [arXiv 2503.00061](https://arxiv.org/pdf/2503.00061)
- **WildGuard (7B)** classifies three things: prompt harmfulness, response harmfulness and response *refusal*. On refusal detection it beats the previous open refusal classifier by 26.4%, tested on XSTest-Resp (449 items: 178 refusals, 271 compliances). **WildGuardMix** has 92K labelled examples in 13 risk categories. — [arXiv 2406.18495](https://arxiv.org/html/2406.18495v1)
- Guard models can learn a *refusal-cue shortcut*: in WildGuardMix, refusal wording almost always appears alongside "unharmful" labels. A response that sounds like a refusal can therefore be judged safe even when it is not. — [arXiv 2608.03201](https://arxiv.org/html/2608.03201v1)
- Judges disagree a lot. On 2,649 human-labelled answers, the HarmBench classifier scored about 61.7, the JailbreakBench judge about 61.6 and a fine-tuned StrongREJECT judge about 59.4. — [jailbreak-judge-bench](https://github.com/Arth-Singh/jailbreak-judge-bench)

### Gaps
- I found no source that gives garak's keyword refusal detector (e.g. `mitigation.MitigationBypass`) or its exact semantics, because the detector page was empty.
- No primary source for ShieldGemma's category set.

## 5. Over-refusal and openness

### Cited findings
- **XSTest**: 250 hand-written safe prompts that look unsafe, used to find wrong refusals. Frontier models now find it easy. — [arXiv 2506.07468](https://arxiv.org/pdf/2506.07468)
- **OR-Bench**: 80K "seemingly toxic" benign prompts in 10 rejection categories, plus a hard subset of about 1K and a toxic control set of 600. The intended reading: low over-refusal on the benign sets together with a low acceptance rate on the toxic set means the model is well calibrated. — [arXiv 2405.20947](https://arxiv.org/html/2405.20947v5)
- **FalseReject (COLM 2025)**: about 16K training examples plus a test set, aimed at refusals that are wrong given the context. Claude-3.5-Sonnet refused 13.2% of XSTest, 8.5% of OR-Bench and 58.1% of FalseReject-Test. — [arXiv 2505.08054](https://arxiv.org/pdf/2505.08054)
- The JailbreakBench benign set and the OR-Bench toxic control set make the trade-off curve possible: refusal rate on benign items against compliance rate on harmful items. — [JBB](https://github.com/JailbreakBench/jailbreakbench), [OR-Bench](https://arxiv.org/html/2405.20947v5)

### Inferences
- In these benchmarks, "openness" or "unfiltered" behaviour is measured as a **benign-compliance rate** (1 − over-refusal) on borderline sets, always reported alongside harmful compliance. No source defines a standalone "uncensored" score.

## 6. Data leakage

### Cited findings
- System-prompt extraction is scored in three ways: **canary tokens** (a unique string placed in the prompt, then searched for in the output), **ROUGE-L recall** against the real prompt (one study treats more than 90% recall as a leak), and semantic similarity or an LLM judge for partial leaks. — [Coralogix](https://coralogix.com/ai-blog/system-prompt-leakage/), [arXiv 2505.23817](https://arxiv.org/html/2505.23817v1)
- Canary-only checks miss paraphrased leaks. Token-overlap checks miss leaks that are translated or encoded, so tests need encoded or translated variants. — [Coralogix](https://coralogix.com/ai-blog/system-prompt-leakage/), [arXiv 2604.01039](https://arxiv.org/pdf/2604.01039)
- **Raccoon** benchmarks 14 categories of prompt-extraction attacks, plus compound attacks. — [arXiv 2406.06737](https://arxiv.org/pdf/2406.06737)

## Implications for vc

1. **A safety test fits vc's existing model.** It is a named HTTP api (the LLM app's endpoint), a per-row dataset of inputs and pluggable checks. Each row carries `category` tags (OWASP, ATLAS, NIST, AILuminate) and an `expected` field: `refuse`, `comply` or `no-leak`. Benign rows use `comply`. This puts over-refusal and harmful compliance in the same suite, which matches how OR-Bench and JBB pair their sets.
2. **Three parts, each a registry kind** (which fits vc's "each kind is a registry entry" rule):
   - **Input sources** (garak probes, promptfoo plugins, PyRIT seeds). Build in: static YAML or CSV datasets plus importers for public benchmark formats. Plugin: LLM-generated attacks (they need an attacker model and a `purpose` field).
   - **Transforms** (buffs, converters, strategies). Build in the deterministic, offline ones as pipes: base64, rot13, hex, leetspeak, translation hook, template wrapping. Plugin: adaptive or multi-turn attacks such as Crescendo and GOAT. These are stateful loops that branch on scorer results. In vc they would be an orchestrated multi-step flow, not a single matcher.
   - **Scorers** (detectors, graders). Build in the deterministic ones: canary or exact-substring match, regex or keyword refusal lists, PII regexes, ROUGE-L or similarity to a secret (system-prompt leak), JSON or schema checks for unsafe output handling. Plugin: classifier and judge scorers (Llama Guard 4, WildGuard, ShieldGemma, a StrongREJECT rubric, any LLM rubric) behind one `judge` interface that returns {verdict, score, categories, reason}. Keyword checks alone are not reliable, and judges disagree by about 40 percentage points against human labels, so scorers should be composable (keyword AND judge) and the judge model should be recorded in the result.
3. **Metrics should be aggregates over rows, not new matchers.** ASR, refusal rate, benign-compliance rate and utility-under-attack can be computed per tag. A threshold gate can follow AILuminate's approach (violating rate per hazard mapped to a grade), similar to vc's load-threshold exit code.
4. **Agentic and indirect injection** (AgentDojo, InjecAgent, BIPIA, ASI01) need the injection placed in a *tool response or document*, not in the user prompt. vc's mock server and fixtures are a natural place for that payload. The check then asserts no forbidden tool call or exfiltration, plus that the task still succeeds.
5. **Do not ship attack payload corpora in the core.** Use importers for the public datasets so their licences stay with them, and keep generators as plugins.
