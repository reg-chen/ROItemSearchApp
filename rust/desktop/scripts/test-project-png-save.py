"""Exercise actual Chromium Canvas -> portable Rust PNG save through the native adapter.

Uses the normal main workspace Save As/Save Current; only the OS file picker
is replaced by the harness-selected absolute path. No Python runtime in app.
"""
import argparse
import base64
import functools
import http.server
import json
import pathlib
import shutil
import struct
import subprocess
import tempfile
import threading
from playwright.sync_api import sync_playwright

root = pathlib.Path(__file__).resolve().parents[3]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("harness", type=pathlib.Path)
parser.add_argument("--chromium", type=pathlib.Path, required=True)
args = parser.parse_args()


def project_from_png(data, width=1320, cover=None):
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    at = 8
    result = None
    image_bytes = 0
    original_cover = None
    while at < len(data):
        n, kind = struct.unpack_from(">I4s", data, at)
        payload = data[at + 8:at + 8 + n]
        if kind == b"IHDR":
            w, h = struct.unpack_from(">II", payload)
            assert w == width and (1 if cover == "custom" else 200) <= h <= 12000
        elif kind == b"iTXt":
            key, envelope = payload.split(b"\x00" * 5, 1)
            assert key == b"ROItemSearchProject" and result is None
            metadata = json.loads(envelope)
            assert metadata.get("cover") == cover
            result = metadata["project"]
        elif kind == b"roCV":
            assert original_cover is None
            original_cover = payload
        elif kind == b"IDAT":
            image_bytes += n
        at += 12 + n
    assert image_bytes > (0 if cover == "custom" else 4096) and result["_roitemsearch_build"]["version"] == 3
    assert (original_cover is not None) == (cover == "combined")
    return result


