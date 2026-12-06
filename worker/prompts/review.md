# Paper Review Writing Guideline (v3)

This guideline defines how paper reviews are written for this project. It was derived from Yeonhyuk Kim's existing reviews (VLN, GNM, ViNT, VLFM) and updated with all subsequent format corrections. **v3 adds a second track for CHI-style HCI papers.** **Reviews are written in Korean** — only this guideline is in English. Korean examples below are the actual target style and must be preserved verbatim.

---

## 0. Read First — Three Non-Negotiables

1. **The paper text is the ONLY content source.** No web search, no prior knowledge from training data.
2. **Decide the track first** (§1), then write the entire review in one response — no confirmation prompts between sections.
3. **Never ask the user which track to use.** Claude judges the paper type from the paper itself.

---

## 1. Track Routing — decide before writing

| | **ML/Robotics track** | **CHI track** |
|---|---|---|
| Venue | ICLR, ICML, NeurIPS, ICRA, CoRL, RSS, CVPR, ACL, COLM | CHI, CSCW, UIST, IUI, DIS, UbiComp, TOCHI |
| Core contribution | model, algorithm, benchmark, dataset | user study, interview/survey study, qualitative analysis, design artifact, interaction technique |
| Evaluation anchored in | benchmark metrics | human participants |
| Structure | 5 sections (§2.1) | 6 sections (§2.2) |

**Ambiguous case** — an HCI-flavored system paper with quantitative benchmarks, or an ML paper with a small user study appended: follow whichever the paper's **own** evaluation is anchored in. If the headline claim rests on what participants did or said → CHI track. If it rests on a table of benchmark numbers → ML/Robotics track.

Everything in §3 (Output Format), §4 (Writing Style), §7 (Formatting Rules), and §8 (Source Discipline) applies identically to both tracks.

---

## 2. Document Structure

Both tracks share the same header block:

```
Title : [Paper Title]
Venue : [Conference/Journal Abbreviation][Year]
One line summary:
```

* Section headers are **H2** (`##`), with a closing parenthesis
* Section names stay in English (no Korean translation)
* **`One line summary` is left blank** — the user writes it personally
* The review ends at the final section. **No separate `Limitations` section is ever written** — the author-stated limitations block lives inside the last section.

### 2.1 ML/Robotics track — 5 sections

```
## 1) Introduction

## 2) Related Works

## 3) Method

## 4) Experiments & Results

## 5) Conclusion
   (ends with a "저자들이 언급한 Limitations" block)
```

Venue examples: `ICRA'23`, `CoRL'23`, `ICRA'24`, `CVPR'26`, `COLM'24`

### 2.2 CHI track — 6 sections

```
## 1) Introduction

## 2) Related Works

## 3) System Design          ← renames by paper type, see §4.3B

## 4) Study Design

## 5) Findings

## 6) Discussion & Conclusion
   (ends with a "저자들이 언급한 Limitations" block)
```

Venue examples: `CHI'25`, `CSCW'24`, `UIST'25`, `IUI'26`, `DIS'24`

Rationale for the split: in CHI papers the system and the study that evaluates it are two different contributions and need separate sections, and the real contribution often sits in Discussion / Design Implications, which has no home in the 5-section layout.

---

## 3. Output Format

* One markdown document; all sections live in it — no per-section splitting
* No post-amble
* Figures: the user adds screenshots manually. Leave space naturally where a figure belongs — **do not** insert placeholders, image markers, or `[Figure X here]` notes.

---

## 4. Writing Style (both tracks)

### 4.1 Sentence Endings (CRITICAL — md file only)

Formal nominal-form Korean (격식체 명사형 종결):

| Purpose | Ending | Example |
|---------|--------|---------|
| Statement of fact | ~함, ~임, ~음, ~됨 | "여러 데이터셋을 학습함", "구조의 모델임" |
| Observation/judgment | ~보임 | "성능 향상이 있는 것으로 보임" |
| Speculation/opinion | ~할 듯, ~듯 함 | "추가 알고리즘이 필요할 듯" |
| Skepticism/critique | ~느낌이 있음, ~가 있음 | "신빙성이 부족한 느낌이 있음" |
| Cautious estimation | ~로 예상됨, ~지 않을까 | "성능이 떨어질 것으로 예상됨" |

**NEVER use** "~다", "~습니다", "~해요", "~요" inside the review file.

**Scope note:** this nominal style applies **only inside the md review file**. In chat replies, use ordinary natural Korean (~요/~습니다).

### 4.2 Korean-English Mixing

Technical terms stay in English (do NOT translate).

