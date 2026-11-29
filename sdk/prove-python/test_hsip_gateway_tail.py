import io
import json

from hsip_gateway_tail import main
from test_hsip_queue import Platform


def test_tail_records_hash_only_and_queues_through_an_outage(tmp_path, monkeypatch, capsys):
    p = Platform()
    monkeypatch.setenv("HSIP_API_KEY", "k")
    lines = '{"action":"DENY","dst_host":"evil.example","rule":"r7","secret":"x"}\nnot json\n'
    args = ["--url", p.url, "--queue", str(tmp_path / "q"), "--archive", str(tmp_path / "arch")]
    p.mode = "down"
    monkeypatch.setattr("sys.stdin", io.StringIO(lines))
    assert main(args) == 0
    assert p.seen == [] and (tmp_path / "q").read_text().count("\n") == 1
    p.mode = "up"
    monkeypatch.setattr("sys.stdin", io.StringIO('{"action":"allow","dst_host":"ok.example"}\n'))
    assert main(args) == 0
    assert [s["action"] for s in p.seen] == ["gateway.deny", "gateway.allow"]  # order kept
    assert "secret" not in json.dumps(p.seen) and p.seen[0]["subject"] == "evil.example"
    arch = [json.loads(x) for x in (tmp_path / "arch").read_text().splitlines()]
    assert len(arch) == 2 and arch[0]["event"]["secret"] == "x"
    p.srv.shutdown()
