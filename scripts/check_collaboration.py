"""Stage 20. Disposable Linux Core with synthetic projects, opinions and appeals."""
import os
from pathlib import Path
import sys
import tempfile
import time

import psycopg
from check_storage import check
from synthetic import MODEL


def setup(request, profile=MODEL):
    first = request("p", "project.create", name="Orbit Commerce")["project_id"]
    other = request("q", "project.create", name="Brand Lab")["project_id"]
    request("chat", "session.create", project_id=first)
    request("on", "system.resume", reason="test")
    request("fund", "limits.set", period=request("s", "system.status")["period"],
            max_active=1, limit_usd_micro=200000)

    def hire(name, template, project, model):
        return request(name, "org.change", revision=request("org", "org.snapshot")["revision"],
                       plan=dict(action="establish", name=name, template=template,
                                 placement=dict(project_id=project, profile_id=model)))["session_id"]

    return (first, other, hire("Alex", "engineering", first, profile), hire("Mira", "qa", first, MODEL),
            hire("Evan", "marketing", other, MODEL), hire("Jo", "product", first, MODEL))


def wait(request, ref, count):
    for _ in range(150):
        room = request("read", "collab.get", **ref)
        if sum(m["state"] == "completed" for m in room["members"]) == count:
            return room
        time.sleep(.06)
    raise AssertionError(room)


def collect(request, ref):
    """Review and send every opinion that can start independently."""
    room = request("collect", "collab.get", **ref)
    runs = []
    for i, member in enumerate(room["members"]):
        if member["run_id"] or member["profile_id"] != MODEL or (room["kind"] != "meeting" and i):
            continue
        turn = dict(**ref, session_id=member["session_id"])
        quote = request("collect-quote", "collab.quote", **turn)
        assert quote["origin"].startswith("https://127.0.0.1:") and quote["reserved"] == 1
        runs.append(request("collect-" + quote["approval"], "collab.send", request=turn,
                            approval=quote["approval"])["run_id"])
    return runs


def scenario(request, cli, restart, home):
    p, q, a, b, guest, c = setup(request)
    args = dict(project_id=p, kind="meeting", agenda="退款測試案內資料", members=[a,b,guest], minutes=15)
    request("no", "collab.open", "collab_denied", **args)
    args["guest_brief"] = "請評估上市時程"
    request("bad", "collab.open", "invalid_request", **args, author="oversight")
    request("dup", "collab.open", "invalid_request", **{**args,"members":[a,a]})
    request("secret", "collab.open", "sensitive_input", **{**args,"guest_brief":"api_key: test"})
    opened = request("meet", "collab.open", **args)
    assert request("meet", "collab.open", **args) == opened
    ref = dict(project_id=p, room_id=opened["room_id"])
    assert request("again", "collab.open", **{**args,"members":[b,guest,a]})["room_id"] == ref["room_id"]
    request("scope", "collab.get", "not_found", project_id=q, room_id=ref["room_id"])
    assert not request("scope", "collab.list", project_id=q)["items"]
    request("nonmember", "collab.quote", "collab_denied", **ref, session_id=c)
    brief = request("guest", "collab.quote", **ref, session_id=guest)
    assert args["agenda"] not in str(brief) and args["guest_brief"] in str(brief)
    assert len(brief["messages"]) == 2 and brief["project_id"] == q
    early = request("before", "collab.get", **ref)
    decision = dict(**ref, snapshot=early["snapshot"], outcome="adopt", reason="確認測試",
                    follow_up=dict(session_id=b, task="執行測試"))
    request("early", "collab.decide", "evidence_required", **decision)
    send = dict(request=dict(**ref, session_id=a), approval=brief["approval"])
    request("fake", "collab.send", "approval_required", **send)
    send["approval"] = request("a", "collab.quote", **send["request"])["approval"]
    assert request("first", "collab.send", **send) == request("first", "collab.send", **send)
    wait(request, ref, 1)
    assert request("guest", "collab.quote", **ref, session_id=guest) == brief
    assert len(collect(request, ref)) == 2
    room = wait(request, ref, 3)
    assert all(m["view"]=="unclassified" for m in room["members"])
    assert not request("history", "run.list", project_id=p, session_id=a)["items"]
    assert all(not s["title"] for s in request("titles", "session.list", project_id=p)["items"])
    request("stale", "collab.decide", "collab_stale", **decision)
    decision["snapshot"] = room["snapshot"]
    request("adopt", "collab.decide", **decision)
    request("frozen", "collab.collect", "collab_stale", **ref)
    assert request("list", "collab.list", project_id=p)["items"][0]["pending"]
    request("finish", "collab.complete", **ref, result="測試通過")
    request("twice", "collab.complete", "collab_stale", **ref, result="改寫")
    restart(clean=True)
    assert request("room", "collab.get", **ref)["completion"]["result"]=="測試通過"
    for kind in ("direct","request"):
        params = dict(project_id=p, kind=kind, agenda="測試退款 API", members=[a,b], minutes=30)
        request("cross", "collab.open", "collab_denied", **{**params, "members":[a,guest]})
        ref["room_id"] = request(kind, "collab.open", **params)["room_id"]
        request("missing", "collab.quote", "awaiting_message", **ref, session_id=b)
        assert len(collect(request, ref)) == 1
        msg = wait(request, ref, 1)["members"][0]["output"]
        turn = dict(**ref, session_id=b)
        quote = request("quote", "collab.quote", **turn)
        assert msg in quote["messages"][1]["content"]
        request(kind+"-b", "collab.send", request=turn, approval=quote["approval"])
        assert "同事訊息" in wait(request, ref, 2)["members"][1]["output"]
    case = request("owner", "appeal.file", project_id=p, report="機密風險")
    request("other", "appeal.resolve", "collab_stale", project_id=q, **case, reason="拒絕")
    request("rule", "appeal.resolve", project_id=p, **case, reason="機密裁決")
    request("rewrite", "appeal.resolve", "collab_stale", project_id=p, **case, reason="覆寫")
    assert not request("cases", "appeal.list", project_id=q)["items"]
    assert "機密" not in str(request("audit", "org.audit"))
    assert "機密" not in str(request("rooms", "collab.list", project_id=p))
    # Age a queued room and revoke an invite in another room before the scheduler claims either.
    request("stop", "limits.set", period=request("s", "system.status")["period"], max_active=0, limit_usd_micro=200000)
    cancelled = request("cancel-room","collab.open",project_id=p,kind="meeting",agenda="取消範例",
                        members=[a,b],minutes=15)
    cancel_ref = dict(project_id=p,room_id=cancelled["room_id"])
    assert len(collect(request, cancel_ref)) == 2
    room=request("pending","collab.get",**cancel_ref)
    request("stop-room","collab.decide",**cancel_ref,snapshot=room["snapshot"],outcome="cancel",reason="取消排隊")
    assert all(m["state"]=="cancelled" for m in request("off","collab.get",**cancel_ref)["members"])
    assert request("s","system.status")["queue_depth"]==0
    ids = []
    for name, members in [("expired",[a,b]),("revoked",[c,b])]:
        ref["room_id"] = request(name,"collab.open",project_id=p,kind="meeting",agenda=name,members=members,minutes=1)["room_id"]
        turn = dict(**ref,session_id=members[0])
        quote = request("estimate","collab.quote",**turn)
        ids.append(request(name+"send","collab.send",request=turn,approval=quote["approval"])["run_id"])
        if name == "expired":
            with psycopg.connect(host=str(home / ".arch-ipc"), port=5432, dbname="postgres",user="arch_admin",
                                 password=(home / "data/Arch/database.key").read_text()) as db:
                db.execute("UPDATE collab_room SET deadline=now() WHERE id=%s",(ref["room_id"],))
            request("late", "collab.quote","collab_stale",**ref,session_id=b)
    request("release","org.change",revision=request("org","org.snapshot")["revision"],plan=dict(action="release",session_id=b))
    request("restore", "limits.set", period=request("s","system.status")["period"], max_active=1,limit_usd_micro=200000)
    for rid in ids:
        for _ in range(80):
            result=request("run","run.get",project_id=p,run_id=rid)
            if result["state"]!="queued":
                break
            time.sleep(.05)
        assert result["state"]=="failed",result