with tempfile.TemporaryDirectory(prefix="ro-png-save-") as work:
    temp = pathlib.Path(work)
    source, output = temp / "source.json", temp / "report.png"
    shutil.copyfile(root / "rust/fixtures/real_builds/case-001.json", source)
    original = source.read_bytes()
    with (temp / "host.log").open("w") as host_log:
        def host(open_path):
            return subprocess.Popen(
                [str(args.harness.resolve()), str(root / "data"), str(open_path),
                 str(output), str(temp / "preset.json")],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=host_log, text=True, bufsize=1,
            )
        p = host(source)
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(
            http.server.SimpleHTTPRequestHandler, directory=str(root / "rust/desktop/ui")))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        calls = []

        def invoke(command, arguments):
            if command == "main_window_ready":
                return None
            p.stdin.write(json.dumps({"command": command, "args": arguments}, ensure_ascii=False) + "\n")
            p.stdin.flush()
            response = json.loads(p.stdout.readline())
            # Never retain image payload or the large projection in test logs.
            if command == "project_finish_png":
                calls.append((command, {"token": arguments["token"]}, response))
            elif command in ("project_save", "project_save_current") and "token" in (response.get("ok") or {}):
                report = response["ok"]["report"]
                calls.append((command, arguments, {"reportDamage":(report["view"]["calculation"]["damage"] or {}).get("totalMax")}))
            elif command in ("project_open", "project_close", "project_save_current"):
                calls.append((command, arguments, response))
            if "error" in response:
                raise RuntimeError(response["error"])
            return response["ok"]

        try:
            with sync_playwright() as pw:
                browser = pw.chromium.launch(executable_path=str(args.chromium), headless=True, args=["--no-sandbox"])
                page = browser.new_context(viewport={"width": 1510, "height": 900}).new_page()
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.expose_function("rustInvoke", invoke)
                page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
                page.goto(f"http://127.0.0.1:{server.server_port}/")
                page.locator("#toolbar summary", has_text="檔案").wait_for(timeout=60000)

                def file_action(text, exclude=None):
                    page.locator("#toolbar summary", has_text="檔案").click()
                    button = page.locator("#toolbar button", has_text=text)
                    if exclude:
                        button = button.filter(has_not_text=exclude)
                    button.click()

                def status(text):
                    page.locator("#status span", has_text=text).wait_for(timeout=60000)

                def choose_png(mode=None, style="classic"):
                    dialog = page.locator("dialog.confirmation-layer")
                    dialog.wait_for(timeout=60000)
                    if mode is None:
                        dialog.locator("select").select_option(style)
                        dialog.locator(".button-primary").click()
                    else:
                        picks = dialog.locator("select")
                        picks.nth(0).select_option(mode)
                        if mode != "custom":
                            picks.nth(1).select_option(style)
                        dialog.locator(".button-primary").click()
                    dialog.wait_for(state="detached", timeout=60000)

                file_action("Ctrl+O")
                status("已開啟")
                session = next(r["ok"] for c, a, r in reversed(calls) if c == "project_open")
                file_action("匯出 PNG")
                choose_png(style="wide")
                status("已匯出 PNG")
                png = output.read_bytes()
                embedded = project_from_png(png, 1960)
                assert source.read_bytes() == original
                saved = next(r["ok"] for c, a, r in reversed(calls) if c == "project_finish_png")
                assert saved["canSave"] and not saved["replacedSource"]
                assert next(r["reportDamage"] for c, a, r in calls if c == "project_save")
                assert any(c == "project_close" and a["id"] == saved["id"] for c,a,r in calls)
                # Keyboard Save must still target the original JSON, not the exported PNG.
                page.keyboard.press("Control+s")
                status("已儲存")
                assert not page.locator("dialog.confirmation-layer").is_visible()
                assert json.loads(source.read_bytes()) == embedded
                assert output.read_bytes() == png
                assert any(c == "project_save_current" and a["id"] == session["id"] for c,a,r in calls)
                # Explicitly reopen the exported PNG: only then does Ctrl+S write PNG.
                p.terminate()
                p.wait(timeout=10)
                p = host(output)
                page.reload()
                page.locator("#toolbar summary", has_text="檔案").wait_for(timeout=60000)
                file_action("Ctrl+O")
                status("已開啟")
                file_action("Ctrl+S", exclude="Shift")
                choose_png()
                status("已儲存")
                assert project_from_png(output.read_bytes()) == embedded
                assert any(c == "project_save_current" for c, a, r in calls)
                save_count = sum(c == "project_save" for c, a, r in calls)
                file_action("匯出 PNG")
                page.locator("dialog.confirmation-layer").wait_for(timeout=60000)
                assert sum(c == "project_save" for c, a, r in calls) == save_count
                choose_png()
                status("已儲存")
                assert project_from_png(output.read_bytes()) == embedded
                assert sum(c == "project_save" for c, a, r in calls) == save_count + 1
                # Exercise the same user-facing chooser with a source raster.
                portrait = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGP4z8DA8J8BAAf/Af8Bf4mnAAAAAElFTkSuQmCC")
                page.locator('input[type="file"][accept*="image/png"]').set_input_files({
                    "name":"portrait.png", "mimeType":"image/png", "buffer":portrait,
                })
                page.locator(".character-cover-image").wait_for(state="visible")
                file_action("Ctrl+S", exclude="Shift")
                choose_png("combined", "compact")
                status("已儲存")
                assert project_from_png(output.read_bytes(), 2160, "combined") == embedded
                file_action("Ctrl+S", exclude="Shift")
                choose_png("combined", "wide")
                status("已儲存")
                assert project_from_png(output.read_bytes(), 1960, "combined") == embedded
                latest = next(r["ok"] for c, a, r in reversed(calls) if c == "project_finish_png" and "ok" in r)
                recovered = invoke("project_custom_cover", {"id":latest["id"]})
                assert recovered
                file_action("Ctrl+S", exclude="Shift")
                choose_png("custom")
                status("已儲存")
                assert project_from_png(output.read_bytes(), 2, "custom") == embedded
                latest = next(r["ok"] for c, a, r in reversed(calls) if c == "project_finish_png" and "ok" in r)
                assert invoke("project_custom_cover", {"id":latest["id"]}) == recovered
                file_action("Ctrl+S", exclude="Shift")
                choose_png("report")
                status("已儲存")
                assert project_from_png(output.read_bytes()) == embedded
                latest = next(r["ok"] for c, a, r in reversed(calls) if c == "project_finish_png" and "ok" in r)
                assert invoke("project_custom_cover", {"id":latest["id"]}) is None
                png = output.read_bytes()
                # Modified file outside the editor must not be overwritten.
                output.write_bytes(output.read_bytes() + b"EXTERNAL")
                changed = output.read_bytes()
                file_action("Ctrl+S", exclude="Shift")
                choose_png("report")
                status("opened source was changed outside the editor")
                error_dialog = page.locator("dialog.confirmation-layer")
                error_dialog.get_by_role("button", name="確定").click()
                error_dialog.wait_for(state="detached", timeout=60000)
                assert output.read_bytes() == changed
                output.write_bytes(png)
                # A valid configuration without a selected attack can save a
                # real PNG and must not pretend to contain calculated damage.
                bad = dict(latest["draft"], attackSkill=None, attackLevel=None, formulaOverride=None)
                staged = invoke("project_save_current", {"id": latest["id"], "draft": bad})
                assert staged["report"]["view"]["calculation"]["damage"] is None
                image = page.evaluate("""async report => {
                    const {renderProjectImage} = await import('/presentation/project-image.js');
                    return await renderProjectImage(report, 'zh-TW');
                }""", staged["report"])
                summary = invoke("project_finish_png", {"token": staged["token"],"image":image})
                assert summary["canSave"] and summary["draft"]["attackSkill"] is None
                assert project_from_png(output.read_bytes()) != embedded
                output.write_bytes(png)
                assert not errors, errors
                browser.close()

            # Reopening the PNG in a new native host returns its embedded V3 draft.
            p.terminate()
            p.wait(timeout=10)
            p = host(output)
            reopened = invoke("project_open", {})
            assert reopened["canSave"] and reopened["draft"] == saved["draft"]
            print("PASS Chromium canvas all image modes, V3 roundtrip, original cover recovery, Save Current, stale-file refusal, status-only draft save", flush=True)
        finally:
            p.terminate()
            p.wait(timeout=10)
            server.shutdown()
