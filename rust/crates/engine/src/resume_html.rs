//! 简历 HTML 模板：逐字迁移 render_resume.py:29-127（0.2.0.0 build_html）。
//! 个人信息全部来自 profile JSON，代码无真实信息。产出可被 Page.printToPDF 渲染的 HTML。
use serde_json::Value as Json;

fn s(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn arr_lines(v: Option<&Json>) -> Vec<String> {
    v.and_then(|x| x.as_str()).unwrap_or("")
        .split('\n').map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// 逐字复刻 render_resume.build_html。
pub fn render_resume_html(profile: &Json) -> String {
    let direction = {
        let d = s(profile.get("direction"));
        if d.is_empty() { s(profile.get("label")) } else { d }
    };
    let skills: Vec<String> = arr_lines(profile.get("skills"));
    let projs = profile.get("projects").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let typo = profile.get("typography");
    let font_pt = {
        let f = s(typo.and_then(|t| t.get("font_pt")));
        if f.is_empty() { "10.1pt".to_string() } else { f }
    };
    let line_h = {
        let l = s(typo.and_then(|t| t.get("line_height")));
        if l.is_empty() { "1.60".to_string() } else { l }
    };

    // 教育经历
    let mut edu_html = String::new();
    if let Some(edus) = profile.get("edu").and_then(|v| v.as_array()) {
        for e in edus {
            let certs = s(e.get("certs"));
            let certs_html = if certs.is_empty() { String::new() }
                else { format!("<div class=\"row-sub cert\">证书：{}</div>", certs) };
            edu_html.push_str(&format!(r#"<div class="row">
              <div class="row-head"><b>{}</b><span>{}</span></div>
              <div class="row-sub">{} · {}　<span class="dim">{}</span></div>
              {}
            </div>"#,
                s(e.get("school")), s(e.get("period")), s(e.get("major")), s(e.get("degree")),
                s(e.get("extra")), certs_html));
        }
    }

    // 项目经历
    let mut proj_html = String::new();
    for pr in &projs {
        let start = s(pr.get("start"));
        let end = s(pr.get("end"));
        let period = format!("{} - {}", start, if end.is_empty() { "至今" } else { &end });
        let ach: String = arr_lines(pr.get("achievement")).iter()
            .map(|x| format!("<li>{}</li>", x)).collect();
        let desc: String = arr_lines(pr.get("desc")).iter()
            .map(|x| format!("<p>{}</p>", x)).collect();
        let link = s(pr.get("link"));
        let link_html = if link.is_empty() { String::new() }
            else { format!("<div class=\"proj-link\">{}</div>", link.replace("https://", "")) };
        proj_html.push_str(&format!(r#"
        <div class="proj">
          <div class="proj-head">
            <span class="proj-name">{}</span>
            <span class="proj-role">{}</span>
            <span class="proj-time">{}</span>
          </div>
          {}
          <div class="proj-body">{}{}</div>
        </div>"#,
            s(pr.get("name")), s(pr.get("role")), period, link_html, desc,
            format!("<ul>{}</ul>", ach)));
    }

    let skills_html: String = skills.iter()
        .map(|x| format!("<li>{}</li>", x.trim_start_matches('·').trim())).collect();
    let name = s(profile.get("name"));
    let headline = s(profile.get("headline"));
    let contact = s(profile.get("contact")).replace("{direction}", &direction);

    format!(r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8">
<style>
  @page {{ size: A4; margin: 12mm 13mm 10mm 13mm; }}
  * {{ box-sizing: border-box; }}
  body {{ margin:0 auto; width:184mm; font-family: "Microsoft YaHei","PingFang SC",sans-serif; color:#1b1f24;
         font-size:{}; line-height:{}; }}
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
      <div class="name">{}</div>
      <div class="headline">{}</div>
      <div class="contact">{}</div>
    </div>
    {}
  </div>
  <div class="rule"></div>

  <h2>专业技能</h2>
  <ul class="skills">{}</ul>

  <h2>项目经历</h2>
  {}

  <h2>教育经历</h2>
  {}
</body></html>"#,
        font_pt, line_h, name, headline, contact, "", skills_html, proj_html, edu_html)
}
