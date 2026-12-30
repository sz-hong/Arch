"""Stage 26. Synthetic workload. No external credentials or provider calls."""
import json
import os
from pathlib import Path
import sys
import tempfile

import psycopg

from check_oversight import act, wait
from check_research import setup, job, until, decide
from check_storage import check
from synthetic import METERED


def profile(r, scope):
    return r("view", "performance.get", **scope)


def graph(r, pid, query=""):
    return r("graph", "performance.graph", project_id=pid, query=query)["paths"]


def review(r, scope, item, verdict, causes, error=None):
    data = dict(**scope, run_id=item["run_id"], revision=item["revision"], verdict=verdict,
                causes=causes, reason="合成驗收紀錄")
    key = ("invalid" if error else "verdict")+str(item["seq"])+"-"+str(item["revision"])
    result = r(key, "performance.review", error, **data)
    if not error:
        assert result == r(key, "performance.review", **data)
    return result


def scenario(r, cli, restart, home):
    scope, agent = setup(r)
    pid = scope["project_id"]
    members = r("members", "performance.list", project_id=pid)["items"]
    assert len(members) == 4
    assert profile(r, scope)["real"] is None
    assert len(set(profile(r, dict(project_id=pid, session_id=m["session_id"]))["policy"]["focus"]
                   for m in members)) == 4
    for i in range(3):
        job(r, scope, f"stock{i}", f"庫存檢查 {i} 2")
    study = until(r, pid, "verified", "Rule")
    decide(r, "adopt", study)
    study = until(r, pid, "adopt", "Rule")
    r("local", "research.use", **scope, study_id=study["id"], revision=study["revision"], input="庫存檢查 1 3")
    data = profile(r, scope)
    assert data["real"]["completed"] == 3 and len(data["groups"]) == 1
    assert data["history"][0]["system_hash"] and data["history"][0]["config"]
    assert data["real"]["first_pass"] == 0 and data["real"]["unit_cost"] is None
    assert any(a["uses"] == 1 for a in data["assets"])
    assert len(graph(r, pid, "庫存")) == 4
    assert graph(r, pid, "庫存 Mira")[0]["agent_id"] == agent
    assert not graph(r, pid, "不存在")
    item = data["history"][0]
    review(r, scope, item, "pass", ["agent"], "invalid_request")
    review(r, scope, item, "return", ["skill","skill"], "invalid_request")
    review(r, scope, item, "return", ["agent","knowledge"])
    review(r, scope, item, "pass", [], "performance_stale")
    fresh = profile(r, scope)
    assert fresh["real"]["personal"] == 1
    review(r, scope, fresh["history"][0], "pass", [])
    revised = profile(r, scope)
    assert len(revised["reviews"]) == 2 and revised["real"]["personal"] == 0
    assert revised["real"]["accepted"] == 1 and revised["real"]["unit_cost"] == revised["real"]["spend"]
    assert [p["agent_id"] for p in graph(r, pid, "delivery")] == [agent]
    assert len(r("older","performance.get",**scope,before=item["seq"])["history"]) == 2
    r("fake","performance.review","invalid_request",**scope,run_id=item["run_id"],revision=0,
      verdict="pass",causes=[],reason="x",actor="qa")
    r("no","performance.refer","performance_denied",**scope,run_id=item["run_id"],
      research_session=data["research"][0]["session_id"],reason="沒有提案")
    other = r("other","project.create",name="別案")["project_id"]
    r("cross","performance.get","performance_denied",session_id=scope["session_id"],project_id=other)
    assert not graph(r, other)
    old = r("base","memory.publish",**scope,visibility="session",text="內部合成秘密")["source_id"]
    doc = r("doc","memory.publish",**scope,visibility="session",text="本機證據",
            links=[dict(relation="supports", target_id=old)])["source_id"]
    rid = r("mem","run.start",**scope,profile_id=METERED,prompt="測試機密",max_output_tokens=128,
            context=dict(history_turns=0))["run_id"]
    r("attached","run.estimate","context_denied",**scope,profile_id=METERED,prompt="測試",max_output_tokens=128,
      context=dict(memory_ids=[doc]))
    wait(r, pid, rid, "completed")
    # Runs from earlier versions can still carry memory references.
    with psycopg.connect(host=str(home/".arch-ipc"),dbname="postgres",user="arch_admin",
                         password=(home/"data/Arch/database.key").read_text()) as db:
        db.execute("UPDATE run_context SET manifest=jsonb_set(manifest,'{attachments}',%s) WHERE run_id=%s",
                   (json.dumps([dict(kind="memory",source_id=doc)]),rid))
    assert len(profile(r,scope)["groups"])==2
    assert len(graph(r,pid,"supports"))==1
    matches=r("linked","performance.graph",**scope,query="本機證據")
    assert matches["paths"] and "本機證據" not in str(matches)
    r("cross","performance.graph","memory_denied",project_id=other,session_id=scope["session_id"],query="本機證據")
    assert "測試機密" not in str(profile(r,scope)) and "內部合成秘密" not in str(graph(r,pid))
    r("revoke","memory.revoke",**scope,source_id=old)
    assert not graph(r,pid,"supports")
    act(r,"freeze",agent_id=agent)
    assert not graph(r,pid,"Mira") and not profile(r,scope)["member"]["active"]
    act(r,"restore",agent_id=agent)
    restart(clean=True)
    assert profile(r,scope)["real"]["accepted"]==1
    print("Profile versions, isolated evidence, corrections, assets, memory edges, revocation and restart OK")


