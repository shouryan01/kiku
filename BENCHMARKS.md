# Kiku vs. Wispr Flow

**December 14, 2026 · Apple M1 Pro · macOS 15.7.2 · Kiku 0.1.0 local release build · Wispr Flow 1.6.1818**

Kiku used less idle memory. Wispr Flow pasted sooner in two of three paired trials. Both reproduced the test sentence every time. These measurements cover one Mac, one network, and one short synthetic sentence. They do not establish a general speed or accuracy ranking.

## 1. Live dictation

The MacBook Pro speakers played the same 2.98-second English sentence into the built-in microphone. It asked for three blue notebooks at a Friday meeting. Both apps were running. Kiku used Right Option and full cleanup. Wispr Flow used Right Command. The harness held the key for 850 ms before playback and 300 ms after playback.

**Latency** runs from key release to the first nonempty text in a focused native text field, polled about every 5 ms. Exact match compares text after trimming outer whitespace. The test excludes the time to start listening and the time spent speaking.

| Pair | Order | Kiku | Wispr Flow | Earlier paste |
| --- | --- | ---: | ---: | --- |
| 1 | Kiku first | 765 ms | 495 ms | Wispr by 270 ms |
| 2 | Wispr first | 509 ms | 559 ms | Kiku by 50 ms |
| 3 | Kiku first | 690 ms | 536 ms | Wispr by 154 ms |
| **Median** | | **690 ms** | **536 ms** | **154 ms gap** |
| Mean | | 655 ms | 530 ms | |
| Exact matches | | 3/3 | 3/3 | |

Two setup attempts were excluded. The first test field lacked a Paste command and produced no Kiku paste. After the command was added, Kiku pasted in 513 ms. Wispr did not respond to Fn. Its configured shortcut was Right Command. All six measured trials then ran with the corrected harness.

## 2. Idle resources and UI response

Wispr Flow was already running. Kiku was freshly launched. The sampler took 31 readings over 30.6 seconds using macOS `proc_pid_rusage`, summing the processes in each bundle. Physical footprint is the memory charged to each process. Resident size can double-count shared pages. CPU is the change in user and kernel CPU time divided by elapsed time, expressed as a percentage of one core.

| Metric | Kiku | Wispr Flow |
| --- | ---: | ---: |
| Processes including helpers | 1 | 12 |
| Median physical footprint | 14.49 MiB | 759.79 MiB |
| Median resident size | 64.05 MiB | 656.34 MiB |
| Mean CPU | 0.66% | 5.51% |
| Interrupt wakeups per second | 67.2 | 342.9 |
| Disk writes during sampling | 0 B | 4,096 B |
| App bundle on disk | 6.3 MiB | 621 MiB |
| Accessibility role query, median | 0.07 ms | 0.26 ms |
| Accessibility role query, p95 | 0.36 ms | 0.46 ms |

The Accessibility probe asked each main process for its role 30 times after two warm-ups. This measures event dispatch. It cannot predict speech recognition speed. Wispr’s companion process separately measured 0.24 ms median and 0.30 ms p95.

**First pass.** Before Kiku switched from a fixed 16 ms sleep to waiting for AppKit events, the same probe measured 12.08 ms median and 16.96 ms p95 for Kiku, 0.44 and 1.63 ms for Wispr, and 0.47 and 1.12 ms for its companion. Median physical footprints were 14.28 and 759.90 MiB, respectively, for the two apps. Resident sizes were 63.97 and 784.34 MiB. The first sampler reversed the elapsed-time subtraction, so we discarded its counters, corrected the script, and repeated the run for the table above.

## 3. Where Kiku spends time

A separate release-mode test fed synthetic 48 kHz mono PCM to Kiku in 512-sample chunks. Timing began after the final chunk and ended when cleaned text was ready. Each trial used the same clients, 16 kHz capture, noise suppression, silence trimming, a 56,032-byte FLAC upload, Groq Whisper large v3 turbo and GPT-OSS 20B. No live microphone, media control, or paste was involved. All five outputs matched.

