"""按项目名编辑在线简历的项目经历（索引不可靠：列表按开始时间倒序，会重排）。"""
import json
import time

from cdp import B
import resume_sync as rs

MONTHS = ["一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"]


def list_cards(b):
    return b.j("""(() => {
      const box = document.querySelector('.resume-project');
      if (!box) return JSON.stringify([]);
      const lis = [...box.querySelectorAll('li')].filter(e => e.getBoundingClientRect().width > 300);
      return JSON.stringify(lis.map((e,i) => (e.innerText||'').replace(/\\s+/g,' ').slice(0, 70)));
    })()""") or []


def open_by_name(b, name):
    """点名字匹配的那张卡的编辑按钮；返回是否成功。"""
    r = b.js("""(() => {
      const box = document.querySelector('.resume-project');
      if (!box) return 'no-box';
      const lis = [...box.querySelectorAll('li')].filter(e => e.getBoundingClientRect().width > 300);
      const li = lis.find(e => (e.innerText||'').includes(%s));
      if (!li) return 'not-found';
      const btn = li.querySelector('[ka^="user-resume-edit-project"]');
      if (!btn) return 'no-btn';
      btn.scrollIntoView({block:'center'});
      btn.click();
      return 'ok';
    })()""" % json.dumps(name))
    time.sleep(1.3)
    return r


def form_open(b):
    return bool(b.js("""(() => [...document.querySelectorAll('input')].some(e => e.placeholder && e.placeholder.includes('直聘网') && e.getBoundingClientRect().width > 50))()"""))


def ongoing_state(b):
    return b.js("""(() => {
      const sw = [...document.querySelectorAll('.ui-switch')].find(e => e.getBoundingClientRect().width > 0);
      if (!sw) return null;
      const inp = sw.querySelector('input[type=hidden]');
      return inp ? inp.value : null;
    })()""")


def set_ongoing(b, on):
    """把「至今」切到目标状态，并复读确认（hidden input 的 value 才是真值）。"""
    for _ in range(4):
        cur = ongoing_state(b)
        if cur is None:
            return "no-switch"
        if (cur == "true") == on:
            return "ok"
        b.click(".ui-switch", wait=0.6)
        time.sleep(0.4)
    return f"stuck:{ongoing_state(b)}"


def _wrap_idx_by_input(b, which):
    """which='start'|'end' → 可见 datepicker-wrap 的序号。"""
    n = b.js("""(() => [...document.querySelectorAll('.datepicker-wrap')].filter(e=>e.getBoundingClientRect().height>10).length)()""")
    return 0 if which == "start" else 1 if (n or 0) > 1 else None


def _panel_kind(b, idx):
    return b.js("""(() => {
      const ws=[...document.querySelectorAll('.datepicker-wrap')];
      const w=ws[%d]; if(!w) return 'none';
      const p=[...w.querySelectorAll('.datepicker-pannel')].find(p=>getComputedStyle(p).display!=='none');
      return p ? p.className : 'none';
    })()""" % idx)


def _cell_pos(b, idx, text):
    r = b.js("""(() => {
      const ws=[...document.querySelectorAll('.datepicker-wrap')];
      const w=ws[%d]; if(!w) return null;
      const p=[...w.querySelectorAll('.datepicker-pannel')].find(p=>getComputedStyle(p).display!=='none');
      if(!p) return null;
      const c=[...p.querySelectorAll('.cell')].find(e=>e.textContent.trim()===%s);
      if(!c) return null;
      const r=c.getBoundingClientRect();
      return JSON.stringify({x:Math.round(r.x+r.width/2), y:Math.round(r.y+r.height/2)});
    })()""" % (idx, json.dumps(text)))
    return json.loads(r) if r else None


def form_wrap_indices(b):
    """当前项目表单里的两个年月控件在全局 datepicker-wrap 中的下标 [start, end]。"""
    r = b.js("""(() => {
      const ta = document.querySelector('textarea[placeholder^="描述该项目"]');
      if (!ta) return null;
      const form = ta.closest('.resume-item') || ta.closest('li') || ta.parentElement;
      const all = [...document.querySelectorAll('.datepicker-wrap')];
      const idx = [];
      all.forEach((w, i) => { if (form.contains(w)) idx.push(i); });
      return JSON.stringify(idx);
    })()""")
    return json.loads(r) if r else []


def _settle(b, idx):
    """关掉平滑滚动并等布局稳定，再返回输入框中心坐标。"""
    return b.js("""(() => {
      document.documentElement.style.scrollBehavior = 'auto';
      const ws=[...document.querySelectorAll('.datepicker-wrap')];
      const w=ws[%d]; if(!w) return null;
      w.scrollIntoView({block:'center'});
      const q=w.querySelector('input').getBoundingClientRect();
      return JSON.stringify({x:Math.round(q.x+q.width/2), y:Math.round(q.y+q.height/2)});
    })()""" % idx)


