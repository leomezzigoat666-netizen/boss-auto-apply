"""简历 HTML → PDF（走本机 Chrome 的 Page.printToPDF，不装任何依赖）。

个人信息（姓名、联系方式、教育经历、照片）全部来自 profile JSON，代码里不含任何真实信息。
"""
import base64
import json
import os
import sys

from cdp import B, ROOT


def _photo_tag(profile):
    """照片走 base64 内嵌：file:// 页面引用本地图片会被 Chrome 拦。"""
    rel = profile.get("photo")
    if not rel:
        return ""
    path = rel if os.path.isabs(rel) else os.path.join(ROOT, rel)
    if not os.path.exists(path):
        print(f"[warn] 未找到照片：{path}（已跳过）")
        return ""
    ext = os.path.splitext(path)[1].lower().lstrip(".")
    mime = "image/png" if ext == "png" else "image/jpeg"
    with open(path, "rb") as f:
        b64 = base64.b64encode(f.read()).decode()
    return f'<img class="photo" src="data:{mime};base64,{b64}" alt="">'


def build_html(profile):
    p = json.loads(json.dumps(profile))
    direction = p.get("direction") or p.get("label") or ""
    skills = [s for s in p.get("skills", "").split("\n") if s.strip()]
    projs = p.get("projects", [])
    # 字号/行距可随 profile 调整
    typo = p.get("typography") or {}
    font_pt = typo.get("font_pt", "10.1pt")
    line_h = typo.get("line_height", "1.60")

    edu_html = ""
    for e in p.get("edu") or []:
        certs_html = (f'<div class="row-sub cert">证书：{e["certs"]}</div>'
                      if e.get("certs") else "")
        edu_html += f"""<div class="row">
              <div class="row-head"><b>{e['school']}</b><span>{e['period']}</span></div>
              <div class="row-sub">{e['major']} · {e['degree']}　<span class="dim">{e.get('extra','')}</span></div>
              {certs_html}
            </div>"""

    proj_html = ""
    for pr in projs:
        period = pr["start"] + " - " + (pr["end"] or "至今")
        ach = "".join(f"<li>{x.strip()}</li>" for x in pr.get("achievement", "").split("\n") if x.strip())
        desc = "".join(f"<p>{x.strip()}</p>" for x in pr.get("desc", "").split("\n") if x.strip())
        link = pr.get("link") or ""
        link_html = f'<div class="proj-link">{link.replace("https://", "")}</div>' if link else ""
        proj_html += f"""
        <div class="proj">
          <div class="proj-head">
            <span class="proj-name">{pr['name']}</span>
            <span class="proj-role">{pr['role']}</span>
            <span class="proj-time">{period}</span>
          </div>
          {link_html}
          <div class="proj-body">{desc}<ul>{ach}</ul></div>
        </div>"""

    skills_html = "".join(f"<li>{s.lstrip('·').strip()}</li>" for s in skills)

    name = p.get("name", "")
    headline = p.get("headline", "")
    contact = (p.get("contact") or "").replace("{direction}", direction)

    return f"""<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8">
<style>
  @page {{ size: A4; margin: 12mm 13mm 10mm 13mm; }}
  * {{ box-sizing: border-box; }}
  body {{ margin:0 auto; width:184mm; font-family: "Microsoft YaHei","PingFang SC",sans-serif; color:#1b1f24;
         font-size:{font_pt}; line-height:{line_h}; }}
  @media screen {{ body {{ padding:10mm 0; background:#fff; }} }}
  .name {{ font-size:20pt; font-weight:700; letter-spacing:2px; }}
  .headline {{ color:#3d4650; margin-top:2px; font-size:10pt; }}
  .contact {{ color:#5a646f; font-size:9.6pt; margin-top:2px; }}
  .head {{ display:flex; justify-content:space-between; align-items:flex-start; gap:10mm; }}
  .head-left {{ flex:1; min-width:0; }}
  .photo {{ width:23mm; height:30mm; object-fit:cover; border-radius:2px;
            border:1px solid #dfe4ea; flex:none; }}
  .rule {{ height:2px; background:linear-gradient(90deg,#2f6df6,#7aa6ff 60%,#ffffff); margin:9px 0 11px; }}
  h2 {{ font-size:11pt; margin:11px 0 6px; padding-left:8px; border-left:3px solid #2f6df6; line-height:1.2; }}
  .summary {{ text-align:justify; }}
  ul {{ margin:3px 0 0; padding-left:15px; }}
  li {{ margin:1.5px 0; }}
  .skills li {{ list-style:none; margin-left:-15px; }}
  .row {{ margin:2px 0 5px; }}
  .row-head {{ display:flex; justify-content:space-between; }}
  .row-sub {{ color:#4a545f; font-size:9.7pt; }}
  .dim {{ color:#7c8792; }}
  .cert {{ color:#1b1f24; margin-top:1px; }}
  .proj-link {{ color:#5a646f; font-size:8.6pt; margin:1px 0 2px; word-break:break-all; }}
  .proj {{ margin-bottom:7px; page-break-inside:avoid; }}
  .proj-head {{ display:flex; align-items:baseline; gap:10px; }}
  .proj-name {{ font-weight:700; }}
  .proj-role {{ color:#2f6df6; font-size:9.4pt; }}
  .proj-time {{ margin-left:auto; color:#7c8792; font-size:9.4pt; }}
  .proj-body p {{ margin:2px 0; color:#3d4650; }}
  .proj-body ul {{ margin-top:2px; }}
</style></head>
<body>
  <div class="head">
    <div class="head-left">
      <div class="name">{name}</div>
      <div class="headline">{headline}</div>
      <div class="contact">{contact}</div>
    </div>
    {_photo_tag(p)}
  </div>
  <div class="rule"></div>

  <h2>专业技能</h2>
  <ul class="skills">{skills_html}</ul>

  <h2>项目经历</h2>
  {proj_html}

  <h2>教育经历</h2>
  {edu_html}
</body></html>"""


def render(profile_path, out_pdf, keep_html=True):
    with open(profile_path, encoding="utf-8") as f:
        prof = json.load(f)
    html = build_html(prof)
    out_pdf = os.path.abspath(out_pdf)
    os.makedirs(os.path.dirname(out_pdf), exist_ok=True)
    html_path = os.path.splitext(out_pdf)[0] + ".html"
    with open(html_path, "w", encoding="utf-8") as f:
        f.write(html)
    b = B()
    file_url = "file:///" + html_path.replace("\\", "/").replace(" ", "%20")
    b._run("printpdf", "--url", file_url, "--out", out_pdf, timeout=180)
    if not keep_html:
        os.remove(html_path)
    size = os.path.getsize(out_pdf)
    return out_pdf, size


if __name__ == "__main__":
    prof = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "profiles", "example.json")
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(ROOT, "reports", "resume.pdf")
    path, size = render(prof, out)
    print(json.dumps({"pdf": path, "bytes": size}, ensure_ascii=False))