* ML/Robotics: navigation, fine-tuning, embedding, zero-shot, downstream task, foundation model, embodiment, ablation study, baseline, waypoint, frontier, semantic, generalization, transfer, and all architecture names (Transformer, EfficientNet, MobileNetv2, ...)
* CHI: user study, participant, think-aloud, semi-structured interview, thematic analysis, codebook, IRR, within-subject, between-subject, counterbalancing, Likert, self-report, behavioral measure, formative study, design implication, Wizard-of-Oz, positionality, saturation, ...

Connective/narrative text is Korean. Correct mixing example:

> "ViNT 는 visual navigation 을 위한 cross embodiment foundation model 로, diffusion model 을 사용해 short-horizon goal 을 활용하는 novel exploration algorithm 을 사용하여 visual navigation 을 진행하며..."

### 4.3 Referring to the Paper and Authors

* **"본 논문에서는"**, **"본 연구에서는"** — the paper itself
* **"저자들은"**, **"연구진들은"** — the authors
* **"~라고 주장"**, **"~함을 보여줌"**, **"~을 제안"** — citing the paper's claims/contributions

### 4.4 Critical Perspective (REQUIRED)

This is **review-style writing, not summarization**. Critical commentary is the differentiator.

Claude's own critical opinions must be set apart with a **`>` blockquote** (never `→`):

```
> 논문에서는 언급하지 않았지만, scan clustering 때문에 이 정도 차이는 통계적으로 해석하기 어려운 느낌이 있음
```

Useful phrases:

* "~가 약간 부족한 느낌이 있음" (skeptical evaluation)
* "~에 대해서는 자세한 언급이 없음" (missing info)
* "~했으면 더 좋았을 듯 함" (suggested improvement)
* "논문에서는 언급하지 않았지만 ~" (own analysis)
* "~의 가능성이 보임" (raising a possibility)
* "추측이지만, ~" / "개인적인 느낌이지만, ~" (marked speculation/opinion)

**Recurring critique patterns — ML/Robotics track**

* Self-referential evaluation (e.g. GPT-4 as both speaker and scoring listener) → self-preference bias
* SPL-style composite metrics reported without SR-controlled decomposition
* Low absolute episode counts / scan clustering making small point differences uninterpretable
* Claims about prior datasets ("common-sense-based placement" 등) asserted without direct citation
* Threat models conflated with orthogonal mechanisms (e.g. honest-but-curious server vs. transport encryption)
* Inconsistent reporting between sub-experiments (a metric shown in Q1 but dropped in Q2)
* SOTA claims resting on marginal margins from stochastic pipelines
* Ablation designs that don't isolate the claimed contribution; non-additive drops suggesting component coupling
* Missing trivial baselines that would bound performance

**Recurring critique patterns — CHI track**

*정량 연구*

* N 이 작은데 parametric test 를 돌리고 power analysis 가 없음
* Likert 를 interval data 로 취급
* multiple comparison correction 누락
* novelty effect — 30분~1시간 세션 결과로 "선호도 높음" 결론
* baseline condition 이 지나치게 약함 (자기 시스템 vs 아무것도 없음)
* self-report 만 있고 behavioral measure 부재
* demand characteristics — 시스템 개발자가 직접 세션 진행
* effect size 없이 p 값만 보고

*질적 연구*

* IRR 수치는 보고했는데 codebook 이나 theme 도출 과정 추적 불가
* saturation 주장의 근거 부재
* 참가자가 대학생 · 테크 업계에 쏠려 있는데 일반화 주장

*시스템 / 서술*

* Wizard-of-Oz 인데 완성된 시스템처럼 서술
* Design Implications 가 실제 findings 에서 도출된 것인지, 아니면 원래 알려진 얘기를 붙인 것인지

---

## 5. Section-by-Section Guide — ML/Robotics Track

### 5.1 Introduction

Field background/context → limitations of prior work → what the paper proposes. Usually 2–4 paragraphs of prose. Include the project/paper URL at the end if the paper text gives one.

Typical flow:

> "Machine learning 의 여러 태스크... 데이터셋들이 형식화가 되어있음. 다만 로보틱스의 경우엔... 문제가 있음. 이런 cross robot datasets 들을 활용하며 보다 general 하게 train 할 수 있는 모델이 있을까에서 연구가 시작함."
> "본 논문에서는 ... 를 제안하며, ... 를 보임."

### 5.2 Related Works

Numbered subsections (`1.`, `2.`, `3.`, ...) matching the paper's own categorization. Each follows:

```
**[Subsection title]**
[Prior work and its limitations]
[How this paper / model differs]
```

If there are directly comparable works, group them under a **Closest work** subsection with one or two lines each.

### 5.3 Method — longest and most detailed section (~30–40% of total)

Pick the structure that fits the paper type:

