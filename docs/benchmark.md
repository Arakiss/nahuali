# How well recall finds

What is measured is whether `recall` puts what answers a question among the
first things it gives. Nothing here measures the answer a language model
would then write.

## The data

[LongMemEval-S](https://arxiv.org/abs/2410.10813), cleaned version
(`longmemeval_s_cleaned.json`, MIT licence, revision `98d7416c`, SHA-256
`d6f21ea9d60a0d56f34a05b609c79c88a451d2ae03597821ea3d5a9678c3a442`): 500
questions, each with about 48 conversations of which one to six hold the
answer. 30 have no answer and are left out, as others leave them out.

## The result

Nahuali 0.4.0, on 470 questions.

| Words and meaning | n | every source in 5 | any in 5 | every source in 10 | any in 10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| **All** | 470 | **91.9%** | **98.7%** | **96.8%** | **99.4%** |
| Knowledge that changed | 72 | 98.6% | 100% | 98.6% | 100% |
| Several conversations | 121 | 85.1% | 100% | 95.9% | 100% |
| One conversation, said by the assistant | 56 | 100% | 100% | 100% | 100% |
| One conversation, a preference | 30 | 93.3% | 93.3% | 96.7% | 96.7% |
| One conversation, said by the person | 64 | 100% | 100% | 100% | 100% |
| About time | 127 | 86.6% | 96.9% | 93.7% | 98.4% |

| Words only, no model | n | every source in 5 | any in 5 | every source in 10 | any in 10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| **All** | 470 | **87.0%** | **97.4%** | **93.4%** | **98.9%** |

One question in five (94) was used to choose how words and meaning are
joined. On the 376 others, looked at once that was chosen, it finds every
source in five for 92.6%, and at least one for 98.7%.

## What others have published on the same data

Their figures, from their pages, read on 23 December 2026. None of these
systems was run here.

| System | every source in 5 | any in 5 |
| --- | ---: | ---: |
| agentmemory 0.9.31, words only ([report](https://github.com/rohitg00/agentmemory/blob/main/docs/benchmarks/2026-10-28-retrieval-evaluation.md)) | 84.7% | 96.2% |
| agentmemory, words and vectors, an older pipeline ([report](https://github.com/rohitg00/agentmemory/blob/main/benchmark/LONGMEMEVAL.md)) | not given | 95.2% |
| MemPalace, vectors only (as given in the same report) | not given | 96.6% |

Figures of 90% and more given for other products are mostly of another
thing: how often a language model, given what was found, answered well.
They cannot be put beside these.

## What it does not say

- These are conversations with an assistant, not the short cards and lessons
  Nahuali holds. It says how good the order is, not how good your memory is.
- "Any" is the kinder of the two measures. The one to look at is "every".
- The weakest kinds are questions that need several conversations and
  questions about time: one in seven still misses a source in the first five.
- It is one data set. The same order was also tried on 87 questions agents
  had really asked in 27 days of work. By its words alone 0.3.0 had found
  nothing for 55 of them; now each gets an answer, and for 42 the first is
  about what was asked, judged by hand by whoever wrote the change.

## Run it again

```sh
curl -fLO https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/98d7416c24c778c2fee6e6f3006e7a073259d48f/longmemeval_s_cleaned.json
cargo run --release -p nahuali-bench -- longmemeval_s_cleaned.json                          # words, two seconds
cargo run --release -p nahuali-bench -- longmemeval_s_cleaned.json MODELS_DIR CACHE_DIR     # and meaning
```

`MODELS_DIR` is `models` in the folder of your memory, once `nahuali setup
--meaning` has run. The first time, the model reads about 100,000 pieces of
text, some 15 minutes on a laptop with twelve cores; they are kept in
`CACHE_DIR`, and from then on it takes seconds.
