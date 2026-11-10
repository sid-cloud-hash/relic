# AI Policy

Status: binding policy for any future AI-assisted analysis. The current build
ships no AI functionality. It calls no model, holds no key, and sends no source
code anywhere.

## Current state

- Analysis (discovery, detectors, facts, intelligence, rules) is deterministic
  and offline.
- There is no account, key, prompt, embedding, or remote inference endpoint.
- The report does not present model output as an observation. Every claim is
  produced by code that cites evidence.

## Principles for any future AI feature

1. **Optional, never required.** The app must remain fully useful with AI
   unavailable or disabled. No paid API may be a mandatory dependency, and no
   feature may degrade silently when AI is off.
2. **Off by default, per scan.** Enabling AI requires an explicit choice. Each
   scan that would send data asks first and shows what would be sent; prior
   consent does not cover a new selection or a new provider.
3. **Preview before transmission.** The user must be able to see the exact
   excerpts, paths, and metadata that would leave the device, and to cancel.
   Secrets, redacted credential markers, absolute paths, and excluded files are
   never eligible for transmission.
4. **No silent scope creep.** AI may summarize or explain evidence that the
   deterministic engine already produced. It may not invent files, lines,
   dependencies, test results, vulnerabilities, or runtime behaviour.
5. **Claims keep their types.** AI output is labeled as model-generated
   (`InferredInsight` or `Hypothesis` at most). It never upgrades itself to
   `ObservedFact`, and it must link to evidence IDs like any other finding.
6. **Inference is visible.** The report must state which parts were produced by
   the deterministic engine and which, if any, involved a model, including the
   provider and model name.
7. **User review before storage.** AI-generated text is offered for review and
   can be discarded; it is not silently written into the vault as a scan result.
8. **No unverified success claims.** The assistant may not assert that code
   runs, tests pass, or a fix works unless the app executed and measured it.
9. **Local-first preserved.** A local model is preferred where feasible. A
   remote provider must be a user-configured choice, never a bundled default,
   and the network call must be visible in the app's data-flow documentation.
10. **Revocable.** Disabling AI removes stored provider settings and stops all
    future transmissions; stored artifacts remain readable without it.

## What this policy rules out

- Bundled paid APIs or keys, telemetry, or background uploads.
- Sending an entire repository "to see what happens".
- Any model-driven change to inspected source code.
- AI-authored findings that cannot point at measured evidence.

## If implementation is proposed

The change needs: a settings surface, a per-scan consent step with payload
preview, redaction and exclusion enforcement at the boundary, claim-type
downgrades for model output, tests proving no transmission when AI is off, and
an update to [ARCHITECTURE.md](ARCHITECTURE.md) and the privacy section of
[USAGE.md](../USAGE.md).
