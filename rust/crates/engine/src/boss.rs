//! Boss 投递引擎：open_job / open_chat / send_text / apply_one / drain。
//! 逐字迁移 src/boss.py 的 JS 片段与结果串；节流与中止红线引用 contract 常量。
use crate::cdp::CdpClient;
use crate::greeting;
use contract::constants::{MAX_CONSECUTIVE_FAILS, SENT_PREFIX, THROTTLE_APPLY};
use contract::error::{engine_failed, ApiError};
use serde_json::{json, Value as Json};
use std::time::Duration;

/// 岗位信息（boss.Job）。
#[derive(Debug, Clone)]
pub struct Job {
    pub title: String,
    pub href: String,
    pub url: String,
    pub company: String,
    pub area: String,
    pub tags: Vec<String>,
    pub jd: String,
    pub closed: bool,
    pub has_btn: bool,
}

impl Job {
    pub fn from_json(j: &Json) -> Self {
        Self {
            title: j.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            href: j.get("href").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            url: j.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            company: j.get("company").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            area: j.get("area").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            tags: j.get("tags").and_then(|v| v.as_array()).map(|a| a.iter()
                .filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            jd: String::new(), closed: false, has_btn: false,
        }
    }
    pub fn to_json(&self) -> Json {
        json!({"title": self.title, "href": self.href, "url": self.url,
               "company": self.company, "area": self.area, "tags": self.tags})
    }
}

const SEARCH_JS: &str = r#"(() => {
      const cards=[...document.querySelectorAll('li.job-card-box')];
      return JSON.stringify(cards.map(c => ({
        title: (c.querySelector('.job-name')||{}).innerText || '',
        href: (c.querySelector('a.job-name')||{}).getAttribute ? c.querySelector('a.job-name').getAttribute('href') : '',
        company: (c.querySelector('.boss-name')||{}).innerText || '',
        area: (c.querySelector('.company-location')||{}).innerText || '',
        tags: [...c.querySelectorAll('.tag-list li')].map(x=>x.innerText.trim()),
      })));
    })()"#;

const OPEN_JOB_JS: &str = r#"(() => {
      const t=document.querySelector('.job-banner .name h1, .job-banner .name, h1');
      const jd=document.querySelector('.job-sec-text');
      const body=document.body.innerText;
      return JSON.stringify({
        title: t?t.innerText.replace(/\s+/g,' ').trim():'',
        jd: jd?jd.innerText.trim():'',
        closed: /职位已关闭|停止招聘|已下线/.test(body),
        btn: !!document.querySelector('a.btn-startchat'),
        friend: (document.querySelector('a.btn-startchat')||{getAttribute:()=>null}).getAttribute('data-isfriend'),
      });
    })()"#;

/// search：多城市×关键词由 collect 调度；此处执行单页搜索（JS 片段逐字迁移）。
pub async fn search(client: &mut CdpClient, keyword: &str, city_code: &str, page: i64) -> Result<Vec<Job>, ApiError> {
    let q = urlencoding(keyword);
    let url = format!("https://www.zhipin.com/web/geek/jobs?query={}&city={}&page={}", q, city_code, page);
    client.navigate(&url).await?;
    let ok = client.wait("document.querySelectorAll('li.job-card-box').length > 0", 12_000).await?;
    if !ok { return Ok(vec![]); }
    let raw = client.js(SEARCH_JS).await?;
    let cards: Json = serde_json::from_str(&raw).unwrap_or(json!([]));
    let mut out = Vec::new();
    if let Some(arr) = cards.as_array() {
        for c in arr {
            let href = c.get("href").and_then(|v| v.as_str()).unwrap_or("");
            if !href.starts_with("/job_detail/") { continue; }
            let title = collapse_ws(c.get("title").and_then(|v| v.as_str()).unwrap_or(""));
            out.push(Job {
                title,
                href: href.to_string(),
                url: format!("https://www.zhipin.com{}", href),
                company: c.get("company").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
                area: c.get("area").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
                tags: c.get("tags").and_then(|v| v.as_array()).map(|a| a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
                jd: String::new(), closed: false, has_btn: false,
            });
        }
    }
    Ok(out)
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let mut prev_ws = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !prev_ws { out.push(' '); }
            prev_ws = true;
        } else { out.push(c); prev_ws = false; }
    }
    out.trim().to_string()
}

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// open_job：进入详情、抓 JD、判断 closed/btn（JS 逐字迁移）。
pub async fn open_job(client: &mut CdpClient, job: &mut Job) -> Result<(), ApiError> {
    client.navigate(&job.url).await?;
    client.wait("document.querySelector('.job-sec-text, .job-detail-section')", 12_000).await?;
    let raw = client.js(OPEN_JOB_JS).await?;
    let info: Json = serde_json::from_str(&raw).unwrap_or(json!({}));
    let mut title = info.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if title.is_empty() { title = job.title.clone(); }
    // 去除尾部 "数字-数字元/天"
    let re = regex::Regex::new(r"\s*\d+-\d+元/天.*$").unwrap();
    let cleaned = re.replace(&title, "").trim().to_string();
    job.title = if cleaned.is_empty() { title.clone() } else { cleaned };
    job.jd = info.get("jd").and_then(|v| v.as_str()).unwrap_or("").to_string();
    job.closed = info.get("closed").and_then(|v| v.as_bool()).unwrap_or(false);
    job.has_btn = info.get("btn").and_then(|v| v.as_bool()).unwrap_or(false);
    Ok(())
}

