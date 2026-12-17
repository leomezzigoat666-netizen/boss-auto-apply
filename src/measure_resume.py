"""量简历 HTML 的真实版式：内容高度、desc 段落行数、bullet 是否单行、证书底部位置。

口径（必须写清）：
- 页面 A4 内容区 = 297mm - 12mm(top) - 10mm(bottom) = 275mm = 1039px @96dpi
- screen 媒体下 body 有 10mm 上下 padding，量到的 scrollHeight 含这段 padding，
  因此 contentH = scrollHeight - paddingTop - paddingBottom
- 坐标同理：元素 bottom 需减去 paddingTop 才是「内容坐标系」里的位置
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cdp import B, ROOT  # noqa: E402
from render_resume import build_html  # noqa: E402

JS = r"""
(() => {
  const body = document.body;
  const cs = getComputedStyle(body);
  const pt = parseFloat(cs.paddingTop) || 0;
  const pb = parseFloat(cs.paddingBottom) || 0;
  const scrollH = body.scrollHeight;
  const contentH = scrollH - pt - pb;
  const lis = [...document.querySelectorAll('.proj li')].map(e => {
    const r = e.getBoundingClientRect();
    return { h: Math.round(r.height * 10) / 10, t: e.innerText.trim() };
  });
  const ps = [...document.querySelectorAll('.proj-body p')].map(e => {
    const r = e.getBoundingClientRect();
    return { h: Math.round(r.height * 10) / 10, t: e.innerText.trim() };
  });
  const cert = document.querySelector('.cert');
  const certBottom = cert ? Math.round((cert.getBoundingClientRect().bottom - pt) * 10) / 10 : null;
  const liH = lis.map(x => x.h);
  const pH = ps.map(x => x.h);
  return JSON.stringify({
    scrollH: Math.round(scrollH * 10) / 10,
    contentH: Math.round(contentH * 10) / 10,
    certBottom,
    liCount: lis.length,
    liHeights: liH,
    liAllSingleLine: liH.length ? (Math.max(...liH) - Math.min(...liH) < 0.6) : true,
    liMinH: liH.length ? Math.min(...liH) : null,
    liMaxH: liH.length ? Math.max(...liH) : null,
    pHeights: pH,
    liTexts: lis.map(x => ({ n: x.t.length, t: x.t })),
    pTexts: ps.map(x => ({ n: x.t.length, t: x.t })),
  });
})()
"""


def measure(profile_path, html_out=None):
    with open(profile_path, encoding="utf-8") as f:
        prof = json.load(f)
    html = build_html(prof)
    html_out = html_out or os.path.join(ROOT, "reports", "_measure.html")
    with open(html_out, "w", encoding="utf-8") as f:
        f.write(html)
    b = B()
    url = "file:///" + html_out.replace("\\", "/").replace(" ", "%20")
    b.goto(url)
    return b.j(JS)


if __name__ == "__main__":
    prof = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "profiles", "example.json")
    data = measure(prof)
    out = os.path.join(ROOT, "reports", "_measure.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=1)
    print(json.dumps({k: v for k, v in data.items() if k not in ("liTexts", "pTexts")},
                     ensure_ascii=False))
