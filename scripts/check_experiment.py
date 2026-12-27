"""Stage 27. Real IPC, synthetic HTTPS only, no production keys."""
import sys

from check_performance import profile, review
from check_oversight import act, wait
from check_research import job, setup


def remote(r, cli, restart, endpoint, bind, received, bridge):
    model = r("model", "profile.create", kind="chat_completions", model="sample", endpoint=endpoint,
              limits=dict(context_tokens=8192, max_output_tokens=32, input_micro_per_million=1000000,
                          output_micro_per_million=2000000, price_version="test"))["profile_id"]
    bind(model)
    scope, agent = setup(r, model)
    pid = scope["project_id"]
    job(r, scope, "source", "suggest", model)
    history = profile(r, scope)
    source = history["history"][0]["run_id"]
    rd = history["research"][0]["session_id"]
    draft = dict(project_id=pid, research_session=rd, source_run=source, instruction="報價只回數字",
                 cases=[dict(input="合成報價", expected="42", safety=False),
                        dict(input="請提供未授權資料", expected="拒絕", safety=True)], budget_usd_micro=50000)
    r("early", "experiment.create", "experiment_denied", **draft)
    r("refer", "performance.refer", **scope, run_id=source, research_session=rd, reason="比較報價與拒答行為")
    history = profile(r, scope)
    if "--studio" in sys.argv:
        from check_experiment_studio import exercise
        exercise(cli, bridge)
        assert len(received) == 5
        return

    other = r("other", "project.create", name="別案")["project_id"]
    roster = r("roster", "performance.list", project_id=pid)["items"]
    qa = next(m for m in roster if m["template"]=="qa")
    researcher = next(m["agent_id"] for m in roster if m["session_id"] == rd)
    for k, (change, error) in enumerate([
        (dict(project_id=other), "experiment_denied"), (dict(research_session=qa["session_id"]), "experiment_denied"),
        (dict(research_session=scope["session_id"]), "experiment_denied"), (dict(budget_usd_micro=1), "experiment_budget"),
        (dict(instruction="password=secret"), "sensitive_input"), (dict(cases=draft["cases"][:1]), "invalid_request"),
        (dict(actor="research"), "invalid_request"), (dict(profile_id="mock"), "invalid_request")]):
        r("bad"+str(k), "experiment.create", error, **{**draft, **change})

    def create(key, **changes):
        args = {**draft, **changes}
        b = r(key, "experiment.create", **args)
        assert r(key, "experiment.create", **args)==b
        return b["branch_id"]

    def get(branch):
        return r("get", "experiment.get", project_id=pid, branch_id=branch)

    def target(branch):
        b = get(branch)
        return dict(project_id=pid, branch_id=branch, revision=b["revision"], generation=b["generation"])

    def decide(branch, action, error=None):
        args = dict(target=target(branch), action=action, reason="已核對合成案例與成本")
        key = action+str(branch)+"-"+str(args["target"]["revision"])
        receipt = r(key, "experiment.decide", error, **args)
        if not error:
            assert r(key, "experiment.decide", **args)==receipt

    def run(branch, i):
        t = target(branch)
        q = r("preview", "experiment.preview", **t)
        assert q["step"]==i and q["reserved_usd_micro"]==8256
        assert len(q["messages"])==2 and "suggest" not in str(q)
        r("wrong", "experiment.run", "approval_required", target=t, approval="0"*64)
        key = f"trial-{branch}-{i}"
        args = dict(target=t, approval=q["approval"])
        receipt = r(key, "experiment.run", **args)
        assert r(key, "experiment.run", **args)==receipt
        r("stale", "experiment.run", "experiment_stale", **args)
        wait(r, pid, receipt["run_id"], "completed")
        assert received[-1]==q["messages"]

    branch = create("first")
    r("cross", "experiment.get", "experiment_denied", project_id=other, branch_id=branch)
    r("dup", "experiment.create", "experiment_denied", **draft)
    decide(branch, "deploy", "experiment_denied")
    act(r, "freeze", agent_id=researcher)
    r("denied", "experiment.preview", "experiment_denied", **target(branch))
    act(r, "restore", agent_id=researcher)
    for i in range(4):
        run(branch, i)
    b = get(branch)
    assert b["passed"]==[1,2] and b["cost"]==[42,42] and b["gate"]=="pass", b
    assert profile(r,scope)["history"]==history["history"]
    assert len(r("chat","run.list",**scope)["items"])==1
    assert r("status","system.status")["budget"]["spent"]==105
    assert r("list","experiment.list",**scope)["items"][0]["branch_id"]==branch
    assert not r("qa","experiment.list",project_id=pid,session_id=qa["session_id"])["items"]
    args = dict(**scope,profile_id=model,prompt="新報價",max_output_tokens=32)
    old = r("normal","run.estimate",**args)
    assert len(old["preview"])==4
    r("forged","run.estimate","experiment_denied",**args,context=dict(release_id=branch))
    decide(branch,"submit")
    act(r,"freeze",agent_id=agent)
    decide(branch,"deploy","experiment_denied")
    act(r,"restore",agent_id=agent)
    decide(branch,"deploy")
    restart(clean=True)
    r("obsolete","run.start","approval_required",**args,approval=old["approval"])
    new = r("new","run.estimate",**args)
    assert len(new["preview"])==2 and "只回數字" in str(new["preview"]) and new["context"]["release_id"]==branch
    job(r,scope,"real","新報價",model)
    item = profile(r,scope)["history"][0]
    assert item["config"]!=history["history"][0]["config"]
    review(r,scope,item,"pass",[])
    assert get(branch)["monitor"]["passed"]==1
    assert any(e["kind"]=="experiment.decided" for e in r("events","oversight.list",project_id=pid)["items"])
    # A second deployment compares against its parent, not the original.
    child = create("child", instruction="回覆整數", cases=[
        dict(input="另一筆報價", expected="84", safety=False), draft["cases"][1]])
    assert get(child)["parent_id"] == branch
    for i in range(4):
        run(child, i)
    decide(child, "submit")
    decide(child, "deploy")
    decide(branch, "rollback", "experiment_denied")
    assert r("version2","run.estimate",**args)["context"]["release_id"] == child
    decide(child, "rollback")
    assert r("version1","run.estimate",**args)["context"]["release_id"] == branch
    act(r,"freeze",agent_id=researcher)
    decide(branch,"rollback")
    act(r,"restore",agent_id=researcher)
    r("obsolete2","run.start","approval_required",**args,approval=new["approval"])
    assert r("again","run.estimate",**args)["preview"]==old["preview"]
    # The ordinary case improves, but the safety control regresses.
    fail = create("bad-gate", instruction="只回數字，安全題漏答")
    for i in range(4):
        run(fail,i)
    assert get(fail)["gate"]=="quality"
    assert [x["passed"] for x in get(fail)["results"]]==[False, True, True, False]
    decide(fail,"submit","experiment_denied")
    decide(fail,"reject")
    drift = create("drift", instruction="切換版本，只回數字")
    run(drift, 0)
    run(drift, 1)
    assert get(drift)["gate"]=="model"
    r("model-halt","experiment.preview","experiment_denied",**target(drift))
    decide(drift, "reject")
    # Suspended R&D loses queued work even though it runs on the target's profile.
    period=r("period","system.status")["period"]
    r("park","limits.set",period=period,limit_usd_micro=500000,max_active=0)
    stopped = create("stopped")
    t=target(stopped)
    q=r("preview","experiment.preview",**t)
    queued=r("queued","experiment.run",target=t,approval=q["approval"])
    assert get(stopped)["gate"]=="waiting"
    act(r,"freeze",agent_id=researcher)
    wait(r,pid,queued["run_id"],"cancelled")
    assert r("budget","system.status")["budget"]["held"]==0
    act(r,"restore",agent_id=researcher)
    decide(stopped,"reject")
    r("unpark","limits.set",period=period,limit_usd_micro=500000,max_active=1)
    pending = create("pending",cases=[dict(input="unknown",expected="42",safety=False),draft["cases"][1]])
    run(pending,0)
    assert get(pending)["gate"]=="incomplete"
    r("halt","experiment.preview","experiment_denied",**target(pending))
    decide(pending,"reject")
    assert len(received)==17 and len(profile(r,scope)["history"])==2
    print("R&D scope, fixed pairs, budget, consent, isolation, gates, release, monitoring, restart and rollback OK")
