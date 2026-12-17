"""Boss 投递：搜索 → 过滤 → 进详情 → 建话术 → 立即沟通 → 发定制消息 → 核对送达。"""
import json
import os
import random
import re
import sys
import time
import urllib.parse

from cdp import B, ROOT
import pipeline

CITY = "深圳"
CITY_CODE = "101280600"
CITY_CODES = {
    "深圳": "101280600",
    "广州": "101280100",
    "东莞": "101281600",
    "珠海": "101280700",
    "惠州": "101280300",
}
DEFAULT_CITIES = ("深圳",)

# Boss 上大量「可投」的岗位标题里没有「实习」二字：应届、27届、助理、管培生、储备。
# 只按「实习」筛会把它们全丢掉。
JUNIOR_PAT = re.compile(r"实习|实训|intern|应届|20(2[5-9])届|2[5-9]届|校招|管培|助理|储备|见习", re.I)
SENIOR_PAT = re.compile(r"高级|资深|主管|负责人|专家|总监|经理|架构师|[3-9]年以上|10年以上")

BAD_COMPANY = ("劳务", "派遣", "人力资源", "中介", "人才服务")
BAD_TITLE = ("包吃住", "包住", "包食宿", "可盖章", "工厂", "技培生", "普工", "操作工",
             "流水线", "驻场", "定岗培养", "定向培养", "不限专业", "无责", "数据采集",
             "采集员", "标注", "审核", "编剧", "剪辑", "主播", "直播", "全职",
             "无人机", "音频", "音乐", "语音")
NON_TECH = ("市场", "营销", "策划", "推广", "文案", "新媒体", "媒介", "公关", "销售",
            "客服", "招商", "电销", "运营", "编辑", "招聘", "人事", "行政", "商务拓展",
            "产品", "技术支持", "实施", "运维", "售后", "驻场",
            "设计", "创意", "内容", "创作", "美术", "原画", "视频",
            "教研", "讲师", "教师", "售前", "咨询", "培训",
            "UI", "UX", "交互", "测试")
OTHER_CITY = ("北京", "上海", "广州", "杭州", "成都", "武汉", "南京", "西安", "苏州",
              "东莞", "珠海", "惠州", "佛山", "长沙", "合肥", "厦门", "重庆", "天津",
              "青岛", "济南", "郑州", "福州", "南昌", "昆明", "贵阳", "大连", "沈阳",
              "哈尔滨", "石家庄", "太原", "宁波", "无锡", "常州", "温州", "嘉兴",
              "中山", "江门", "汕头", "湛江", "南宁", "海口", "兰州", "西宁", "银川")


class Job:
    def __init__(self, **kw):
        self.__dict__.update(kw)

    def __repr__(self):
        return f"<{self.title} @ {self.company} {self.area}>"


def search(b, keyword, city_code=CITY_CODE, page=1):
    q = urllib.parse.quote(keyword)
    url = f"https://www.zhipin.com/web/geek/jobs?query={q}&city={city_code}&page={page}"
    b.goto(url)
    ok = b.wait("document.querySelectorAll('li.job-card-box').length > 0", timeout=12)
    if not ok:
        return []
    cards = b.j("""(() => {
      const cards=[...document.querySelectorAll('li.job-card-box')];
      return JSON.stringify(cards.map(c => ({
        title: (c.querySelector('.job-name')||{}).innerText || '',
        href: (c.querySelector('a.job-name')||{}).getAttribute ? c.querySelector('a.job-name').getAttribute('href') : '',
        company: (c.querySelector('.boss-name')||{}).innerText || '',
        area: (c.querySelector('.company-location')||{}).innerText || '',
        tags: [...c.querySelectorAll('.tag-list li')].map(x=>x.innerText.trim()),
      })));
    })()""") or []
    out = []
    for c in cards:
        href = c.get("href") or ""
        if not href.startswith("/job_detail/"):
            continue
        out.append(Job(title=re.sub(r"\s+", " ", c["title"]).strip(),
                       href=href, url="https://www.zhipin.com" + href,
                       company=c["company"].strip(), area=c["area"].strip(),
                       tags=c.get("tags", [])))
    return out


