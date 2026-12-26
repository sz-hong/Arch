"""Stage 29. Real local TLS and PostgreSQL, only disposable records."""
import sys
from check_performance import profile, review
from check_oversight import act, wait
from check_research import setup
from check_training import org
from check_skills import EXAMPLE


def remote(r, cli, restart, endpoint, bind, calls, bridge):
    model = r("model","profile.create",kind="chat_completions",model="sample",endpoint=endpoint,
              limits=dict(context_tokens=8192,max_output_tokens=32,input_micro_per_million=1000000,
                          output_micro_per_million=2000000,price_version="test"))["profile_id"]
    bind(model)
    scope, agent = setup(r,model)
    pid = scope["project_id"]

    def feed():
        return r("growth","learning.get",**scope)

    assert feed()["groups"] == []
    staff = r("employees","performance.list",project_id=pid)["items"]
    dept = next(p["department_id"] for p in staff if p["agent_id"]==agent)
    qa = next(p["session_id"] for p in staff if p["template"]=="qa")
    outsider = dict(project_id=pid,session_id=qa)
    other = r("another","project.create",name="Elsewhere")["project_id"]
    r("foreign","learning.get","learning_denied",session_id=scope["session_id"],project_id=other)
    r("forged","learning.get","invalid_request",**scope,score=5)

    # Skill receipts are independent of provider calls and mock runs.
    grant = r("grant","tool.grant",**scope,capability="cost.quote",version="1.0.0",ttl_seconds=600)["grant_id"]
    sid = r("install","skill.install",markdown=EXAMPLE.read_text())["skill_id"]
    binding = r("bind","skill.bind",**scope,skill_id=sid,grant_ids=[grant],ttl_seconds=600)["binding_id"]
    for i in range(5):
        r(f"quote{i}","tool.invoke",**scope,grant_id=grant,skill_binding_id=binding,capability="cost.quote",
          version="1.0.0",args=dict(input_tokens=80+i,output_tokens=50,input_micro_per_million=250000,
                                   output_micro_per_million=1000000))
    skill = feed()["skills"][0]
    assert skill["uses"]==5 and skill["level"]=="insufficient" and not feed()["groups"]
    assert "quoted_usd_micro" not in str(skill)
    for i,row in enumerate(skill["receipts"]):
        p=dict(scope=scope,seq=row["seq"],revision=0,verdict="pass" if i<4 else "return",reason="合成費用核對")
        if i==0:
            r("foreign-use","learning.assess","learning_denied",**{**p,"scope":outsider})
        rec=r(f"check{i}","learning.assess",**p)
        assert r(f"check{i}","learning.assess",**p)==rec
        r(f"dup{i}","learning.assess","learning_stale",**p)
    assert feed()["skills"][0]["level"]=="consistent"
    r("correct","learning.assess",scope=scope,seq=skill["receipts"][0]["seq"],
      revision=feed()["skills"][0]["receipts"][0]["revision"],verdict="return",reason="更正")
    assert feed()["skills"][0]["level"]=="practice"
    assert len(feed()["assessments"])==6 and feed()["assessments"][0]["reason"]=="更正"

    def work(i, history=0):
        params=dict(**scope,profile_id=model,max_output_tokens=32,prompt=f"私有案例 {i}",context=dict(history_turns=history))
        quote=r("estimate","run.estimate",**params)
        rid=r(f"case{i}","run.start",**params,approval=quote["approval"])["run_id"]
        wait(r,pid,rid,"completed")
        return rid

    def judge(ids, failed=()):
        rows=profile(r,scope)["history"]
        for i,rid in enumerate(ids):
            row=next(x for x in rows if x["run_id"]==rid)
            review(r,scope,row,"return" if i in failed else "pass",["knowledge"] if i in failed else [])

    judge([work(i,1) for i in range(5)])
    baseline = feed()["groups"][0]
    assert baseline["evidence"]["trend"]=="insufficient" and baseline["share"]
    ids = [work(i) for i in range(5,16)]
    judge(ids[:10], (6,8,9))
    extra = profile(r,scope)["history"][0]
    review(r,scope,extra,"return",["infrastructure"])
    data=feed()
    g=data["groups"][0]
    assert len(data["groups"])==2 and g["total"]==10
    assert g["history_turns"]==0 and baseline["history_turns"]==1 and g["max_output_tokens"]==32
    assert g["release"] is None
    assert g["evidence"]["trend"]=="decline" and g["start"] and not g["share"]
    assert [w["passed"] for w in g["history"]]==[5,2] and g["current"]["avg_cost"]==21
    assert "私有案例" not in str(data) and "synthetic-only" not in str(data)
    assert len(calls)==16
    if "--studio" in sys.argv:
        from check_learning_studio import exercise
        exercise(cli, bridge, pid)
        assert feed()["plan"] is None and len(calls)==16
        return

    def decide(key, item, action, error=None, note="合成複核與練習"):
        p=dict(scope=scope,config=item["config"],stamp=item["stamp"],action=action,note=note)
        rec=r(key,"learning.decide",error,**p)
        if not error:
            assert rec==r(key,"learning.decide",**p)
        return rec

    decide("early",g,"complete","learning_denied")
    decide("no",g,"share","learning_denied")
    decide("bad",g,"start","sensitive_input","API_KEY=synthetic")
    act(r,"freeze",agent_id=agent)
    decide("freeze",g,"start","learning_denied")
    act(r,"restore",agent_id=agent)
    decide("start",g,"start")
    decide("stale",g,"start","learning_stale")
    restart(clean=True)
    assert feed()["plan"]["evidence"]==g["evidence"]
    review(r,scope,profile(r,scope)["history"][0],"pass",[])
    assert feed()["groups"][0]["progress"]["count"]==0
    judge([work(i) for i in range(16,20)])
    early=feed()["groups"][0]
    assert early["progress"]["count"]==4 and not early["complete"]
    decide("early2",early,"complete","learning_denied")
    judge([work(20)])
    final=feed()["groups"][0]
    assert final["complete"] and final["share"] and final["evidence"]["trend"]=="growth"
    decide("outdated",early,"complete","learning_stale")
    decide("complete",final,"complete")
    assert not feed()["plan"]
    peer=org(r,"new","hire",department_id=dept,name="Sky",placement=dict(project_id=pid))
    lesson="先核對報價日期、幣別與付款週期，再換算月均費用。"
    source=decide("share",feed()["groups"][0],"share",note=lesson)["source_id"]
    assert r("peer","memory.get",project_id=pid,session_id=peer["session_id"],source_id=source)["text"]==lesson
    r("blocked","memory.get","memory_denied",**outsider,source_id=source)
    r("revoke","memory.revoke",**scope,source_id=source)
    r("blocked2","memory.get","memory_denied",project_id=pid,session_id=peer["session_id"],source_id=source)
    assert len(calls)==21 and len(feed()["log"])==3
    # Removing all observations via corrections must not trap an open plan.
    for sample in baseline["evidence"]["recent"][:2]:
        review(r,scope,sample,"return",["knowledge"])
    changed=next(x for x in feed()["groups"] if x["config"]==baseline["config"])
    decide("corrected-plan",changed,"start")
    for sample in changed["evidence"]["recent"]:
        review(r,scope,sample,"unknown",[])
    empty=feed()["groups"][0]
    assert empty["tracking"] and empty["total"]==0 and not empty["complete"]
    decide("close-empty",empty,"cancel")
    assert not feed()["plan"] and len(calls)==21
    print("Learning windows, Skill receipts, corrections, training, isolation, restart, sharing and revocation OK")