/// open_chat：点立即沟通 → 弹窗确认 → 等输入框。返回 "ok" / "no-btn" / "no-input"。
pub async fn open_chat(client: &mut CdpClient) -> Result<String, ApiError> {
    const CLICK_JS: &str = r#"(() => {
      const a=[...document.querySelectorAll('a.btn-startchat')].filter(e=>e.getBoundingClientRect().width>0)[0];
      if(!a) return 'no-btn';
      a.click(); return 'ok';
    })()"#;
    if client.js(CLICK_JS).await? != "ok" { return Ok("no-btn".into()); }
    for _ in 0..10 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        const POP_JS: &str = r#"(() => !!document.querySelector('.greet-pop .btn-sure, [ka="dialog_confirm"]'))()"#;
        if client.js(POP_JS).await? == "true" {
            const SURE_JS: &str = r#"(() => {
              const btn=[...document.querySelectorAll('.greet-pop .btn-sure, [ka="dialog_confirm"]')].filter(e=>e.getBoundingClientRect().width>10)[0];
              if(btn){btn.click(); return 'ok';} return 'no';
            })()"#;
            let _ = client.js(SURE_JS).await?;
            break;
        }
        let href = client.js("location.href").await?;
        if href.contains("/web/geek/chat") { break; }
    }
    if client.wait("document.querySelector('.chat-input')", 15_000).await? {
        Ok("ok".into())
    } else { Ok("no-input".into()) }
}

/// send_text：清空 → 键盘输入 → 核对 → 按钮态 → 点击 → 验证送达。
/// 结果串：sent / clear-fail:* / fill-fail:* / text-mismatch:* / send-btn:* / unverified:*。
pub async fn send_text(client: &mut CdpClient, text: &str) -> Result<String, ApiError> {
    const CLEAR_JS: &str = r#"(function(){
      var el=document.querySelector('.chat-input');
      if(!el) return 'no-input';
      el.focus();
      el.innerHTML='';
      el.dispatchEvent(new InputEvent('input',{bubbles:true,inputType:'deleteContentBackward',data:null}));
      return (el.innerText||'').trim().length;
    })()"#;
    let cleared = client.js(CLEAR_JS).await?;
    if cleared != "0" { return Ok(format!("clear-fail:{}", cleared)); }

    client.insert_text(text).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    const GOT_JS: &str = r#"(function(){var el=document.querySelector('.chat-input');return el?(el.innerText||'').trim():null;})()"#;
    let got = client.js(GOT_JS).await?;
    if got.len() < 5 { return Ok(format!("fill-fail:{}", got)); }
    if got.replace(' ', "") != text.replace(' ', "") {
        // CR-004：按字符截断，避免 UTF-8 字节切片 panic（中文 3 字节/字，release panic=abort）。
        let head: String = got.chars().take(40).collect();
        return Ok(format!("text-mismatch:{}", head));
    }

    const BTN_JS: &str = r#"(function(){
          var btn=[].slice.call(document.querySelectorAll('button.btn-send')).filter(function(e){return e.getBoundingClientRect().width>10})[0];
          if(!btn) return 'no-btn';
          return btn.className.indexOf('disabled')>=0 ? 'disabled' : 'ready';
        })()"#;
    let mut enabled = client.js(BTN_JS).await?;
    for _ in 0..3 {
        if enabled == "ready" { break; }
        const FOCUS_JS: &str = r#"(function(){
          var el=document.querySelector('.chat-input'); if(!el) return 0;
          el.focus();
          var sel=window.getSelection(), r=document.createRange();
          r.selectNodeContents(el); r.collapse(false);
          sel.removeAllRanges(); sel.addRange(r);
          return 1;
        })()"#;
        let _ = client.js(FOCUS_JS).await?;
        client.insert_text(" ").await?;
        tokio::time::sleep(Duration::from_millis(300)).await;
        const BKSP_JS: &str = r#"(function(){
          var el=document.querySelector('.chat-input'); if(!el) return 0;
          el.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'Backspace',code:'Backspace',keyCode:8}));
          el.dispatchEvent(new KeyboardEvent('keyup',{bubbles:true,key:'Backspace',code:'Backspace',keyCode:8}));
          return 1;
        })()"#;
        let _ = client.js(BKSP_JS).await?;
        tokio::time::sleep(Duration::from_millis(800)).await;
        enabled = client.js(BTN_JS).await?;
    }
    if enabled != "ready" { return Ok(format!("send-btn:{}", enabled)); }

    const CLICK_SEND_JS: &str = r#"(() => {
      const btn=[...document.querySelectorAll('button.btn-send, .btn-send')].filter(e=>e.getBoundingClientRect().width>10)[0];
      btn.click(); return 'clicked';
    })()"#;
    let _ = client.js(CLICK_SEND_JS).await?;
    tokio::time::sleep(Duration::from_millis(1600)).await;

    let head: String = text.chars().take(12).collect();
    const LAST_JS: &str = r#"(() => {
      const items=[...document.querySelectorAll('.message-item.item-myself')];
      if(!items.length) return null;
      return items[items.length-1].innerText.replace(/\s+/g,' ').trim();
    })()"#;
    let mut last = String::new();
    for _ in 0..5 {
        last = client.js(LAST_JS).await?;
        if last.contains(&head) { return Ok("sent".into()); }
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    Ok(format!("unverified:{}", last))
}

