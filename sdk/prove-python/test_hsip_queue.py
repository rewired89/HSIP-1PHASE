import json
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

import pytest

from hsip_prove import Prove, ProveError


class Platform:
    """Tiny fake ingest endpoint. `mode` is 'up', 'down' (503) or 'reject' (400)."""

    def __init__(self):
        self.mode, self.seen = "up", []
        outer = self

        class H(BaseHTTPRequestHandler):
            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                code, out = 200, {"proof_id": f"p{len(outer.seen)}"}
                if outer.mode == "down":
                    code, out = 503, {"error": {"code": "unavailable", "message": "down"}}
                elif outer.mode == "reject" or body.get("action") == "bad":
                    code, out = 400, {"error": {"code": "bad", "message": "no"}}
                else:
                    outer.seen.append(body)
                data = json.dumps(out).encode()
                self.send_response(code)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def log_message(self, *a):
                pass

        self.srv = HTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.url = f"http://127.0.0.1:{self.srv.server_port}"


@pytest.fixture
def platform():
    p = Platform()
    yield p
    p.srv.shutdown()


def rec(prove, n):
    return prove.record({"n": n, "salt": "s"}, actor="a", action="x", stream="s")


def test_outage_queues_then_flush_sends_in_order(platform, tmp_path):
    q = str(tmp_path / "q.jsonl")
    prove = Prove(platform.url, "k", queue_path=q)
    platform.mode = "down"
    r = rec(prove, 1)
    assert r["queued"] is True and prove.pending() == 1
    rec(prove, 2)  # backoff window: queued without another network attempt
    assert prove.pending() == 2 and platform.seen == []
    platform.mode = "up"
    assert prove.flush() == {"sent": 2, "rejected": 0, "pending": 0}
    assert len(platform.seen) == 2
    assert platform.seen[0]["payload_hash"] != platform.seen[1]["payload_hash"]
    assert open(q).read() == ""


def test_queue_survives_restart_and_never_holds_content(platform, tmp_path):
    q = str(tmp_path / "q.jsonl")
    platform.mode = "down"
    rec(Prove(platform.url, "k", queue_path=q), 7)
    assert "salt" not in open(q).read()  # only the hash was ever stored
    platform.mode = "up"
    again = Prove(platform.url, "k", queue_path=q)  # new process
    assert again.pending() == 1
    assert again.flush()["sent"] == 1


def test_new_records_wait_behind_older_queued_ones(platform, tmp_path):
    prove = Prove(platform.url, "k", queue_path=str(tmp_path / "q.jsonl"))
    platform.mode = "down"
    rec(prove, 1)
    platform.mode = "up"
    prove._retry_at = 0  # backoff elapsed
    rec(prove, 2)  # flushes record 1 first, then sends 2 directly
    assert prove.pending() == 0 and len(platform.seen) == 2
    first = Prove._item({"n": 1, "salt": "s"}, "a", "x", "s", "", None, None)["payload_hash"]
    assert platform.seen[0]["payload_hash"] == first


def test_permanent_rejection_is_not_queued_and_does_not_block(platform, tmp_path):
    q = str(tmp_path / "q.jsonl")
    prove = Prove(platform.url, "k", queue_path=q)
    platform.mode = "reject"
    with pytest.raises(ProveError):
        rec(prove, 1)  # a 400 is the caller's bug, never queued
    assert prove.pending() == 0
    platform.mode = "down"
    prove.record({"n": 1}, actor="a", action="bad", stream="s")  # queued while down
    rec(prove, 2)
    platform.mode = "up"
    out = prove.flush()
    assert out == {"sent": 1, "rejected": 1, "pending": 0}
    assert "bad" in open(q + ".rejected").read()


def test_unreachable_platform_and_queue_limit(tmp_path):
    prove = Prove("http://127.0.0.1:9", "k", timeout=1, queue_path=str(tmp_path / "q.jsonl"), queue_max=2)
    assert rec(prove, 1)["queued"] is True
    assert rec(prove, 2)["queued"] is True
    with pytest.raises(ProveError) as e:
        rec(prove, 3)
    assert e.value.code == "queue_full"


def test_without_queue_path_outage_still_raises(platform):
    platform.mode = "down"
    with pytest.raises(ProveError):
        rec(Prove(platform.url, "k"), 1)


def test_batch_during_outage_is_queued(platform, tmp_path):
    prove = Prove(platform.url, "k", queue_path=str(tmp_path / "q.jsonl"))
    platform.mode = "down"
    out = prove.record_batch([{"record": {"n": i}, "actor": "a", "action": "x"} for i in range(3)], stream="s")
    assert all(r["queued"] for r in out) and prove.pending() == 3


def test_background_flush_and_close_drain_the_queue(platform, tmp_path):
    import time
    prove = Prove(platform.url, "k", queue_path=str(tmp_path / "q"), flush_interval=0.1)
    platform.mode = "down"
    rec(prove, 1)
    platform.mode = "up"
    prove._retry_at = 0
    for _ in range(50):
        if prove.pending() == 0:
            break
        time.sleep(0.1)
    assert prove.pending() == 0 and len(platform.seen) == 1
    platform.mode = "down"
    rec(prove, 2)
    platform.mode = "up"
    prove._retry_at = 0
    prove.close()
    assert prove.pending() == 0 and len(platform.seen) == 2
