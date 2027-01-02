"""Operates the real Linux key window on a virtual display, as a person would."""
from concurrent.futures import ThreadPoolExecutor
import os
import subprocess
import time

MODES = {("bind", "model"): "--bind-key-dialog", ("forget", "model"): "--forget-key",
         ("bind", "cloud"): "--bind-cloud-key-dialog", ("forget", "cloud"): "--forget-cloud-key",
         ("bind", "release"): "--bind-release-key-dialog", ("forget", "release"): "--forget-release-key"}


class Display:
    def __enter__(self):
        ours, theirs = os.pipe()
        self.server = subprocess.Popen(["Xvfb", "-displayfd", str(theirs), "-screen", "0", "1000x700x24",
                                        "-nolisten", "tcp"], pass_fds=[theirs], stderr=subprocess.DEVNULL)
        os.close(theirs)
        with os.fdopen(ours) as pipe:
            self.name = ":" + pipe.readline().strip()
        assert self.name != ":", "Xvfb did not start"
        # Programs started later open their windows here.
        os.environ.pop("WAYLAND_DISPLAY", None)
        os.environ.update(DISPLAY=self.name, GDK_BACKEND="x11")
        return self

    def __exit__(self, *_):
        self.server.terminate()
        self.server.wait(timeout=10)

    def manage(self, cli, action, kind, target, keys=(), shot=None):
        """Runs the helper the way the desktop shell does. `keys` are typed or pressed in order."""
        def tool(*args):
            return subprocess.run(["xdotool", *args], capture_output=True, text=True, timeout=15)

        with ThreadPoolExecutor(1) as helpers:
            child = helpers.submit(cli, MODES[action, kind], *target)
            if action == "bind":
                for _ in range(100):
                    assert not child.done(), child.result()
                    window = tool("search", "--onlyvisible", "--name", "^Arch · ").stdout.split()
                    if window:
                        break
                    time.sleep(.1)
                assert window, "the key window did not open"
                tool("windowfocus", "--sync", window[-1])
                time.sleep(.5)
                for press, text in keys:
                    tool(*(["key", text] if press else ["type", "--delay", "15", text]))
                    if shot and not press:
                        time.sleep(.3)
                        subprocess.run(["import", "-window", "root", shot], check=True)
            done = child.result(timeout=25)
        assert not any(text in done.stdout + done.stderr for press, text in keys if not press), "the key leaked"
        # The desktop shell reports the same outcomes.
        reasons = [r for r in ("invalid_credential", "credential_missing") if r in done.stderr]
        return dict(saved=done.stdout.startswith("Credential "),
                    error=(reasons or ["binding_failed"])[0] if done.returncode else None)

    def connect(self, page, cli, keys, shot=None):
        """Lets the page open the window. Edit `keys` before each click. Call after connect_studio."""
        page.expose_function("testKey", lambda args: self.manage(
            cli, args["action"], args["kind"], args["target"], keys, shot))
        page.add_init_script("""const passKey=window.__TAURI_INTERNALS__.invoke
        window.__TAURI_INTERNALS__.invoke=async(command,args)=>{
          if(command!=='manage_key')return passKey(command,args)
          const result=await testKey(args)
          if(result.error)throw result.error
          return result.saved
        }""")