def keep(job, profile):
    """岗位族过滤：城市 / 实习 / 学历 / 黑名单 / 方向包含与排除。"""
    allowed = tuple(profile.get("cities") or DEFAULT_CITIES)
    if not any(job.area.replace("·", "").startswith(c) for c in allowed):
        return False, "city"
    if SENIOR_PAT.search(job.title):
        return False, "senior"
    if not JUNIOR_PAT.search(job.title):
        return False, "not-junior"
    tags = " ".join(job.tags)
    if ("硕士" in tags or "博士" in tags) and "本科" not in tags:
        return False, "degree"
    if any(w in job.company for w in BAD_COMPANY):
        return False, "bad-company"
    others = tuple(c for c in OTHER_CITY if c not in allowed)
    if any(c in job.title for c in others):
        return False, "other-city"
    if any(w in job.title for w in BAD_TITLE):
        return False, "bad-title"
    if any(w in job.title for w in NON_TECH):
        return False, "non-tech"
    if any(w.lower() in job.title.lower() for w in profile.get("exclude", [])):
        return False, "off-family"
    if not any(w.lower() in job.title.lower() for w in profile.get("include", [])):
        return False, "not-family"
    return True, "ok"


def open_job(b, job):
    b.goto(job.url)
    b.wait("document.querySelector('.job-sec-text, .job-detail-section')", timeout=12)
    info = b.j("""(() => {
      const t=document.querySelector('.job-banner .name h1, .job-banner .name, h1');
      const jd=document.querySelector('.job-sec-text');
      const body=document.body.innerText;
      return JSON.stringify({
        title: t?t.innerText.replace(/\\s+/g,' ').trim():'',
        jd: jd?jd.innerText.trim():'',
        closed: /职位已关闭|停止招聘|已下线/.test(body),
        btn: !!document.querySelector('a.btn-startchat'),
        friend: (document.querySelector('a.btn-startchat')||{getAttribute:()=>null}).getAttribute('data-isfriend'),
      });
    })()""") or {}
    job.title = re.sub(r"\s*\d+-\d+元/天.*$", "", info.get("title") or job.title).strip() or job.title
    job.jd = info.get("jd", "")
    job.closed = info.get("closed", False)
    job.has_btn = info.get("btn", False)
    job.friend = info.get("friend")
    return job


def open_chat(b, timeout=15):
    """点立即沟通 → 弹窗点继续沟通 → 落到聊天页。"""
    clicked = b.js("""(() => {
      const a=[...document.querySelectorAll('a.btn-startchat')].filter(e=>e.getBoundingClientRect().width>0)[0];
      if(!a) return 'no-btn';
      a.click(); return 'ok';
    })()""")
    if clicked != "ok":
        return "no-btn"
    # 情况1：弹窗
    for _ in range(10):
        time.sleep(0.4)
        if b.js("""(() => !!document.querySelector('.greet-pop .btn-sure, [ka="dialog_confirm"]'))()"""):
            b.js("""(() => {
              const btn=[...document.querySelectorAll('.greet-pop .btn-sure, [ka="dialog_confirm"]')].filter(e=>e.getBoundingClientRect().width>10)[0];
              if(btn){btn.click(); return 'ok';} return 'no';
            })()""")
            break
        if "/web/geek/chat" in (b.url() or ""):
            break
    # 等聊天输入框
    ok = b.wait("document.querySelector('.chat-input')", timeout=timeout)
    return "ok" if ok else "no-input"


