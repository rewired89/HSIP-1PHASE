"""Record gateway or firewall decisions as an HSIP stream.

    tail -F /var/log/gw/decisions.jsonl | python hsip_gateway_tail.py \
        --url https://hsip.example.com --stream gateway-decisions \
        --queue /var/lib/hsip/gw-queue.jsonl

One JSON object per line in, one proof per line out. The line itself is never
sent: it is hashed locally with a random salt, and only the hash, the action
(`allow`/`deny`), a hostname-level subject and small metadata leave the host.
Set HSIP_API_KEY (an `ingest` key). The salted originals are appended to
--archive (default gw-originals.jsonl); keep that file, it is what lets you
reproduce a hash later. Recipe: docs/PROVE_GATEWAY_RECIPE.md.
"""
import argparse
import json
import os
import secrets
import sys

from hsip_prove import Prove, ProveError, hash_payload


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--stream", default="gateway-decisions")
    ap.add_argument("--actor", default="gateway")
    ap.add_argument("--queue", required=True, help="durable outage queue file")
    ap.add_argument("--archive", default="gw-originals.jsonl")
    ap.add_argument("--fail-closed", action="store_true",
                    help="exit non-zero when a record cannot be recorded or queued")
    a = ap.parse_args(argv)
    prove = Prove(a.url, os.environ["HSIP_API_KEY"], queue_path=a.queue)
    with open(a.archive, "a", encoding="utf-8") as arch:
        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            try:
                event = json.loads(line)
            except ValueError:
                print("skipped a line that is not JSON", file=sys.stderr)
                continue
            original = {"salt": secrets.token_hex(16), "event": event}
            decision = str(event.get("action", "unknown")).lower()  # allow / deny / ...
            meta = {k: str(event[k]) for k in ("rule", "proto", "dst_port") if k in event}
            try:
                r = prove.record(original, actor=a.actor, action=f"gateway.{decision}",
                                 stream=a.stream, subject=str(event.get("dst_host", "")),
                                 metadata=meta)
            except ProveError as e:
                print(f"not recorded: {e}", file=sys.stderr)
                if a.fail_closed:
                    return 1
                continue
            arch.write(json.dumps({"hash": hash_payload(original), **original}) + "\n")
            arch.flush()
            print(json.dumps(r))
    return 0


if __name__ == "__main__":
    sys.exit(main())
