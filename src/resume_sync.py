"""在线简历同步 + 附件简历（PDF）管理。Boss 的 save 接口带签名，只能走页面 UI。"""
import json
import os
import time

from cdp import B, ROOT

RESUME_URL = "https://www.zhipin.com/web/geek/resume"


def open_resume(b, retry=4):
    for i in range(retry):
        b.goto(RESUME_URL, timeout=90)
        if b.wait("document.querySelector('.resume-container') && document.querySelector('[ka=\"user-resume-edit-advantage\"]')", timeout=12):
            time.sleep(0.8)
            if "/web/geek/resume" in (b.url() or ""):
                return True
    return False


def _finish(b):
    """点当前表单里的「完成」。"""
    ok = b.js("""(() => {
        const btns = [...document.querySelectorAll('button.btn-primary, button.btn')]
          .filter(e => (e.innerText||'').trim() === '完成' && e.getBoundingClientRect().width > 10);
        if (!btns.length) return false;
        btns[0].click();
        return true;
    })()""")
    time.sleep(1.5)
    return bool(ok)


def _visible_textarea_index(b):
    return b.js("""(() => {
        const tas = [...document.querySelectorAll('textarea')];
        return tas.findIndex(t => t.getBoundingClientRect().width > 100);
    })()""")


def set_advantage(b, text):
    if not b.click('[ka="user-resume-edit-advantage"]', wait=1.0):
        return "no-entry"
    idx = _visible_textarea_index(b)
    if idx is None or idx < 0:
        return "no-textarea"
    n = b.set_value(f"textarea:::{idx}".replace(":::", "::"), text)
    if not isinstance(n, int):
        return f"set-fail:{n}"
    _finish(b)
    got = b.js("""(() => {
        const el = document.querySelector('[ka="user-resume-edit-advantage"]');
        const box = el ? el.closest('.resume-item, .item, section') : null;
        return (box ? box.innerText : document.body.innerText).replace(/\\s+/g,' ').slice(0, 200);
    })()""")
    return "ok" if text[:12] in (got or "") else f"verify-fail:{str(got)[:80]}"


def set_skills(b, text):
    if not b.click('[ka="user-resume-edit-professional-skill"]', wait=1.0):
        return "no-entry"
    idx = _visible_textarea_index(b)
    if idx is None or idx < 0:
        return "no-textarea"
    n = b.set_value(f"textarea::{idx}", text)
    if not isinstance(n, int):
        return f"set-fail:{n}"
    _finish(b)
    got = b.js("""(() => document.body.innerText.replace(/\\s+/g,' ').slice(0, 4000))()""")
    key = text.split("：")[1][:8] if "：" in text else text[:8]
    return "ok" if key in (got or "") else f"verify-fail:{key}"


def set_project(b, i, pr):
    """i 从 0 开始；pr 需含 name/role/link/start/end/desc/achievement。"""
    if not b.click(f'[ka="user-resume-edit-project{i}"]', wait=1.2):
        return "no-entry"
    ok = b.wait("""(() => [...document.querySelectorAll('input')].some(e=>e.placeholder&&e.placeholder.includes('直聘网') && e.getBoundingClientRect().width>50))()""", timeout=8)
    if not ok:
        return "form-not-open"

    b.set_value('input[placeholder*="直聘网"]', pr["name"])
    b.set_value('input[placeholder*="UI 设计师"]', pr["role"])
    if pr.get("link"):
        b.set_value('input[placeholder*="github.com/erik"]', pr["link"])
    # 起止年月
    starts = b.js("""(() => [...document.querySelectorAll('input')].filter(e=>e.placeholder==='选择年月'&&e.getBoundingClientRect().width>50).length)()""")
    if starts and starts >= 1:
        b.set_value('input[placeholder="选择年月"]::0', pr["start"])
    if pr.get("end"):
        # 先确认「至今」是关的
        b.js("""(() => {
            const sw = [...document.querySelectorAll('.switch, [class*=switch]')].find(e=>{
              const t=e.closest('.form-item, .item, div');
              return t && /至今/.test(t.innerText||'') && e.getBoundingClientRect().width>10;
            });
            if (sw && /active|checked|on/.test(sw.className)) sw.click();
            return !!sw;
        })()""")
        time.sleep(0.4)
        if starts and starts >= 2:
            b.set_value('input[placeholder="选择年月"]::1', pr["end"])

    b.set_value('textarea[placeholder^="描述该项目"]', pr["desc"])
    b.set_value('textarea[placeholder="请填写内容"]', pr["achievement"])
    time.sleep(0.4)
    if not _finish(b):
        return "finish-fail"
    got = b.js("""(() => document.body.innerText.replace(/\\s+/g,' ').slice(0, 6000))()""")
    return "ok" if pr["name"][:10] in (got or "") else "verify-fail"


def sync_profile(b, profile):
    """把 profile 写进在线简历：个人优势 + 专业技能 + 3 个项目。"""
    log = {}
    if not open_resume(b):
        return {"open": False}
    log["advantage"] = set_advantage(b, profile["summary"])
    log["skills"] = set_skills(b, profile["skills"])
    for i, pr in enumerate(profile["projects"][:3]):
        log[f"project{i}"] = set_project(b, i, pr)
        if "/web/geek/resume" not in (b.url() or ""):
            open_resume(b)
    return log