| Trial | Audio processing | Whisper request | Cleanup request | Total |
| --- | ---: | ---: | ---: | ---: |
| 1 | 17 ms | 395 ms | 415 ms | 828 ms |
| 2 | 24 ms | 176 ms | 185 ms | 387 ms |
| 3 | 37 ms | 381 ms | 314 ms | 733 ms |
| 4 | 47 ms | 189 ms | 197 ms | 434 ms |
| 5 | 58 ms | 376 ms | 210 ms | 646 ms |

Median total time was **646 ms**. Stage timings are rounded independently. About 94% of the total elapsed time was inside the two sequential cloud calls. These durations include network transit and provider processing. We cannot separate those costs from these observations.

Rust makes local processing inexpensive. It cannot start the text cleanup call until Whisper returns. Kiku also waits until release before uploading. Another implementation could overlap work with speech or need fewer requests. We have no internal timing data for Wispr Flow. The 120 ms wait for clipboard restoration starts after Kiku sends Paste, so subtracting it from the observed time to first text would be misleading.

## 4. Shared HTTP client and lower reasoning effort

A follow-up experiment alternated the existing clients with a shared connection pool and low reasoning effort for GPT-OSS. The same synthetic clip ran through both pipelines. All ten completed outputs matched. The provider rate-limited request 11, so the planned sixth pair and subsequent cleanup cases did not run.

| Pair | First run | Original | Candidate |
| --- | --- | ---: | ---: |
| 1 | Original | 1,085 ms | 975 ms |
| 2 | Candidate | 972 ms | 618 ms |
| 3 | Candidate | 938 ms | 969 ms |
| 4 | Original | 908 ms | 729 ms |
| 5 | Original | 497 ms | 1,006 ms |
| **Median** | | **938 ms** | **969 ms** |

<details>
<summary>Individual stage timings in execution order</summary>

| Run | Variant | Audio (ms) | Whisper (ms) | Cleanup (ms) |
| ---: | --- | ---: | ---: | ---: |
| 1 | Original | 18 | 614 | 452 |
| 2 | Candidate | 43 | 746 | 185 |
| 3 | Candidate | 40 | 352 | 224 |
| 4 | Original | 46 | 729 | 196 |
| 5 | Candidate | 36 | 347 | 585 |
| 6 | Original | 44 | 260 | 634 |
| 7 | Original | 32 | 216 | 660 |
| 8 | Candidate | 16 | 543 | 169 |
| 9 | Original | 16 | 163 | 317 |
| 10 | Candidate | 17 | 363 | 625 |

</details>

The candidate won three pairs but lost on median time. Two variables changed together. Neither change was retained. Space future runs within the provider’s request budget and report rate limits separately.

## 5. Optional fast cleanup

Each trial ran Whisper once. We timed a local check on that result, then ran full model cleanup on the same result. The full time includes the small cost of the check. All five short outputs matched both full cleanup and the reference. This experiment measures time to ready text, not live release-to-paste latency.

| Trial | Fast path | Full path | Cleanup request avoided |
| --- | ---: | ---: | ---: |
| 1 | 358 ms | 702 ms | 344 ms |
| 2 | 526 ms | 871 ms | 345 ms |
| 3 | 439 ms | 783 ms | 343 ms |
| 4 | 416 ms | 813 ms | 397 ms |
| 5 | 204 ms | 497 ms | 292 ms |
| **Median** | **416 ms** | **783 ms** | **344 ms** |

Fast cleanup passes through a short, capitalized, punctuated sentence of at most 16 ASCII words when it finds no repeated words or listed filler or correction cues. Other input still goes to the model. A rule can miss subtle mistakes. The option remains off by default. The 416 ms result cannot be compared directly with Wispr’s 536 ms live result.

## Next run

Run the same live harness separately with full cleanup and fast cleanup. Alternate app order, record versions and network conditions, and distinguish cold from warm sessions. Include short commands, fillers, self-corrections, names, numbers, and longer passages. Report sample counts, median, p95, accuracy, missing pastes, retries and rate limits. Keep recordings, API keys, and personal transcripts out of the repository. Track decisions in [TASKS.md](TASKS.md).