def remote(r, cli, restart, endpoint, bind, calls, bridge):
    model = r("model","profile.create",kind="chat_completions",model="sample",endpoint=endpoint,
              limits=dict(context_tokens=8192,max_output_tokens=32,input_micro_per_million=1000000,
                          output_micro_per_million=2000000,price_version="test"))["profile_id"]
    bind(model)
    scope, _ = setup(r,model)
    pid = scope["project_id"]
    for i in range(5):
        job(r,scope,"direct"+str(i),"suggest" if i==4 else f"私有工作 {i}",model)
    data = profile(r,scope)
    assert data["history"][0]["proposal"] == "skill"
    assert len(data["groups"])==1 and data["groups"][0]["reported"]=="sample-v3"
    assert data["real"]["unverified"]==5
    for i, item in enumerate(data["history"][1:]):
        if i<2:
            review(r,scope,item,"return",["knowledge","skill"])
        else:
            review(r,scope,item,"pass",[])
    d = profile(r,scope)
    m = d["real"]
    assert m["first_pass"]==2 and m["decided"]==4 and m["personal"]==2
    assert m["spend"]==105 and m["unit_cost"]==53 and m["tokens"]==95
    assert any("HR" in s for s in d["advice"])
    assert len(graph(r,pid,"Mira sample"))==2
    assert "私有工作" not in str(d) and "synthetic-only" not in str(d)
    if "--studio" in sys.argv:
        from check_performance_studio import exercise
        exercise(cli, bridge)
    else:
        ref = dict(**scope,run_id=d["history"][0]["run_id"],research_session=d["research"][0]["session_id"],
                   reason="檢查共用規則")
        org = r("org","org.snapshot")
        qa = next(m for m in r("m","performance.list",project_id=pid)["items"] if m["template"]=="qa")
        r("wrong","performance.refer","performance_denied",**{**ref,"research_session":qa["session_id"]})
        r("branch","performance.refer","invalid_request",**ref,create_branch=True)
        r("apply","performance.refer","invalid_request",**ref,apply=True)
        act(r,"freeze",agent_id=next(e["agent_id"] for e in org["employees"] if e["name"]=="Rowan"))
        r("suspended","performance.refer","performance_denied",**ref)
        act(r,"restore",agent_id=next(e["agent_id"] for e in org["employees"] if e["name"]=="Rowan"))
        receipt = r("route","performance.refer",**ref)
        assert r("route","performance.refer",**ref)==receipt
        r("again","performance.refer","performance_denied",**ref)
        assert r("org","org.snapshot")==org
        inbox=profile(r,dict(project_id=pid,session_id=ref["research_session"]))["inbox"]
        assert len(inbox)==1 and inbox[0]["proposal"]=="skill"
        assert any(e["kind"]=="performance.referred" for e in r("audit","oversight.list",project_id=pid)["items"])
    assert len(calls)==5 and r("cost","system.status")["budget"]["spent"]==105
    if "--studio" not in sys.argv:
        args = dict(**scope, profile_id=model, max_output_tokens=32, prompt="503", context=dict(history_turns=0))
        quote = r("down-quote","run.estimate",**args)
        rid = r("down","run.start",**args,approval=quote["approval"])["run_id"]
        wait(r,pid,rid,"failed")
        down=profile(r,scope)
        assert down["history"][0]["diagnostic"]=="external"
        assert down["real"]["unsettled"]==1 and down["real"]["unit_cost"] is None
        assert down["real"]["decided"]==4 and down["real"]["personal"]==2
        review(r,scope,down["history"][0],"pass",[],"performance_denied")
    print("TLS configuration, quality, attribution and R&D referral without new inference OK")


if __name__=="__main__":
    if sys.platform!="linux" or os.getuid()==0 or not __debug__:
        raise SystemExit("Use non-root Linux and assertions")
    with tempfile.TemporaryDirectory(prefix="arch26-") as root:
        check(Path(root),lambda *args: scenario(*args,Path(root)))