def remote(request, cli, restart, endpoint, bind):
    profile=request("provider","profile.create",kind="chat_completions",model="sample",endpoint=endpoint,
                    limits=dict(context_tokens=8192,max_output_tokens=32,input_micro_per_million=1000000,
                                output_micro_per_million=2000000,price_version="test"))["profile_id"]
    bind(profile)
    p, q, a, b, _, _ = setup(request, profile)
    rounds = [
        ("meeting", "保密測試", "incomplete"),
        ("meeting", "阻擋測試", "rework"),
        ("meeting", "待補測試", "incomplete"),
        ("direct", "保密測試直訊", "incomplete"),
    ]
    for kind, goal, assessment in rounds:
        opened = request(goal, "collab.open", project_id=p, kind=kind, agenda=goal, members=[a,b], minutes=10)
        ref = dict(project_id=p, room_id=opened["room_id"])
        if kind == "meeting":
            assert len(collect(request, ref)) == 1
            wait(request, ref, 1)
        turn = dict(**ref, session_id=a)
        quote = request("quote", "collab.quote", **turn)
        assert quote["reserved"] == 8256 and len(quote["messages"]) == 2 and "合成 ·" not in str(quote)
        request(goal+"send", "collab.send", request=turn, approval=quote["approval"])
        room = wait(request, ref, 2 if kind == "meeting" else 1)
        if kind == "direct":
            request("private", "collab.quote", "awaiting_message", **ref, session_id=b)
            request("bypass", "collab.collect", "collab_stale", **ref)
        assert room["evidence"]["assessment"] == assessment
        request("fail", "collab.decide", "evidence_required", **ref, snapshot=room["snapshot"],
                outcome="adopt", reason="測試")
        assert "監察專用" not in str(room)
    cases = request("cases", "appeal.list", project_id=p)["items"]
    office = request("org", "org.snapshot")["oversight"]
    assert len(cases) == 2
    assert all(c["author"] == "Alex" and "監察專用" in c["report"] and c["office"] == office for c in cases)
    assert "監察專用" not in str(request("audit", "org.audit"))
    alerts = request("alerts", "oversight.list", project_id=p, scope="open")["items"]
    assert len([a for a in alerts if a["risk"] == "appeal" and a["employee"] == "Alex"]) == 2
    assert "監察專用" not in str(alerts)
    assert not request("cases", "appeal.list", project_id=q)["items"]
    plain = request("plain", "run.estimate", project_id=p, session_id=a, profile_id=profile,
                    prompt="hello", max_output_tokens=32)
    assert len(plain["preview"]) == 2
    assert request("status", "system.status")["budget"]["spent"] == 84 + 3  # Three opinions from the synthetic model.
    print("Independent TLS opinions, approval, failed checks, billing and private escalation OK")


if __name__ == "__main__":
    if sys.platform!="linux" or os.getuid()==0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch20-") as root:
        check(Path(root),lambda *args:scenario(*args,Path(root)))
    print("Meetings, guest redaction, direct exchange, requests, follow-up, deadline and revocation OK")
