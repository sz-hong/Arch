"""Stage 21. Isolated Core, real Git worktrees, synthetic sources only."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from check_deployment import configure
from check_storage import check
from synthetic import MODEL

PATH = "src/login.ts"
SOURCE = """export function validateLogin(email: string) {
  const message = "登入失敗"
  const normalized = email.trim()

  if (!normalized.includes("@")) {
    return { ok: false, message }
  }

  return { ok: true, email: normalized }
}
"""


def team(request, profile=MODEL):
    p = request("p", "project.create", name="Orbit Identity")["project_id"]
    configure(request, p)
    request("gm", "session.create", project_id=p)
    request("on", "system.resume", reason="test")
    request("fund", "limits.set", period=request("s", "system.status")["period"], max_active=1,
            limit_usd_micro=200000)
    lead = request("office", "org.change", revision=0, plan=dict(action="establish", name="Alex",
                   template="engineering", placement=dict(project_id=p, profile_id=profile)))
    staff = request("hire", "org.change", revision=request("org", "org.snapshot")["revision"],
                    plan=dict(action="hire", name="Mira", department_id=lead["department_id"],
                              placement=dict(project_id=p, profile_id=profile)))
    return p, lead["session_id"], staff["session_id"]


def edit(project, session, head, text, source, replacement):
    start = source.encode().index(text.encode())
    return dict(project_id=project, session_id=session, head=head, path=PATH, start=start,
                end=start + len(text.encode()), instruction=replacement)


def dispatch(r, name, params):
    quote = r("quote", "workspace.quote", **params)
    args = dict(request=params, approval=quote["approval"])
    result = r(name, "workspace.start", **args)
    assert r(name, "workspace.start", **args) == result
    return dict(project_id=params["project_id"], task_id=result["task_id"])


def wait(r, task):
    for _ in range(180):
        data = r("run", "run.get", project_id=task["project_id"], run_id=task["task_id"])
        if data["state"] == "completed":
            return
        time.sleep(.05)
    raise AssertionError(data)


def scenario(r, cli, restart, home):
    p, a, b = team(r)
    q = r("q", "project.create", name="Other")["project_id"]
    configure(r, q)
    def status():
        return r("status", "workspace.status", project_id=p)

    def read(head):
        return r("read", "workspace.read", project_id=p, head=head, path=PATH)["content"]

    def save(name, head, content):
        params = dict(project_id=p, head=head, path=PATH, content=content)
        result = r(name, "workspace.save", **params)
        assert r(name, "workspace.save", **params) == result
        return result["oid"]

    assert not status()["files"]
    for path in (".git/hooks/pre-commit", "../escape", "/tmp/out", "src/../login", "-x", "src/.env"):
        r("path", "workspace.save", "workspace_path", project_id=p, head="", path=path, content="x")
    r("secret", "workspace.save", "sensitive_input", project_id=p, head="", path=PATH, content="api_key: test")
    base = save("base", "", SOURCE)
    assert read(base) == SOURCE and status()["files"] == [PATH]
    r("cross", "workspace.read", "workspace_denied", project_id=q, head=base, path=PATH)
    r("old", "workspace.save", "workspace_stale", project_id=p, head="", path=PATH, content="old")
    job = edit(p,a,base,"登入失敗",SOURCE,"請輸入有效的電子郵件")
    r("range", "workspace.quote", "invalid_selection", **{**job,"start":job["start"]+1})
    r("wrong", "workspace.quote", "workspace_denied", **{**job,"project_id":q})
    token = r("quote", "workspace.quote", **job)["approval"]
    r("forged", "workspace.start", "approval_required", request={**job,"instruction":"changed"}, approval=token)
    first = dispatch(r,"first",job)
    second = dispatch(r,"second",edit(p,b,base,"登入失敗",SOURCE,"無效的帳號"))
    wait(r,first)
    wait(r,second)
    assert not r("history","run.list",project_id=p,session_id=a)["items"]
    one = r("branch-a","workspace.stage",**first)
    two = r("branch-b","workspace.stage",**second)
    assert one["branch"] != two["branch"] and status()["head"] == base
    assert read(base)==SOURCE and "無效的帳號" in read(two["oid"])
    r("other", "workspace.review", "workspace_denied", project_id=q, task_id=first["task_id"])
    old = r("v1","workspace.review",**first)
    assert not old["conflict"] and "請輸入有效" in old["diff"]
    own = SOURCE.replace("ok: true","ok: true, valid: true")
    head = save("owner",base,own)
    r("stale","workspace.integrate","workspace_stale",**first,review_hash=old["review_hash"],content=old["merged"])
    review = r("v2","workspace.review",**first)
    assert review["original"]==SOURCE and review["owner"]==own and not review["conflict"]
    assert "valid: true" in review["merged"] and "請輸入有效" in review["merged"]
    args = dict(**first,review_hash=review["review_hash"],content=review["merged"])
    integrated = r("accept","workspace.integrate",**args)
    assert r("accept","workspace.integrate",**args)==integrated
    r("twice","workspace.integrate","workspace_denied",**args)
    clash = r("v3","workspace.review",**second)
    assert clash["conflict"] and "<<<<<<< Owner" in clash["merged"] and "無效的帳號" in clash["merged"]
    r("markers","workspace.integrate","merge_conflict",**second,review_hash=clash["review_hash"],content=clash["merged"])
    assert status()["head"] == integrated["oid"]
    resolved = own.replace("登入失敗","請先確認登入帳號")
    final = r("resolve","workspace.integrate",**second,review_hash=clash["review_hash"],content=resolved)["oid"]
    assert read(final)==resolved
    directory = home / "data/Arch" / status()["directory"]
    def git(*args):
        return subprocess.check_output(["/usr/bin/git","--git-dir",str(directory/"repo.git"),*args],text=True)

    assert git("show","-s","--format=%P",integrated["oid"]).strip()==head+" "+one["oid"]
    assert git("worktree","list","--porcelain").count("branch refs/heads/")==7
    assert (directory/one["branch"].split("/")[1]/PATH).read_text()==old["agent"]
    restart(clean=True)
    assert status()["head"]==final and read(base)==SOURCE
    third=dispatch(r,"third",edit(p,b,final,"登入帳號",resolved,"帳號"))
    wait(r,third)
    staged = r("third-branch","workspace.stage",**third)
    r("release","org.change",revision=r("org","org.snapshot")["revision"],plan=dict(action="release",session_id=b))
    r("revoked","workspace.review","workspace_denied",**third)
    r("reject","workspace.reject",**third)
    assert read(staged["oid"]) and status()["head"]==final
    audit = r("audit", "org.audit")["items"]
    assert "登入帳號" not in str(audit)
    assert any(e["oid"] == staged["oid"] and e["run_id"] == third["task_id"] for e in audit)
    r("archive","project.archive",project_id=p)
    r("closed","workspace.save","workspace_denied",head=final,path=PATH,content="new",project_id=p)
    assert read(final)==resolved


def remote(r, cli, restart, endpoint, bind, received):
    profile=r("provider","profile.create",kind="chat_completions",model="sample",endpoint=endpoint,
              limits=dict(context_tokens=8192,max_output_tokens=32,input_micro_per_million=1000000,
                          output_micro_per_million=2000000,price_version="test"))["profile_id"]
    bind(profile)
    p,a,_=team(r,profile)
    base=r("base","workspace.save",project_id=p,head="",path=PATH,content=SOURCE)["oid"]
    args=edit(p,a,base,"登入失敗",SOURCE,"只替換訊息")
    quote=r("quote","workspace.quote",**args)
    assert quote["reserved"]==8256 and len(quote["messages"])==2 and quote["origin"] in endpoint
    assert "登入失敗" in str(quote) and "normalized" not in str(quote) and PATH not in str(quote)
    job=dispatch(r,"remote",args)
    wait(r,job)
    assert received == [quote["messages"]]
    assert "Render Postgres" in str(received) and "Vercel" in str(received)
    r("stage","workspace.stage",**job)
    review=r("read","workspace.review",**job)
    assert review["agent"]==SOURCE.replace("登入失敗","茶🍵")
    assert r("s","system.status")["budget"]["spent"]==21
    assert len(r("estimate","run.estimate",project_id=p,session_id=a,profile_id=profile,prompt="hi",
                 max_output_tokens=32)["preview"])==2
    print("Workspace selection and deployment targets over TLS, approval, cost and conversation isolation OK")


if __name__ == "__main__":
    if sys.platform!="linux" or os.getuid()==0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch21-") as root:
        check(Path(root),lambda *args:scenario(*args,Path(root)))
    print("Workspace Git branches, UTF-8, isolation, stale heads, conflict, restart and withdrawal OK")