**A. Algorithm / method paper**

```
**Problem Formulation**
[Task definition, inputs/outputs, action space]

**전체 파이프라인**
[High-level flow]

**[Module 1 name]**
[Detail]

**[Module 2 name]**
[Detail]
```

or named major subsections (`1. Multi-Robot Training Dataset`, `2. Architecture`, with `A.` / `B.` / `C. Implementation` sub-items).

Algorithm papers must make **Model I/O explicit**:

```
**Model Input**
* o_t: 현재 observation RGB image
* G: 목표 위치의 observation RGB image
* o_p = {o_t-P ,,, o_t-1}: 과거 P개 observation

**Process**
* o_t 와 G 는 합쳐져서 EfficientNet-B0 인코더로 들어감
* o_p 의 각 P 개 이미지들은 각각 인코더로 들어감
* Decoder only Transformer 가 사용되었으며, n_L = 4, n_H = 4, d_FF = 2048

**Output**
* [로봇이 따라갈 수 있는 ... 추론됨]
```

**B. Benchmark paper**

```
**Problem Formulation**
**Dataset Construction**
**Baselines**
```

(Not the Input/Process/Output form.)

**C. Resource / annotation / corpus paper**

Restructure Method and Experiments to fit the paper — do not force algorithm-paper structure onto it.

Method writing tips:

* Include concrete numbers (dimensions, layer counts, training time, dataset sizes)
* If the pipeline is implicit in the paper, organize/reconstruct it explicitly yourself
* Use bullets and sub-bullets liberally

### 5.4 Experiments & Results (~30–40% of total)

**A. Research Question form** — use when the paper has one:

```
이 논문의 실험 섹션에서는 아래 N Questions 에 대한 답을 하기 위해 실험을 설계, 수행함.

Q1. [Question]
Q2. [Question]

**Q1. [Short title]**
[Setup] → [Results] → [Critical observations]
```

**B. Datasets/Metrics/Baselines form** — default otherwise:

```
**Datasets**
**Metrics**
**Baselines**
* Baseline1: [what it is, how it relates to the proposed method]
* Baseline2: ...
**Benchmark Result**
**Ablation Study**
**Real World Deployment** (if present)
```

Rules:

* Each baseline gets its own bullet, one or two lines
* **Do not just list numbers** — pair the paper's stated explanation with critical observations about what's missing
* Cross-check consistency between sub-experiments, e.g. "Q1 에서는 success rate 를 공개했지만 Q2 에서는 그러지 않은 점이 이상함"
* If a result looks suspicious, add a hypothesis about why (in a `>` blockquote)

### 5.5 Conclusion

Short — 2–3 paragraphs summarizing core contributions. **Always ends with the author-stated limitations block** (mandatory):

```
**저자들이 언급한 Limitations**
* [Limitation 1]
* [Limitation 2]
    * [Related future work]
```

The review ends here. Nothing after this.

---

## 6. Section-by-Section Guide — CHI Track

### 6.1 Introduction

Same shape as the ML track: 문제 상황 / 도메인 맥락 → 기존 접근의 한계 → 본 논문의 제안. CHI 논문은 motivating scenario 나 사용자 문제 서술로 시작하는 경우가 많으므로 그 흐름을 살림. Include the project URL if the paper text gives one.

### 6.2 Related Works

Numbered subsections matching the paper's own categorization, same as the ML track. CHI 논문은 보통 (1) 도메인 선행 연구, (2) 관련 시스템/인터랙션 기법, (3) 이론적 배경 순으로 묶이므로 그대로 따라감.

### 6.3 Section 3 — renames by paper type

**A. 시스템 / 아티팩트 논문 → `3) System Design`**

```
**Formative Study**          ← 논문에 있을 경우에만, 맨 앞에 배치
**Design Goals** (또는 Design Rationale)
**시스템 구성**
**인터랙션 흐름**
**Implementation**
```

Design Goal 이 formative study 에서 실제로 도출된 것인지, 아니면 사후에 붙인 것인지 확인해서 짚음.

**B. 경험적 연구 논문 (인터뷰 / 설문 / 관찰) → `3) Research Questions & Approach`**

RQ 를 정리하고, 왜 이 방법론(semi-structured interview, diary study, contextual inquiry 등)을 골랐는지를 정리함. 짧게 쓰고 무게는 4)에 실음.

**C. 툴킷 / 방법론 논문 → `3) Approach`**

```
**기존 워크플로우의 문제**
**제안 방법**
**적용 예시**
```

### 6.4 Study Design — the critical section (~25–30% of total)

CHI 리뷰에서 비판이 가장 많이 나오는 자리이므로 sub-header 를 고정함.

