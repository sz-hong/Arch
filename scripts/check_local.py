"""Link a real Git folder, work in isolated copies and prove the Owner folder never changes."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from check_storage import check
from navigation import visit


def git(folder, *args):
    return subprocess.run(
        ["git", "-c", "user.name=Owner", "-c", "user.email=owner@example.invalid", *args],
        cwd=folder, check=True, capture_output=True, text=True).stdout


def snapshot(folder):
    """Every path, its content and modification time, including .git."""
    return {str(p.relative_to(folder)): (
        p.lstat().st_mtime_ns, p.lstat().st_mode,
        hashlib.sha256(p.read_bytes()).hexdigest() if p.is_file() else None,
    ) for p in folder.rglob("*")}


def sample(folder):
    """Larger than the managed workspace allows, with work in progress."""
    folder.mkdir()
    git(folder, "init", "-q", "-b", "develop")
    hook = folder / ".git/hooks/post-checkout"
    hook.parent.mkdir(exist_ok=True)
    hook.write_text(f"#!/bin/sh\ntouch '{folder.parent}/hook-ran'\n")
    hook.chmod(0o755)
    for i in range(300):
        (folder / f"page{i}.txt").write_text(f"{i}\n")
    (folder / "大檔.bin").write_bytes(os.urandom(200_000))
    (folder / ".env.example").write_text("PORT=\n")
    git(folder, "add", ".")
    git(folder, "commit", "-qm", "第一版")
    (folder / "page1.txt").write_text("編輯到一半\n")
    (folder / "secret.local").write_text("synthetic\n")
    return folder


def status(request, project):
    return request(os.urandom(8).hex(), "local.status", project_id=project)


def settled(request, project):
    for _ in range(200):
        data = status(request, project)
        if not any(w["state"] in ("preparing", "closing") for w in data["workspaces"]):
            return data
        time.sleep(0.05)
    raise TimeoutError("workspace")


def backend(home):
    def scenario(request, cli, restart):
        shop, copies = sample(home / "shop"), home / "data/Arch-workspaces"
        before = snapshot(shop)
        project = request("p", "project.create", name="點餐系統")["project_id"]
        other = request("q", "project.create", name="其他")["project_id"]
        assert status(request, project)["repo"] is None

        # Folders that cannot be used are refused with a reason.
        (home / "plain").mkdir()
        for i, (path, code) in enumerate((
            ("shop", "repo_path"), (home / "none", "repo_missing"), (home / "plain", "repo_not_git"),
            (shop / ".git", "repo_not_git"), (home / "data/Arch", "repo_reserved"), (home, "repo_reserved"),
        )):
            request(f"bad{i}", "local.link", code, project_id=project, path=str(path))
        request("early", "local.open", "repo_unlinked", project_id=project, title="訂單頁")
        linked = request("link", "local.link", project_id=project, path=str(shop) + "/")
        assert request("link", "local.link", project_id=project, path=str(shop) + "/") == linked
        request("link", "local.link", "id_conflict", project_id=other, path=str(shop))
        request("twice", "local.link", "repo_linked", project_id=other, path=str(shop))
        repo = status(request, project)["repo"]
        assert (repo["branch"], repo["subject"], repo["changes"], repo["error"]) == ("develop", "第一版", 2, None), repo

        # A workspace holds the committed files only, on its own branch and without a remote.
        opened = request("open", "local.open", project_id=project, title="訂單頁")
        assert request("open", "local.open", project_id=project, title="訂單頁") == opened
        work, = settled(request, project)["workspaces"]
        copy = Path(work["path"])
        assert work["state"] == "open" and copy.parent == copies, work
        assert copies.stat().st_mode & 0o777 == 0o700
        assert (copy / "page1.txt").read_text() == "1\n" and not (copy / "secret.local").exists()
        assert (copy / "大檔.bin").read_bytes() == (shop / "大檔.bin").read_bytes()
        assert git(copy, "branch", "--show-current").strip() == work["branch"]
        assert git(copy, "rev-parse", "HEAD").strip() == work["base"] == repo["head"]
        assert not git(copy, "remote") and not (copy / ".git/objects/info/alternates").exists()
        (copy / "page2.txt").write_text("Agent\n")
        git(copy, "commit", "-qam", "agent")
        request("held", "local.unlink", "local_open", project_id=project)
        assert snapshot(shop) == before and not (home / "hook-ran").exists()

        # Copies survive a restart. One interrupted halfway is reported and can be removed.
        request("half", "local.open", project_id=project, title="中斷")
        restart()
        states = {w["title"]: w for w in settled(request, project)["workspaces"]}
        assert states["訂單頁"]["state"] == "open" and not states["訂單頁"]["missing"]
        assert states["中斷"]["state"] in ("open", "failed")
        request("other", "local.close", "local_busy", project_id=other, workspace_id=work["workspace_id"])
        outside = home / "outside"
        outside.mkdir()
        (outside / "keep").write_text("keep")
        (copy / "link").symlink_to(outside)
        for i, w in enumerate(states.values()):
            request(f"close{i}", "local.close", project_id=project, workspace_id=w["workspace_id"])
        assert not settled(request, project)["workspaces"] and not list(copies.iterdir())
        assert (outside / "keep").exists()

        # A moved folder is reported. Unlinking only forgets it.
        shop.rename(home / "moved")
        assert status(request, project)["repo"]["error"] == "repo_missing"
        (home / "moved").rename(shop)
        request("unlink", "local.unlink", project_id=project)
        assert snapshot(shop) == before

        # A new project starts with one commit, so work can begin at once.
        for i, (name, code) in enumerate((("../x", "repo_name"), (".git", "repo_name"), ("shop", "repo_exists"))):
            request(f"name{i}", "local.create", code, project_id=project, parent=str(home), name=name)
        request("new", "local.create", project_id=project, parent=str(home), name="點餐 系統")
        request("new", "local.create", project_id=project, parent=str(home), name="點餐 系統")
        repo = status(request, project)["repo"]
        assert repo["created"] and (repo["branch"], repo["changes"]) == ("main", 0), repo
        for i in range(8):
            request(f"many{i}", "local.open", project_id=project, title=f"工作 {i}")
        request("many", "local.open", "local_limit", project_id=project, title="太多")
        assert all(w["state"] == "open" for w in settled(request, project)["workspaces"])
        request("archive", "project.archive", project_id=project)
        request("late", "local.open", "not_found", project_id=project, title="封存後")

    check(home, scenario, model=False)


def studio(home):
    def scenario(request, cli, restart):
        from check_gateway import connect_studio
        from check_studio import expect, run

        shop = sample(home / "shop")
        before = snapshot(shop)
        request("p", "project.create", name="點餐系統")

        def exercise(page):
            picks = [None, str(shop), str(home)]
            page.expose_function("testPick", lambda: picks.pop(0))
            connect_studio(page, cli)
            page.add_init_script("""const invoke=window.__TAURI_INTERNALS__.invoke
            window.__TAURI_INTERNALS__.invoke=(command,args)=>command==='choose_folder'?testPick():invoke(command,args)""")
            page.reload()

            def shot(name):
                if folder := os.getenv("ARCH_SHOTS"):
                    page.screenshot(path=str(Path(folder) / f"local-{name}.png"))

            visit(page, "專案資料夾")
            panel = page.locator(".localProject")
            existing = panel.get_by_role("form", name="使用現有專案")
            path = existing.get_by_label("專案資料夾")
            choose = existing.get_by_role("button", name="選擇")
            path.fill(str(home / "none"))
            choose.click()  # Cancelling the dialog keeps the field.
            expect(path).to_have_value(str(home / "none"))
            shot("start")
            existing.get_by_role("button", name="連接專案").click()
            expect(panel.get_by_role("alert")).to_contain_text("找不到這個資料夾")
            choose.click()
            expect(path).to_have_value(str(shop))
            existing.get_by_role("button", name="連接專案").click()
            repo = panel.get_by_role("region", name="已連接的專案")
            expect(repo).to_contain_text("develop")
            expect(repo).to_contain_text("有 2 個項目尚未提交")

            panel.get_by_label("工作名稱").fill("新增訂單頁面")
            panel.get_by_role("button", name="建立工作區").click()
            work = panel.get_by_role("article", name="新增訂單頁面")
            expect(work).to_contain_text("可使用")
            expect(work).to_contain_text("從 develop 的")
            shot("workspace")
            repo.get_by_role("button", name="中斷連接").click()
            repo.get_by_role("button", name="確認中斷").click()
            expect(panel.get_by_role("alert")).to_contain_text("請先刪除所有工作區")
            work.get_by_role("button", name="刪除工作區").click()
            expect(work).to_contain_text("無法復原")
            work.get_by_role("button", name="確認刪除").click()
            expect(work).to_have_count(0)
            repo.get_by_role("button", name="中斷連接").click()
            repo.get_by_role("button", name="確認中斷").click()

            new = panel.get_by_role("form", name="建立新專案")
            expect(new.get_by_label("新資料夾名稱")).to_have_value("點餐系統")
            new.get_by_role("button", name="選擇").click()
            new.get_by_role("button", name="建立並連接").click()
            expect(repo).to_contain_text("main")
            expect(repo).to_contain_text("建立專案")
            assert (home / "點餐系統/.git").is_dir()
            assert snapshot(shop) == before
            page.set_viewport_size(dict(width=680, height=640))
            assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
            shot("narrow")

        run(exercise)

    check(home, scenario)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch-local-") as root:
        (studio if "--studio" in sys.argv else backend)(Path(root).resolve())
    print("Local project folders OK")
