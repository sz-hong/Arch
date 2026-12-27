"""Stage 28. Real managed Postgres, IPC and TLS with synthetic providers."""
import sys

from check_research import setup, team, job, until, decide
from check_performance import profile, review
from check_oversight import act, wait


def remote(r, cli, restart, endpoint, bind, received, bridge):
    def model(name):
        result = r(name, "profile.create", kind="chat_completions", model=name, endpoint=endpoint,
                   limits=dict(context_tokens=8192, max_output_tokens=32, input_micro_per_million=1000000,
                               output_micro_per_million=2000000, price_version="test"))
        bind(result["profile_id"])
        return result["profile_id"]

    original = model("sample")
    alternate = model("alternate")
    scope, owner = setup(r, original, staffed=False)
    pid = scope["project_id"]
    rd = team(r, pid, "research", "Rowan", alternate)
    for i in range(3):
        job(r, scope, f"sample-{i}", f"庫存檢查 {i} 1", original)
    study = until(r, pid, "queued", "Rule")

    def feed():
        return r("opportunities", "autonomy.list", project_id=pid)

    assert not feed()["items"][0]["ready"] and len(received)==3
    qa = team(r, pid, "qa", "Quinn")
    study = until(r, pid, "verified", "Rule")
    item = feed()["items"][0]
    assert item["ready"] and item["fresh"] and item["holdout"]["passed"]
    assert item["signals"]==["quality","repeat"] and item["mismatches"]==3
    assert item["budgets"]==dict(model=49536, skill=49536, prompt=49536, workflow=24768)
    assert "庫存檢查 0 1" not in str(item) and "expected" not in str(item)
    assert "allowed-tools" not in item["holdout"]["skill"]
    for row in profile(r, scope)["history"][:2]:
        review(r, scope, row, "return", ["knowledge"])
    assert feed()["alerts"][0]["returns"]==2 and len(received)==3
    if "--studio" in sys.argv:
        from check_autonomy_studio import exercise
        exercise(cli, bridge)
        assert len(received)==6
        return

    def draft(mode):
        current = feed()["items"][0]
        return dict(project_id=pid, study_id=item["study_id"], revision=current["revision"],
                    generation=current["generation"], mode=mode, budget_usd_micro=current["budgets"][mode])

    def create(mode):
        d = draft(mode)
        receipt = r("open-"+mode+str(d["revision"]), "autonomy.open", **d)
        assert r("open-"+mode+str(d["revision"]),"autonomy.open", **d)==receipt
        r("copy-"+mode+str(d["revision"]), "autonomy.open", "autonomy_stale", **d)
        return receipt["branch_id"]

    def get(branch):
        return r("get","experiment.get",project_id=pid,branch_id=branch)

    def target(branch):
        b = get(branch)
        return dict(project_id=pid,branch_id=branch,revision=b["revision"],generation=b["generation"])

    def decision(branch, action, error=None):
        t=target(branch)
        r(action+str(branch),"experiment.decide",error,target=t,action=action,reason="合成保留題已複核")

    def evaluate(branch, mode, count):
        assert get(branch)["cases"][0]["expected"] is None
        for i in range(count):
            t=target(branch)
            q=r("preview","experiment.preview",**t)
            assert q["step"]==(2*i if mode=="workflow" else i)
            assert len(q["messages"])==2
            assert q["model"]==("alternate" if mode=="model" and i%2 else "sample")
            if mode=="model" and i%2:
                assert received[-1]==q["messages"]
            assert "Mira" not in str(q) and "庫存檢查 0 1" not in str(q)
            key=f"try-{mode}-{i}"
            job_run=r(key,"experiment.run",target=t,approval=q["approval"])
            assert r(key,"experiment.run",target=t,approval=q["approval"])==job_run
            wait(r,pid,job_run["run_id"],"completed")
            assert received[-1]==q["messages"]
        b=get(branch)
        if "--same-report" in sys.argv:
            assert b["gate"]=="model"
            decision(branch,"submit","experiment_denied")
            return
        assert b["gate"]=="pass" and b["passed"]==[1,3], b
        assert b["cost"]==[63,0 if mode=="workflow" else 63]
        decision(branch,"submit")
        if mode!="prompt":
            decision(branch,"deploy","experiment_denied")
            decision(branch,"endorse")
            assert get(branch)["action"]=="endorse"
        else:
            decision(branch,"endorse","experiment_denied")
            decision(branch,"deploy")

    d=draft("model")
    other=r("other","project.create",name="其他專案")["project_id"]
    assert not r("cross","autonomy.list",project_id=other)["items"]
    r("wrong","autonomy.open","autonomy_denied",**{**d,"project_id":other})
    r("fake","autonomy.open","invalid_request",**d,instruction="x")
    r("cheap","autonomy.open","experiment_budget",**{**d,"budget_usd_micro":1})
    r("stale","autonomy.open","autonomy_stale",**{**d,"revision":0})
    r("fake-test","run.estimate","experiment_denied",**scope,profile_id=original,
      context=dict(benchmark=1),prompt="測試",max_output_tokens=32)
    period=r("budget","system.status")["period"]
    r("low","limits.set",period=period,max_active=1,limit_usd_micro=10000)
    r("limited","autonomy.open","budget_exceeded",**d)
    r("normal","limits.set",period=period,max_active=1,limit_usd_micro=500000)
    branch=create("model")
    act(r,"freeze",agent_id=qa["agent_id"])
    assert not get(branch)["eligible"]
    r("block","experiment.preview","experiment_denied",**target(branch))
    act(r,"restore",agent_id=qa["agent_id"])
    assert len(received)==3
    if "--same-report" in sys.argv:
        evaluate(branch, "model", 2)
        print("Same reported model blocks cross-model endorsement OK")
        return
    evaluate(branch, "model", 6)
    assert not profile(r,dict(project_id=pid,session_id=rd["session_id"]))["history"]
    first = create("workflow")
    evaluate(first, "workflow", 3)
    proof = get(first)["proof"]
    evaluate(create("skill"), "skill", 6)
    evaluate(create("prompt"), "prompt", 6)
    restart(clean=True)
    assert len(feed()["items"])==1 and len(feed()["items"][0]["branches"])==4
    assert len(profile(r,scope)["history"])==3 and len(received)==24
    assert r("balance","system.status")["budget"]["spent"]==24*21
    before = r("preview","run.estimate",**scope,profile_id=original,prompt="新工作",max_output_tokens=32)
    assert "工作指引" in str(before)
    decision(feed()["items"][0]["branches"]["prompt"],"rollback")
    decide(r,"retry",study)
    until(r,pid,"verified","Rule")
    retry = create("workflow")
    assert get(first)["proof"] == proof != get(retry)["proof"]
    assert not get(first)["eligible"] and get(first)["local_checks"] == [True]*3
    job(r,scope,"cost-a","高成本測試甲",original)
    job(r,scope,"cost-b","高成本測試乙",original)
    alert = feed()["alerts"][0]
    assert alert["signals"] == ["quality","cost"] and alert["cost"] == 3*21 + 2*5504
    r("park","limits.set",period=period,max_active=0,limit_usd_micro=500000)
    t=target(retry)
    q=r("preview","experiment.preview",**t)
    queued=r("queued","experiment.run",target=t,approval=q["approval"])
    act(r,"freeze",agent_id=qa["agent_id"])
    wait(r,pid,queued["run_id"],"cancelled")
    assert len(received)==26 and r("released","system.status")["budget"]["held"]==0
    print("Autonomous QA, signals, consent, spend cap, cross-model, skill, workflow, deployment and revoked review OK")
