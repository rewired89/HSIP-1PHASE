# When the platform is unreachable

A decision that happened while HSIP was down has no proof unless you keep it somewhere. Both SDKs (`sdk/prove-python/hsip_prove.py`, `sdk/prove-node/index.mjs`) have an opt-in **durable local queue** for this. It is SDK-side only; the platform and the proof format are unchanged.

## Use

```python
prove = Prove(url, api_key, queue_path="/var/lib/myapp/hsip-queue.jsonl")
r = prove.record(...)       # normal proof, or {"queued": True, "queue_id": ..., "pending": n}
prove.flush()               # call on a timer; also runs on the next record()
```

```js
const prove = new Prove(url, key, { queuePath: '/var/lib/myapp/hsip-queue.jsonl' })
await prove.record(...)     // proof, or { queued: true, ... }
await prove.flush()
```

- Queued: network error, timeout, HTTP 429 or 5xx. Not queued: any other 4xx (bad key, bad input, plan limit). Those raise, because retrying cannot help.
- The queue also drains in the background every 30 s (`flush_interval` / `flushIntervalMs`, 0 turns it off) and on `close()`. The OpenTelemetry, LangChain and OpenAI Agents integrations and the webhook relay use it automatically when you give their `Prove` a queue path, and call `close()` when they shut down. The relay answers `202 {"queued": true}` instead of `200` while the platform is down (set `HSIP_QUEUE_PATH`); without a queue it answers `502` and the sender's own retry is the only buffer.
- Order is kept. While older records are queued, new ones join the back of the queue. After an outage the SDK backs off (1 s doubling to 60 s) so a dead platform does not stall every call for the full timeout.
- `flush()` stops at the first outage. A record the platform rejects for good moves to `<queue_path>.rejected` and does not block the ones behind it.
- Each queued line is fsynced. The queue holds only the SHA-256, actor, action, subject and metadata, never the record content. The file is still sensitive (it lists what happened and when); protect it like a log.
- `queue_max` (default 10,000) stops the file growing forever. At the limit `record` raises `queue_full`.
- One process per queue file. There is no cross-process lock; use one queue file per process.

## What a queued record does and does not prove

1. **No trusted time until it is sent and anchored.** The platform stamps a record when it receives it, not when the decision happened, and only the anchor is evidence of time. A queued record shows `not_anchored` until it is sent and batched. `queued_at_ms` in the queue file is the local clock and proves nothing. If the decision time matters, put your own timestamp in the hashed record, knowing it is your claim.
2. **A late record cannot be told from a backdated one.** The chain only shows the order records arrived.
3. **At-least-once.** If the platform commits a record but the answer is lost, the retry creates a second proof of the same hash. Auditors see a duplicate, never a gap. Deduplicate by `payload_hash` when reading.
4. **A lost queue file is a lost record.** The queue is a local file; keep it on a disk that survives restarts. Nothing here protects against someone deleting it.
5. **Customer-held keys.** Records are queued unsigned and signed when flushed, because signing needs the platform's chain state. Signing and chaining offline is not built.

## Fail open or fail closed

This is your decision, and it is where the money risk sits.

| Choice | How | Cost |
|---|---|---|
| **Fail open** | set `queue_path`; the action proceeds and the proof is sent later | the action has no proof until the platform returns; anything lost with the queue file is unproven |
| **Fail closed** | no `queue_path` (or catch `ProveError`); block the action when `record` raises | an HSIP outage stops your business action |
| **Mixed** | queue for low-risk actions, fail closed for high-risk ones (separate `Prove` objects) | two code paths to maintain |

Pick per action type, write the choice down, and tell your auditor.