/// apply_one：open_job→建话术→open_chat→send_text。结果串与 boss.py:232-247 一致。
pub async fn apply_one(
    client: &mut CdpClient, mut job: Job, profile: &Json, dry: bool, used: &[String],
) -> Result<String, ApiError> {
    open_job(client, &mut job).await?;
    if job.closed { return Ok("closed".into()); }
    if !job.has_btn { return Ok("no-btn".into()); }
    let greeting_text = {
        let limit = contract::constants::GREETING_LIMIT;
        greeting::make_greeting(&job.jd, profile, limit, used)
    };
    if dry { return Ok(format!("dry:{}", greeting_text)); }
    let r = open_chat(client).await?;
    if r != "ok" { return Ok(r); }
    let href = client.js("location.href").await?;
    if !href.contains("/web/geek/chat") { return Ok("no-chat".into()); }
    let res = send_text(client, &greeting_text).await?;
    Ok(format!("{}|{}", res, greeting_text))
}

/// 成功判据：startswith("sent")（冻结，复用 contract::SENT_PREFIX）。
pub fn is_sent(result: &str) -> bool { result.starts_with(SENT_PREFIX) }

/// drain 编排（伪代码 pt2-6）：取 pending 不在 done_keys 的条目按 limit 截断；
/// 连续 MAX_CONSECUTIVE_FAILS 次失败立即中止；投递间隔 THROTTLE_APPLY=0.8s。
/// 此处只做纯调度与结果判据；实际 write_record 由 services 经回调注入。
pub fn drain_plan(items: &[Json], limit: usize, done: &std::collections::HashSet<(String, String)>)
    -> Vec<Json>
{
    let mut todo = Vec::new();
    for j in items {
        let company = j.get("company").and_then(|v| v.as_str()).unwrap_or("");
        let title = j.get("title").and_then(|v| v.as_str()).unwrap_or("");
        if done.contains(&contract::job_key(company, title)) { continue; }
        todo.push(j.clone());
        if todo.len() >= limit { break; }
    }
    todo
}

/// 连续失败中止判据（供 services 使用）。
pub fn should_abort(sent: usize, consecutive_fails: usize) -> bool {
    let _ = sent;
    consecutive_fails >= MAX_CONSECUTIVE_FAILS
}

/// 投递间隔（冻结 0.8s）。
pub async fn throttle_apply() {
    tokio::time::sleep(Duration::from_secs_f64(THROTTLE_APPLY)).await;
}

/// 保留 engine_failed 供 lib 使用（避免未使用 import 警告）。
#[allow(dead_code)]
fn _err(detail: &str) -> ApiError { engine_failed(detail) }