# ---------------- 附件简历 ----------------
def list_attachments(b):
    if "/web/geek/resume" not in (b.url() or ""):
        open_resume(b)
    return b.j("""(() => {
        const items = [...document.querySelectorAll('.annex-item')];
        return JSON.stringify(items.map((e,i) => ({
          i, name: (e.innerText||'').split('\\n')[0].trim(),
          text: (e.innerText||'').replace(/\\s+/g,' ').slice(0,80)
        })));
    })()""") or []


def _confirm_dialog(b):
    """删除/上传确认框的「确定」需要完整 PointerEvent 序列。"""
    return b.js("""(() => {
        const btns = [...document.querySelectorAll('[ka="dialog_sure"], .btn-sure, button, span')]
          .filter(e => {
            const t = (e.innerText||'').trim();
            const r = e.getBoundingClientRect();
            return /^(确定|确认|确定添加)$/.test(t) && r.width > 20;
          });
        if (!btns.length) return false;
        const el = btns[0];
        const r = el.getBoundingClientRect();
        const opt = {bubbles:true, cancelable:true, clientX:r.x+r.width/2, clientY:r.y+r.height/2, button:0, buttons:1, composed:true};
        try { el.dispatchEvent(new PointerEvent('pointerdown', opt)); } catch(e) {}
        el.dispatchEvent(new MouseEvent('mousedown', opt));
        try { el.dispatchEvent(new PointerEvent('pointerup', opt)); } catch(e) {}
        el.dispatchEvent(new MouseEvent('mouseup', opt));
        el.dispatchEvent(new MouseEvent('click', opt));
        return true;
    })()""")


def delete_attachment(b, idx):
    ok = b.js(f"""(() => {{
        const items = [...document.querySelectorAll('.annex-item')];
        const it = items[{idx}];
        if (!it) return false;
        const del = it.querySelector('[ka="side_delete_attachment_btn_click"]');
        if (del) {{ del.click(); return true; }}
        const op = it.querySelector('.annex-item-operate');
        if (op) {{ op.click(); }}
        return false;
    }})()""")
    time.sleep(0.8)
    if not ok:
        if not b.click('[ka="side_delete_attachment_btn_click"]', wait=0.8):
            return False
    _confirm_dialog(b)
    time.sleep(1.6)
    return True


def upload_attachment(b, pdf_path, name):
    """上传新附件。满了先删最旧（列表末尾优先删体积大/更旧的）。返回最终列表。"""
    items = list_attachments(b)
    if len(items) >= 3:
        # 保留第 1 份（最新生成的），删其余里最旧的一份
        target = None
        for it in items[1:]:
            if "jianli.pdf" in it["name"] or "个人简历" in it["name"]:
                target = it["i"]
                break
        if target is None:
            target = len(items) - 1
        delete_attachment(b, target)

    # 打开上传入口（右上 + 号）
    if not b.click('[ka="header-resume-upload-2"]', wait=0.9):
        if not b.click('[ka="user-resume-upload-file"]', wait=0.9):
            return {"ok": False, "err": "no-upload-entry"}

    sel = 'input[type=file][accept*="pdf"]'
    r = b.upload(pdf_path, name, sel)
    time.sleep(1.2)
    # 有的版本会弹「附件确认」
    b.js("""(() => {
        const btns = [...document.querySelectorAll('button, span, a')]
          .filter(e => /^(确定添加|确定|确认)$/.test((e.innerText||'').trim()) && e.getBoundingClientRect().width>20);
        if (btns.length) { btns[0].click(); return true; }
        return false;
    })()""")
    time.sleep(2.5)
    after = list_attachments(b)
    return {"ok": any(name[:6] in (x["name"] or "") for x in after), "list": after, "raw": r}


def rename_attachment(b, idx, new_name):
    items = list_attachments(b)
    if idx >= len(items):
        return {"ok": False, "err": "idx"}
    cur = items[idx]["name"]
    if cur.replace(".pdf", "") == new_name.replace(".pdf", ""):
        return {"ok": True, "skip": True}
    b.js(f"""(() => {{
        const it = [...document.querySelectorAll('.annex-item')][{idx}];
        if (!it) return false;
        const op = it.querySelector('.annex-item-operate');
        if (op) op.click();
        return true;
    }})()""")
    time.sleep(0.7)
    if not b.click_text("li, span, a, div", "重命名", exact=True, wait=0.8):
        return {"ok": False, "err": "no-rename-entry"}
    b.set_value('.dialog-rename input', new_name.replace(".pdf", ""))
    b.js("""(() => {
        const dlg = document.querySelector('.dialog-rename');
        const btn = dlg ? dlg.querySelector('.btn-sure, .btn') : null;
        if (btn) { btn.click(); return true; }
        return false;
    })()""")
    time.sleep(2.0)
    after = list_attachments(b)
    return {"ok": any(new_name[:6] in (x["name"] or "") for x in after), "list": after}


def ensure_attachment(b, pdf_path, name):
    """保证附件栏第一份就是当前岗位族的 PDF。"""
    items = list_attachments(b)
    first = items[0]["name"] if items else ""
    if name.replace(".pdf", "") == first.replace(".pdf", ""):
        return {"ok": True, "skip": True, "list": items}
    # 已有同名（非第一份）→ 先删掉旧的，避免重复
    for it in items:
        if it["name"].replace(".pdf", "") == name.replace(".pdf", ""):
            delete_attachment(b, it["i"])
            break
    # 删掉第 1 份旧 PDF，再上传新的（保持 3 份以内且第一份最新）
    items = list_attachments(b)
    if items:
        delete_attachment(b, 0)
    return upload_attachment(b, pdf_path, name)
