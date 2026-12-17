"""CDP 驱动封装：Python 侧只负责拼 JS，真正的 websocket 交给 cdp.cjs。"""
import json
import os
import re
import shutil
import subprocess
import time


def _find_node():
    """定位 Node 可执行文件：环境变量 BOSS_NODE > PATH > 常见安装目录。"""
    env = os.environ.get("BOSS_NODE")
    if env and os.path.exists(env):
        return env
    found = shutil.which("node")
    if found:
        return found
    candidates = [
        r"C:\Program Files\nodejs\node.exe",
        r"C:\Program Files (x86)\nodejs\node.exe",
        os.path.expandvars(r"%LOCALAPPDATA%\Programs\nodejs\node.exe"),
        "/usr/local/bin/node",
        "/opt/homebrew/bin/node",
    ]
    for exe in candidates:
        if os.path.exists(exe):
            return exe
    return "node"


NODE = _find_node()
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CDP = os.path.join(ROOT, "cdp.cjs")


class CDPError(RuntimeError):
    pass


class B:
    def __init__(self, port=9222, verbose=True):
        self.port = port
        self.verbose = verbose
        self._n = 0

    # ---------- 底层 ----------
    def _run(self, *args, timeout=120, stdin=None):
        cmd = [NODE, CDP] + list(args) + ["--port", str(self.port)]
        p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8",
                           errors="replace", timeout=timeout, cwd=ROOT, input=stdin)
        out = (p.stdout or "").strip()
        if not out:
            raise CDPError(f"cdp 无输出: {' '.join(args)} | {p.stderr[:300]}")
        try:
            line = out.splitlines()[-1] if out.strip() else "{}"
            try:
                data = json.loads(line)
            except json.JSONDecodeError:
                # 个别岗位页会让 cdp.cjs 多打几行，退化成「取最后一个完整 JSON 对象」
                found = re.findall(r"\{.*\}", out, re.S)
                data = json.loads(found[-1]) if found else {"ok": False, "error": "non-json"}
        except Exception:
            raise CDPError(f"cdp 输出非 JSON: {out[:300]}")
        if not data.get("ok"):
            raise CDPError(data.get("error", "unknown"))
        return data

    def js(self, code, timeout=120):
        # 用 stdin 传 JS，避免每次执行都新建+删除临时文件（会撞安全钩子的批量删除阈值）
        return self._run("js", "--stdin", timeout=timeout, stdin=code).get("value")

    def j(self, code, timeout=120):
        """返回解析后的 JSON 对象（JS 侧需返回 JSON 字符串）。"""
        v = self.js(code, timeout=timeout)
        if v is None:
            return None
        if isinstance(v, (dict, list)):
            return v
        return json.loads(v)

    def goto(self, url, timeout=120):
        return self._run("goto", "--url", url, timeout=timeout)

    def shot(self, path):
        return self._run("shot", "--file", os.path.join(ROOT, path) if not os.path.isabs(path) else path)

    def upload(self, pdf_path, name, sel):
        return self._run("upload", "--file", pdf_path, "--name", name, "--sel", sel, timeout=180)

    def mouse(self, x, y, type_="click"):
        return self._run("mouse", "--x", str(x), "--y", str(y), "--type", type_)

    def url(self):
        return self.js("location.href")

    # ---------- 通用动作 ----------
    def wait(self, expr, timeout=15, interval=0.5, desc=""):
        """expr 返回真即通过；expr 是 JS 表达式字符串。"""
        t0 = time.time()
        while time.time() - t0 < timeout:
            try:
                if self.js(f"(() => {{ try {{ return !!({expr}); }} catch(e) {{ return false; }} }})()"):
                    return True
            except CDPError:
                pass
            time.sleep(interval)
        if self.verbose:
            print(f"  [wait超时] {desc or expr[:60]} ({timeout}s)")
        return False

    def click(self, sel, wait=0.6):
        """JS 点击：Boss 上比真实鼠标可靠。找不到返回 False。"""
        ok = self.js(f"""(() => {{
            const el = document.querySelector({json.dumps(sel)});
            if (!el) return false;
            const r = el.getBoundingClientRect();
            const opt = {{bubbles:true, cancelable:true, clientX:r.x+r.width/2, clientY:r.y+r.height/2, button:0, buttons:1}};
            try {{ el.dispatchEvent(new PointerEvent('pointerdown', opt)); }} catch(e) {{}}
            el.dispatchEvent(new MouseEvent('mousedown', opt));
            try {{ el.dispatchEvent(new PointerEvent('pointerup', opt)); }} catch(e) {{}}
            el.dispatchEvent(new MouseEvent('mouseup', opt));
            el.click();
            return true;
        }})()""")
        if wait:
            time.sleep(wait)
        return bool(ok)

    def click_text(self, selector, text, exact=True, wait=0.6):
        code = f"""(() => {{
            const list = [...document.querySelectorAll({json.dumps(selector)})];
            const want = {json.dumps(text)};
            const el = list.find(e => {{
                const t = (e.innerText || e.textContent || '').trim();
                return {'t === want' if exact else 't.includes(want)'};
            }});
            if (!el) return false;
            el.click();
            return true;
        }})()"""
        ok = self.js(code)
        if wait:
            time.sleep(wait)
        return bool(ok)

    def text(self, sel):
        return self.js(f"(() => {{ const e = document.querySelector({json.dumps(sel)}); return e ? (e.innerText || e.textContent || '').trim() : null; }})()")

    def set_value(self, sel, value):
        """Vue2 友好：原型 setter + input/change 事件。sel 支持 'CSS::index' 形式。"""
        if "::" in sel:
            css, idx = sel.rsplit("::", 1)
            pick = f"document.querySelectorAll({json.dumps(css)})[{idx}]"
        else:
            pick = f"document.querySelector({json.dumps(sel)})"
        return self.js(f"""(() => {{
            const el = {pick};
            if (!el) return 'no-el';
            const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
            const setter = Object.getOwnPropertyDescriptor(proto, 'value').set;
            el.focus();
            setter.call(el, {json.dumps(value)});
            el.dispatchEvent(new Event('input', {{bubbles:true}}));
            el.dispatchEvent(new Event('change', {{bubbles:true}}));
            return el.value.length;
        }})()""")