def send_text(b, text):
    # 1) 清空（contenteditable：execCommand 的 delete 清不干净，直接改 innerHTML 再通知 input）
    cleared = b.js("""(function(){
      var el=document.querySelector('.chat-input');
      if(!el) return 'no-input';
      el.focus();
      el.innerHTML='';
      el.dispatchEvent(new InputEvent('input',{bubbles:true,inputType:'deleteContentBackward',data:null}));
      return (el.innerText||'').trim().length;
    })()""")
    if cleared != 0:
        return f"clear-fail:{cleared}"
    # 2) 真实键盘输入（execCommand 不会触发 Vue 的输入状态）
    b._run("type", "--text", text)
    time.sleep(0.5)
    got = b.js("""(function(){var el=document.querySelector('.chat-input');return el?(el.innerText||'').trim():null;})()""")
    if not got or len(got) < 5:
        return f"fill-fail:{got!r}"
    if got.replace(" ", "") != text.replace(" ", ""):
        return f"text-mismatch:{got[:40]}"

    def btn_state():
        return b.js("""(function(){
          var btn=[].slice.call(document.querySelectorAll('button.btn-send')).filter(function(e){return e.getBoundingClientRect().width>10})[0];
          if(!btn) return 'no-btn';
          return btn.className.indexOf('disabled')>=0 ? 'disabled' : 'ready';
        })()""")

    enabled = btn_state()
    # 按钮灰着时补一次「真键盘」动作：先敲一个空格再退格，逼 Vue 重新计算可发送状态
    for _ in range(3):
        if enabled == "ready":
            break
        b.js("""(function(){
          var el=document.querySelector('.chat-input'); if(!el) return 0;
          el.focus();
          var sel=window.getSelection(), r=document.createRange();
          r.selectNodeContents(el); r.collapse(false);
          sel.removeAllRanges(); sel.addRange(r);
          return 1;
        })()""")
        b._run("type", "--text", " ")
        time.sleep(0.3)
        b.js("""(function(){
          var el=document.querySelector('.chat-input'); if(!el) return 0;
          el.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'Backspace',code:'Backspace',keyCode:8}));
          el.dispatchEvent(new KeyboardEvent('keyup',{bubbles:true,key:'Backspace',code:'Backspace',keyCode:8}));
          return 1;
        })()""")
        time.sleep(0.8)
        enabled = btn_state()
    if enabled != "ready":
        return f"send-btn:{enabled}"
    b.js("""(() => {
      const btn=[...document.querySelectorAll('button.btn-send, .btn-send')].filter(e=>e.getBoundingClientRect().width>10)[0];
      btn.click(); return 'clicked';
    })()""")
    time.sleep(1.6)

    head = text[:12]
    for _ in range(5):
        last = b.js("""(() => {
      const items=[...document.querySelectorAll('.message-item.item-myself')];
      if(!items.length) return null;
      return items[items.length-1].innerText.replace(/\\s+/g,' ').trim();
    })()""")
        if last and head in last:
            return "sent"
        time.sleep(0.8)
    return f"unverified:{last}"


def apply_one(b, job, profile, dry=False):
    job = open_job(b, job)
    if job.closed:
        return "closed"
    if not job.has_btn:
        return "no-btn"
    greeting = pipeline.make_greeting(job.jd, profile, job.title)
    if dry:
        return f"dry:{greeting}"
    r = open_chat(b)
    if r != "ok":
        return r
    if "/web/geek/chat" not in (b.url() or ""):
        return "no-chat"
    res = send_text(b, greeting)
    return f"{res}|{greeting}"


def main():
    profile_path = os.path.join(ROOT, "profiles", "example.json")
    profile = json.load(open(profile_path, encoding="utf-8"))
    b = B()
    mode = sys.argv[1] if len(sys.argv) > 1 else "search"
    if mode == "one":
        job = Job(title="", href="", url=sys.argv[2], company="", area="深圳", tags=[])
        print(apply_one(b, job, profile))
        return
    kw = sys.argv[2] if len(sys.argv) > 2 else profile["queries"][0]
    jobs = search(b, kw)
    print(f"search {kw}: {len(jobs)} cards")
    for j in jobs[:12]:
        ok, why = keep(j, profile)
        print(("  [keep]" if ok else f"  [skip:{why}]"), j.title[:34], "|", j.company[:14], "|", j.area[:12])


if __name__ == "__main__":
    main()
