# Recipe: log your gateway or firewall decisions as an HSIP stream

For a security team that runs a gateway, firewall, proxy or API gateway and must later show what it allowed and denied, and that the log was not edited afterwards. The gateway keeps working as before; HSIP becomes a tamper-evident copy of its decisions.

## What you get, and what you do not

- A signed, chained, anchored proof per recorded decision, checkable offline with `hsip-proof verify`.
- Optional: decisions checked against a signed permission (for example only `gateway.allow` towards listed hosts).
- **Not** proof that every packet or connection was logged. A proof shows a record existed unaltered. It cannot show that nothing went unlogged; checkpoints catch only gaps in the sequence of what was recorded. Record per decision or per flow, not per packet.
- **Not** a block. HSIP proves after the fact; your gateway still enforces.

## Steps

1. **Pick the grain.** One record per access decision or per flow (allow, deny, rule hit). Per-packet logging is impractical and nobody audits at that grain.
2. **Make a stream.** In the console create a stream `gateway-decisions` and an `ingest` API key (`HSIP_API_KEY`).
3. **Emit one JSON line per decision** from your gateway log (most can output JSON, or use a small log shipper to reshape):
   `{"action":"deny","dst_host":"evil.example","dst_port":443,"proto":"tcp","rule":"r7","src":"10.0.4.2"}`
4. **Run the tailer** (`sdk/prove-python/hsip_gateway_tail.py`, stdlib only):

   ```powershell
   Get-Content -Wait C:\gw\decisions.jsonl | python hsip_gateway_tail.py --url https://YOUR-HSIP --stream gateway-decisions --queue C:\hsip\gw-queue.jsonl
   ```

   ```bash
   tail -F /var/log/gw/decisions.jsonl | python hsip_gateway_tail.py --url https://YOUR-HSIP --stream gateway-decisions --queue /var/lib/hsip/gw-queue.jsonl
   ```

5. **What leaves the host.** Per line: the SHA-256 of `{salt, event}`, the action (`gateway.allow` / `gateway.deny`), the destination host as `subject`, and `rule`, `proto`, `dst_port` as metadata. The whole line, source addresses and payloads stay local. If destination hostnames are sensitive, hash them into the subject yourself.
6. **Keep the originals.** The tailer appends `{hash, salt, event}` to `gw-originals.jsonl`. To prove a line later, show the original: hashing it again must reproduce the recorded hash. Without the original the proof proves nothing about content. The random salt stops anyone guessing a low-entropy event such as `allow` from its hash.
7. **Check against a signed permission (optional).** Create a permission whose `allowed_actions` lists what the gateway may do and `allowed_values` limits metadata such as `rule`. Run the check in the console (Permissions) or offline with `hsip-proof mandate-check`. A `gateway.deny` or an unlisted action shows up as a violation to review.
8. **Verify and hand over.** Export an evidence pack for the period and give it, with the originals for the records in question, to the auditor. They run `hsip-proof verify` offline and compare the signing key with the one you published through a second channel.

## Outages and failure mode

The tailer uses the SDK queue (see `docs/PROVE_OUTAGE.md`): during an HSIP outage decisions are held locally and sent in order when it returns. Their trusted time starts at ingest and anchoring, not at the decision. The gateway itself never waits on HSIP, since the tailer reads the log, not the traffic path. `--fail-closed` only makes the tailer exit non-zero when a record can neither be sent nor queued; it does not stop traffic.

## Honest limits

- Gaps: a tailer that is stopped, or a gateway that fails to log, leaves decisions unrecorded and unprovable. Alert on the tailer, and compare the count of recorded decisions with the gateway's own counters.
- The recorder is trusted: a compromised gateway can log false decisions, and HSIP will prove they were recorded faithfully. Customer-held keys stop the platform from forging, not your own host.
- Metadata (`rule`, `dst_port`) is declared by you, so permission checks on it are only as good as your logger.
- Prior art for tamper-evident logs exists (Certificate Transparency, Sigstore Rekor, immudb, Guardtime KSI). The point here is hash-only ingest, an open offline verifier and permission checks, not a new log idea.