def pick_month(b, idx, ym):
    """idx = 全局 datepicker-wrap 下标（用 form_wrap_indices 取）。"""
    y, m = ym.split("-")
    b.js("document.documentElement.style.scrollBehavior='auto'; 1")
    p = None
    for attempt in range(2):
        p = _settle(b, idx)
        if not p:
            return "no-wrap"
        time.sleep(0.45 if attempt == 0 else 0.7)
        p = json.loads(_settle(b, idx) or "null")
        if not p:
            return "no-wrap"
        b.mouse(p["x"], p["y"])
        time.sleep(0.75)
        if _panel_kind(b, idx) != "none":
            break
    else:
        return "panel-not-open"

    for _ in range(3):
        kind = _panel_kind(b, idx)
        if "year" in kind:
            c = _cell_pos(b, idx, y)
            if not c:
                return "no-year"
            b.mouse(c["x"], c["y"])
            time.sleep(0.6)
        elif "month" in kind:
            c = _cell_pos(b, idx, MONTHS[int(m) - 1])
            if not c:
                return "no-month"
            b.mouse(c["x"], c["y"])
            time.sleep(0.8)
            break
        else:
            return "panel-closed"
    v = b.js("""(() => [...document.querySelectorAll('.datepicker-wrap')].map(w=>w.querySelector('input').value))()""")
    return "ok" if idx < len(v) and v[idx] == ym else f"mismatch:{v}"


def _finish_visible(b):
    """表单是否还开着：以可见的「完成」按钮为准。
    textarea 在关闭后会以隐藏节点残留，用它判断会一直返回 True（曾经因此误判三天）。"""
    return b.js("""(() => {
      const btn=[...document.querySelectorAll('button')].filter(e=>e.textContent.trim()==='完成'
        && e.offsetParent && e.getBoundingClientRect().width>10)[0];
      return !!btn;
    })()""")


def save(b):
    """提交表单。

    不要用真实鼠标：表单展开后「完成」按钮常在视口外（实测 y=1354 > vh=1005），
    scrollIntoView 也不一定生效，鼠标坐标就落不到按钮上。JS click() 反而稳定。
    判据用「按钮是否消失」——textarea 在关闭后会隐藏残留，不能作为判据。
    """
    b.js("document.documentElement.style.scrollBehavior='auto'; 1")
    for _ in range(4):
        r = b.js("""(() => {
          const btn=[...document.querySelectorAll('button')].filter(e=>e.textContent.trim()==='完成'
            && e.offsetParent && e.getBoundingClientRect().width>10)[0];
          if(!btn) return 'gone';
          btn.click();
          return 'clicked';
        })()""")
        if r == 'gone':
            return "ok"
        for _ in range(6):
            time.sleep(0.4)
            if not _finish_visible(b):
                return "ok"
    return "still-open"


def set_vue_date(b, idx, ym, retries=4):
    """直接调 vue2-datepicker 实例的 setDate（选择器面板在 CDP 下点不开，这条稳定）。

    表单刚展开时 __vue__ 还没挂载完，第一次 setDate 会被吞掉（读回仍是旧值），
    所以按「设置 → 读回 → 不等就重试」来做，不能只设一次就信。
    """
    y, m = ym.split("-")
    got = None
    for _ in range(retries):
        got = b.js("""(() => {
          const w=[...document.querySelectorAll('.datepicker-wrap')][%d];
          if(!w || !w.__vue__) return 'no-vm';
          const vm=w.__vue__;
          vm.setDate(new Date(%d, %d, 1));
          vm.close && vm.close();
          return vm.value;
        })()""" % (idx, int(y), int(m) - 1))
        if got == ym:
            return got
        time.sleep(0.5)
    return got


def edit_project(b, pr, locate=None):
    """pr: name/role/link/start/end/desc/achievement。
    locate: 用于定位的旧项目名（换族时项目会被改名，要用线上现名找）。"""
    name = pr["name"]
    r = open_by_name(b, (locate or name)[:8])
    if r != "ok":
        return f"open:{r}"
    # 表单是异步渲染的：点开后立刻 set_value，值会被随后的渲染覆盖，
    # 保存时校验不过（表现为 save 不关表单、回读无变化）。必须等它渲染完。
    time.sleep(1.2)
    if not form_open(b):
        return "form-not-open"

    b.set_value('input[placeholder*="直聘网"]', pr["name"])
    b.set_value('input[placeholder*="UI 设计师"]', pr["role"])
    b.set_value('input[placeholder*="github.com/erik"]', pr.get("link") or "")
    b.set_value('textarea[placeholder^="描述该项目"]', pr["desc"])
    b.set_value('textarea[placeholder="请填写内容"]', pr["achievement"])
    time.sleep(0.8)

    log = {}
    wi = form_wrap_indices(b)
    log["wraps"] = wi
    if len(wi) < 2:
        return json.dumps({"err": "wrap-count", "log": log}, ensure_ascii=False)
    log["start"] = set_vue_date(b, wi[0], pr["start"])
    end = pr.get("end") or "2026-12"
    log["end"] = set_vue_date(b, wi[1], end)
    time.sleep(0.3)
    log["save"] = save(b)
    return json.dumps(log, ensure_ascii=False)


def sync_projects(b, profile, only=None):
    out = {}
    for pr in profile["projects"]:
        if only and pr["name"] not in only:
            continue
        if "/web/geek/resume" not in (b.url() or ""):
            rs.open_resume(b)
        out[pr["name"][:12]] = edit_project(b, pr)
    return out