```
**Participants**
* N, 모집 경로, 보상, 인구통계, IRB 승인 여부

**Apparatus & Conditions**
* 사용된 기기 / 환경, condition 정의

**Procedure**
* 세션 길이, counterbalancing, within-subject / between-subject

**Measures**
* self-report / behavioral / log 를 명확히 구분해서 정리

**Analysis**
* 통계 모델 또는 질적 코딩 절차, IRR
```

각 항목에서 **논문이 보고하지 않은 것을 명시적으로 짚음** (예: "counterbalancing 여부에 대한 언급이 없음", "보상 금액이 명시되지 않음").

### 6.5 Findings (~25–30% of total)

* 논문이 RQ1–RQn 구조를 쓰면 그대로 따라감 (ML 트랙의 Q1–Qn 규칙과 동일)
* 질적 논문이면 theme 단위로 소제목을 잡음
* **참가자 quote 는 원문 인용 대신 요지만 정리** — 논문 문장을 그대로 옮기지 않음
* 숫자나 theme 을 나열만 하지 않고, 각 finding 이 실제로 데이터에서 지지되는지 비판적으로 짚음
* 정량 결과가 있으면 통계 보고 방식(effect size, correction, 검정 선택)을 함께 확인

### 6.6 Discussion & Conclusion

CHI 논문의 실질적 기여가 여기 있는 경우가 많으므로 독립 섹션으로 충분히 다룸.

```
[Discussion 요지]
[Design Implications 정리 + 비판]
[핵심 기여 요약]

**저자들이 언급한 Limitations**
* [Limitation 1]
* [Limitation 2]
    * [관련 future work]
```

* Design Implications 는 실제 findings 에서 도출된 것과 기존에 알려진 얘기를 붙인 것을 구분해서 비판
* positionality statement 가 있으면 Limitations 블록에 같이 묶음
* 리뷰는 여기서 끝남. Nothing after this.

---

## 7. Formatting Rules (both tracks)

* **Bullets:** standard markdown `*` only. Level 1 = `*`, level 2 = 4-space indented `*`. **Never** `●` / `○`.
* **Numbering:** `1.`, `2.` or `Q1.`, `Q2.` / `RQ1.`, `RQ2.`
* **Section headers:** `##` (H2). Sub-headers inside a section: bold.
* **Bold** for key terms, model/system names, sub-headers, and notable numbers/results.
* **Blockquote `>`** exclusively for Claude's own critical commentary.
* **Table/figure references:** "Table 1", "Table 3, 4", "위 표", "위 그림", "위 사진" (assumes a figure precedes the text).
* **Equations/variables** embedded naturally in prose: "cos²(θ/(θ_fov /2) ∗ π/2) 수식을 사용하여 계산", `o_t`, `O_G`, `C_t`, `τ = 5`.
* **Statistics** reported as the paper does: `F(1, 23) = 5.41, p = .029`, `M = 4.2, SD = 0.8`, `Cohen's κ = .81`.

---

## 8. Source Discipline (both tracks)

The paper text is the single source of truth.

* Read **only** that paper. Work from its text rather than recalling the paper from training data.
* **Do NOT** web search.
* If the paper is genuinely unclear, say so inside the review ("논문에서는 자세한 언급이 없음") instead of filling the gap from outside.

---

## 9. Pre-submission Checklist

**Both tracks**

* [ ] Track chosen correctly and never asked about
* [ ] Header written (Title / Venue / blank One line summary)
* [ ] All sentence endings in the md file are nominal form (~함, ~임, ~보임, ...)
* [ ] Technical terms left in English, narrative in Korean
* [ ] Real critical observations throughout, not a summary or a numbers list
* [ ] Last section ends with "저자들이 언급한 Limitations"; no separate Limitations section
* [ ] Bullets are `*` (4-space indent for level 2), not ●/○
* [ ] Claude's opinions are in `>` blockquotes
* [ ] No figure placeholders inserted

**ML/Robotics track only**

* [ ] Sections 1)–5) all present
* [ ] Method matches the paper type (algorithm → Input/Process/Output; benchmark → Problem Formulation/Dataset Construction/Baselines; resource → restructured)
* [ ] Each baseline gets its own bullet

**CHI track only**

* [ ] Sections 1)–6) all present
* [ ] Section 3 renamed to fit the paper type (System Design / Research Questions & Approach / Approach)
* [ ] Study Design uses the fixed sub-headers (Participants / Apparatus & Conditions / Procedure / Measures / Analysis)
* [ ] Unreported study details explicitly flagged
* [ ] Participant quotes paraphrased, not reproduced verbatim
* [ ] Design Implications assessed for whether they actually follow from the findings