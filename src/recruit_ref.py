"""外部招聘合集参考：拉取 GitHub 上的国内校招/实习合集，解析成可筛选索引，辅助补充投递。

数据来自第三方社区维护的 Markdown / JSON（不是 Boss 岗位，脚本不会自动投递），
克隆内容与索引都放在 data/recruit/（已在 .gitignore 中忽略，不入公开仓库）。

用法：
  python src/recruit_ref.py --update                          # 克隆/更新三个仓库并重建索引
  python src/recruit_ref.py --build                           # 只重建索引
  python src/recruit_ref.py --stats                           # 看数据量/日期范围
  python src/recruit_ref.py --profile embedded --days 365     # 按 profile 筛选并写清单
  python src/recruit_ref.py --foreign --all-cities --days 365   # 中国境内常见外企，只过滤不招本科应届生的岗位
  python src/recruit_ref.py --foreign --all-cities --days 365 --include-overseas  # 外企不限地点
  python src/recruit_ref.py --keyword 嵌入式,深圳 --limit 20   # 关键词搜索
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
import urllib.parse

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RECRUIT_DIR = os.path.join(ROOT, "data", "recruit")
INDEX_PATH = os.path.join(RECRUIT_DIR, "index.json")
REPORTS_DIR = os.path.join(ROOT, "reports")

# 默认过滤掉明显不匹配在校本科实习的高阶/学术岗位（可用 --all-levels 关闭）
SENIOR_PAT = re.compile(
    r"高级|资深|主管|负责人|专家|总监|经理|架构师|主任|总裁|董事|[1-9]\s*年以上"
    r"|senior|principal|director|head of|\bhead\b|manager|supervisor|\bleader\b|architect|"
    r"staff engineer|tech lead|lead engineer|chief|vice president|\bvp\b"
    r"|(?<![A-Za-z])Sr\.?(?![A-Za-z])",
    re.I)
ACADEMIC_PAT = re.compile(
    r"博士|博士后|博后|PhD|PostDoc|Postdoc|教授|教职|研究助理|RA\b|MPhil|招生", re.I)
# 明显不招本科应届生的补充信号（硕士起步/经验年限/MSL/经理缩写/操作工等）
BACHELOR_NO_PAT = re.compile(
    r"硕士(?:及以上|以上|起步|起)|硕士研究生|研究生(?:及以上|以上|学历)|仅限硕士|"
    r"Medical Science Liaison|\bMSL\b|\bDSM\b|"
    r"[1-9]\s*年(?:以上|及以上)?(?:相关|工作)*(?:工作)?经验|\d+\s*[-~]\s*\d+\s*年(?:以上)?(?:工作)?经验|"
    r"\bmanger\b|(?<![A-Za-z])(?:II|III|IV)(?![A-Za-z])|"
    r"操作工|普工|技工|\boperator\b", re.I)
# 非技术/营销设计类标题（与 boss.py 的 NON_TECH 口径一致）
NOISE_TITLE_PAT = re.compile(
    r"市场|营销|策划|推广|文案|新媒体|媒介|公关|销售|客服|招商|电销|运营|编辑|招聘|人事|"
    r"行政|商务拓展|技术支持|实施|运维|售后|驻场|设计|创意|内容|创作|美术|原画|视频|剪辑|"
    "美工|主播|直播|教研|讲师|教师|售前|咨询|培训|星探|(?<![A-Za-z])(?:UI|UX)(?![A-Za-z])|交互|"
    r"采购|双选会|宣讲会|招聘会|"
    r"产品经理|产品运营|产品助理|沙龙|招才引智|全球行|专场|论坛|峰会|讲座|公开课|训练营|"
    r"研究所|研究院", re.I)
# “AI驱动/角色驱动/驱动下”里的“驱动”不是嵌入式驱动开发
DRIVEN_NOISE_PAT = re.compile(
    r"(?:AI|数据|角色|语音|对话|模型|算法|业务|创新|技术|数字|动画)\s*驱动|驱动下的", re.I)
DRIVER_REAL_PAT = re.compile(
    r"驱动(?:开发|工程师|程序|软件|架构|移植|设计)|(?:Linux|内核|BSP|固件|设备|外设|传感器)\s*驱动|"
    r"驱动\s*开发", re.I)
# 默认排除明显是海外的岗位（可用 --include-overseas 放开）
FOREIGN_LOC_PAT = re.compile(
    r"United States|USA|Canada|India|Bangalore|Remote,|London|United Kingdom|\bUK\b|"
    r"\(US\)|\(UK\)|Singapore|Japan|Korea|Germany|France|Australia|Europe|"
    r"Taiwan|台湾|Hsinchu|Tainan|Taoyuan|Taichung|Kaohsiung|"
    r"印度|日本|韩国|新加坡", re.I)

# 常见“大厂/知名大企业”关键词（用于 --sme 只保留中小公司岗位）
BIG_COMPANIES = (
    "腾讯", "字节", "抖音", "阿里", "淘宝", "天猫", "百度", "美团", "京东", "网易", "华为",
    "小米", "拼多多", "快手", "滴滴", "蚂蚁", "哔哩", "bilibili", "新浪", "携程", "去哪儿",
    "唯品会", "小红书", "得物", "米哈游", "理想", "蔚来", "小鹏", "比亚迪", "宁德时代",
    "中兴", "联想", "商汤", "地平线", "大疆", "科大讯飞", "海康", "大华", "中国移动",
    "中国联通", "中国电信", "国家电网", "南方电网", "中国中车", "中国建筑", "中国石油",
    "中国石化", "虾皮", "shopee", "shein", "货拉拉", "满帮", "58同城", "同程", "途虎",
    "贝壳", "自如", "链家", "格力", "美的", "海尔", "TCL", "创维", "长鑫", "中芯",
    "京东方", "紫光", "用友", "金蝶", "浪潮", "东软", "软通", "中软", "文思", "诚迈",
    "寒武纪", "旷视", "云从", "依图", "第四范式", "零跑", "吉利", "长城汽车", "长安汽车",
    "广汽", "上汽", "一汽", "东风", "奇瑞", "北汽", "赛力斯", "小马智行", "文远知行",
    "Momenta", "元戎启行", "极氪", "岚图", "海信", "传音", "华勤", "闻泰", "立讯", "歌尔",
    "蓝思", "工业富联", "富士康", "迈瑞", "联影", "药明", "恒瑞", "中国东方电气",
    "中国电子", "中国电科", "中国航天", "中国航空", "中国船舶", "中国兵器", "中核",
    "中广核", "国家能源", "国电投", "中国华能", "中国大唐", "中国华电", "中国三峡",
    "GitLab", "gitlab", "PostHog", "posthog", "NVIDIA", "Intel", "Intel", "Amazon",
    "Google", "Microsoft", "Apple", "Meta", "三星", "西门子", "博世", "施耐德", "ABB",
    "飞利浦", "松下", "索尼", "丰田", "本田", "大众", "宝马", "奔驰", "特斯拉", "甲骨文",
    "SAP", "IBM", "埃森哲", "德勤", "普华永道", "安永", "毕马威",
    "vivo", "oppo", "荣耀", "360", "应用材料", "英特尔", "Intel", "恩智浦", "NXP",
    "高通", "博通", "德州仪器", "AMD", "英伟达", "戴尔", "惠普", "思科", "中车",
    "东方电气", "中讯邮电", "中国航发", "中国兵器", "中国电子科技",
)


# 标题含技术/研发/实习/校招关键词（用于 --tech 过滤纯销售/市场/医疗代表类岗位）
TECH_TITLE_PAT = re.compile(
    r"工程师|技术员|研发|开发|算法|软件|硬件|电子|电气|嵌入|驱动|固件|芯片|半导体|测试|系统|数据|网络|安全|"
    r"(?<![A-Za-z])(?:AI|LLM|Agent)(?![A-Za-z])|"
    r"\b(?:intern(?:ship)?|engineer(?:ing)?|developer|software|hardware|firmware|algorithm|scientist|"
    r"technologist|technician|test(?:ing)?|campus|graduate)\b|2027|校招|实习", re.I)


def is_big_company(name):
    n = (name or "").lower()
    return any(b.lower() in n for b in BIG_COMPANIES)


# 常见外企/合资公司关键词（用于 --foreign 只看外企岗位）
FOREIGN_COMPANIES = (
    # 已在当前索引中出现
    "辉瑞", "Pfizer", "恩智浦", "NXP", "科磊", "KLA", "3M", "应用材料", "Applied Materials",
    "雅培", "Abbott", "阿斯利康", "AstraZeneca", "英伟达", "NVIDIA", "英特尔", "Intel",
    "IBM", "微软", "Microsoft", "高通", "Qualcomm", "苹果", "Apple", "戴尔", "Dell",
    # 其他常见外企/合资（数据源扩充后同样生效）
    "AMD", "博通", "Broadcom", "德州仪器", "Texas Instruments", "英飞凌", "Infineon",
    "意法半导体", "STMicroelectronics", "瑞萨", "Renesas", "安森美", "onsemi", "美光", "Micron",
    "安谋", "爱立信", "Ericsson", "诺基亚", "Nokia", "思科", "Cisco", "甲骨文", "Oracle",
    "SAP", "西门子", "Siemens", "博世", "Bosch", "施耐德", "Schneider", "ABB", "飞利浦", "Philips",
    "霍尼韦尔", "Honeywell", "艾默生", "Emerson", "罗克韦尔", "Rockwell", "欧姆龙", "Omron",
    "基恩士", "Keyence", "松下", "Panasonic", "索尼", "Sony", "三星", "Samsung", "LG",
    "丰田", "Toyota", "本田", "Honda", "日产", "Nissan", "大众汽车", "Volkswagen", "宝马", "BMW",
    "奔驰", "Mercedes-Benz", "特斯拉", "Tesla", "福特", "Ford", "通用汽车", "General Motors",
    "现代汽车", "起亚", "沃尔沃", "Volvo", "空客", "Airbus", "波音", "Boeing",
    "发那科", "FANUC", "安川", "Yaskawa", "库卡", "KUKA", "蔡司", "ZEISS", "TRUMPF",
    "丹佛斯", "Danfoss", "康明斯", "Cummins", "卡特彼勒", "Caterpillar", "约翰迪尔", "Deere",
    "强生", "Johnson & Johnson", "罗氏", "Roche", "诺华", "Novartis", "默沙东", "MSD",
    "赛诺菲", "Sanofi", "葛兰素史克", "GSK", "拜耳", "Bayer", "礼来", "Eli Lilly",
    "诺和诺德", "Novo Nordisk", "勃林格殷格翰", "Boehringer", "武田", "Takeda",
    "赛默飞", "Thermo Fisher", "安捷伦", "Agilent", "丹纳赫", "Danaher", "默克", "Merck",
    "巴斯夫", "BASF", "陶氏", "Dow", "杜邦", "DuPont", "汉高", "Henkel", "赢创", "Evonik",
    "联合利华", "Unilever", "宝洁", "Procter", "雀巢", "Nestle", "可口可乐", "Coca-Cola",
    "百事", "PepsiCo", "麦当劳", "McDonald", "星巴克", "Starbucks", "沃尔玛", "Walmart",
    "宜家", "IKEA", "耐克", "Nike", "阿迪达斯", "Adidas", "壳牌", "Shell",
    "埃克森美孚", "Exxon", "道达尔", "TotalEnergies", "英国石油",
    "埃森哲", "Accenture", "德勤", "Deloitte", "普华永道", "PwC", "安永", "毕马威", "KPMG",
    "亚马逊", "Amazon", "谷歌", "Google", "Meta", "GitLab", "PostHog",
)


def is_foreign_company(name):
    n = (name or "").strip()
    if not n or "://" in n:
        return False
    for kw in FOREIGN_COMPANIES:
        if re.fullmatch(r"[A-Za-z0-9&.+\- ]+", kw):
            if re.search(r"(?<![A-Za-z0-9])" + re.escape(kw) + r"(?![A-Za-z0-9])", n, re.I):
                return True
        elif kw in n:
            return True
    return False


NON_CN_LOC_PAT = re.compile(
    r"Taiwan|TWN|Hsinchu|Tainan|Taoyuan|Taichung|Kaohsiung|Chiayi|Singapore|"
    r"United States|USA|Canada|India|Bangalore|London|United Kingdom|\bUK\b|Japan|Korea|Germany|France|Australia|Europe|"
    r"Phoenix|\bAZ\b|\(US\)|\(UK\)|印度|日本|韩国|新加坡|台湾", re.I)
CN_LOC_PAT = re.compile(
    r"中国|China|PRC|CHN|(?<![A-Za-z])CN(?![A-Za-z])|"
    r"北京|上海|深圳|广州|天津|重庆|苏州|杭州|成都|西安|南京|武汉|合肥|无锡|厦门|长沙|郑州|济南|青岛|大连|沈阳|宁波|"
    r"温州|福州|南昌|昆明|贵阳|南宁|海口|兰州|太原|石家庄|哈尔滨|长春|呼和浩特|乌鲁木齐|银川|西宁|拉萨|"
    r"中山|珠海|东莞|佛山|惠州|常州|南通|嘉兴|绍兴|泉州|湖州|临沂|淄博|亦庄|"
    r"Beijing|Shanghai|Shenzhen|Guangzhou|Tianjin|Chongqing|Suzhou|Hangzhou|Chengdu|Xi'an|Xian|Hefei|Nanjing|"
    r"Wuhan|Wuxi|Xiamen|Changsha|Zhengzhou|Jinan|Qingdao|Dalian|Shenyang|Ningbo|Wenzhou|Fuzhou|Nanchang|Kunming|"
    r"Guiyang|Nanning|Haikou|Lanzhou|Taiyuan|Shijiazhuang|Harbin|Changchun|Hohhot|Urumqi|Yinchuan|Xining", re.I)


def is_china_location(it):
    """判断岗位是否在中国大陆（排除港澳台/海外）；“N 个地点”时用 Workday 链接里的地点路径。"""
    loc = (it.get("location") or "").strip()
    if re.fullmatch(r"(?:remote|hybrid)(?:\s*\([^)]*\))?", loc, re.I):
        return False
    if NON_CN_LOC_PAT.search(loc):
        return False
    if CN_LOC_PAT.search(loc):
        return True
    url = it.get("url") or ""
    m = re.search(r"/job/([^/?#]+)", url)
    path = m.group(1) if m else ""
    if path:
        if NON_CN_LOC_PAT.search(path):
            return False
        if CN_LOC_PAT.search(path):
            return True
    # 地点为“N 个地点/Locations”且链接里也没写地点，或原本无地点：无法确认非中国，先保留
    return True


INSTITUTE_PAT = re.compile(r"研究所|研究院|大学|学院|中学|小学|医院|双选会|宣讲会|招聘会|沙龙|论坛|峰会")

# source 名 -> (本地目录名, 仓库地址)
SOURCES = {
    "Campus2027": (
        "Campus2027",
        "https://github.com/namewyf/Campus2027.git",
    ),
    "job-radar": (
        "job-radar",
        "https://github.com/Jasmine-Liu-min/job-radar.git",
    ),
    "Xbotics": (
        "Xbotics-Embodied-AI-Job",
        "https://github.com/Xbotics-Embodied-AI-club/Xbotics-Embodied-AI-Job.git",
    ),
}


def _out(msg):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass
    print(msg)


def norm_date(s):
    """把 2026/7/20、2026年11月12日、20250213 等尽量归一成 YYYY-MM-DD；失败返回空串。"""
    s = str(s or "").strip()
    m = re.search(r"(20\d{2})[-/.年](\d{1,2})[-/.月](\d{1,2})", s)
    if m:
        try:
            return dt.date(int(m.group(1)), int(m.group(2)), int(m.group(3))).isoformat()
        except ValueError:
            return ""
    m = re.search(r"(20\d{2})[-/.年](\d{1,2})", s)
    if m:
        try:
            return dt.date(int(m.group(1)), int(m.group(2)), 1).isoformat()
        except ValueError:
            return ""
    m = re.search(r"(20\d{2})(\d{2})(\d{2})", s)
    if m:
        try:
            return dt.date(int(m.group(1)), int(m.group(2)), int(m.group(3))).isoformat()
        except ValueError:
            return ""
    return ""


def _clean_md(s):
    s = re.sub(r"<[^>]+>", "", s or "")
    s = re.sub(r"!\[[^\]]*\]\([^)]*\)", "", s)
    s = re.sub(r"\s+", " ", s)
    return s.strip()


# ---------------- 各数据源解析 ----------------

def parse_campus2027():
    """namewyf/Campus2027：README.md 里的 Markdown 表格（校招提前批/正式批/实习篇）。"""
    path = os.path.join(RECRUIT_DIR, "Campus2027", "README.md")
    if not os.path.exists(path):
        return []
    items = []
    section, sub = "", ""
    with open(path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            s = raw.strip()
            if s.startswith("### "):
                sub = s[4:].strip()
                continue
            if s.startswith("## "):
                section, sub = s[3:].strip(), ""
                continue
            if not (s.startswith("|") and s.endswith("|")):
                continue
            cells = [c.strip() for c in s.strip("|").split("|")]
            if len(cells) < 4:
                continue
            if cells[0].replace("*", "") == "公司" or set(cells[0]) <= set("-: "):
                continue
            company = _clean_md(cells[0]).replace("**", "")
            link_cell = cells[1] if len(cells) > 1 else ""
            m = re.search(r"\[([^\]]+)\]\((https?://[^)\s]+)\)", link_cell)
            if m:
                status, url = m.group(1).strip(), m.group(2).strip()
            else:
                u = re.search(r"https?://[^\s)\]]+", link_cell)
                status = _clean_md(re.sub(r"https?://[^\s)\]]+", "", link_cell))[:40]
                url = u.group(0) if u else ""
            date = norm_date(cells[2] if len(cells) > 2 else "")
            loc = _clean_md(cells[3] if len(cells) > 3 else "")
            note = _clean_md(cells[4] if len(cells) > 4 else "")
            title = " · ".join(x for x in (section, sub, status) if x)
            text = " ".join(x for x in (company, status, loc, note, section, sub) if x)
            items.append({
                "source": "Campus2027",
                "company": company,
                "title": title,
                "location": loc,
                "date": date,
                "url": url,
                "kind": section,
                "note": note,
                "text": text[:500],
            })
    return items


def parse_job_radar():
    """Jasmine-Liu-min/job-radar：data/jobs.json 已是结构化岗位。"""
    path = os.path.join(RECRUIT_DIR, "job-radar", "data", "jobs.json")
    if not os.path.exists(path):
        return []
    try:
        rows = json.load(open(path, encoding="utf-8"))
    except Exception:
        return []
    if isinstance(rows, dict):
        rows = rows.get("jobs") or rows.get("items") or []
    items = []
    for j in rows:
        if not isinstance(j, dict):
            continue
        title = str(j.get("title") or "").strip()
        company = str(j.get("company_name") or "").strip()
        if not title:
            continue
        loc = str(j.get("location") or "").strip()
        date = norm_date(j.get("publish_time")) or norm_date(j.get("first_seen"))
        url = str(j.get("official_url") or j.get("backup_url") or "").strip()
        jd = _clean_md(j.get("jd_text") or "")
        tags = j.get("tags")
        note = " ".join(tags) if isinstance(tags, list) else str(tags or "")
        items.append({
            "source": "job-radar",
            "company": company,
            "title": title,
            "location": loc,
            "date": date,
            "url": url,
            "kind": str(j.get("org_type") or ""),
            "note": note.strip(),
            "text": " ".join(x for x in (company, title, loc, note, jd) if x)[:500],
        })
    return items


def parse_xbotics():
    """Xbotics-Embodied-AI-Job：README 链接 + 2025/ 目录下每个 .md 是一条岗位。"""
    base = os.path.join(RECRUIT_DIR, "Xbotics-Embodied-AI-Job")
    if not os.path.isdir(base):
        return []
    readme = os.path.join(base, "README.md")
    link_titles = {}
    if os.path.exists(readme):
        txt = open(readme, encoding="utf-8", errors="replace").read()
        for m in re.finditer(r"\[([^\]]+)\]\((\./20\d{2}/[^)\s]+?\.md)\)", txt):
            rel = urllib.parse.unquote(m.group(1)).lstrip("./").replace("\\", "/")
            link_titles.setdefault(rel, _clean_md(m.group(1)))
    items = []
    for cur, dirs, files in os.walk(base):
        dirs[:] = [d for d in dirs if d != ".git"]
        for fn in files:
            if not fn.lower().endswith(".md"):
                continue
            full = os.path.join(cur, fn)
            rel = os.path.relpath(full, base).replace("\\", "/")
            if rel.lower() == "readme.md":
                continue
            try:
                content = open(full, encoding="utf-8", errors="replace").read()
            except Exception:
                continue
            plain = _clean_md(content)
            title = link_titles.get(rel)
            if not title:
                for line in content.splitlines():
                    t = _clean_md(line.lstrip("#").strip())
                    if t:
                        title = t[:80]
                        break
            title = title or os.path.splitext(fn)[0]
            date = norm_date(os.path.splitext(fn)[0]) or norm_date(rel)
            ext = re.search(r"https?://[^\s)\]>\"']+", content)
            url = ext.group(0) if ext else (
                "https://github.com/Xbotics-Embodied-AI-club/Xbotics-Embodied-AI-Job/blob/main/"
                + urllib.parse.quote(rel)
            )
            company = re.split(r"\s*[-–—|｜]\s*", title)[0][:40]
            items.append({
                "source": "Xbotics",
                "company": company,
                "title": title,
                "location": "",
                "date": date,
                "url": url,
                "kind": "具身智能/机器人/嵌入式",
                "note": rel,
                "text": " ".join(x for x in (title, plain) if x)[:500],
            })
    return items


# ---------------- 索引构建 / 更新 ----------------

def build_index():
    os.makedirs(RECRUIT_DIR, exist_ok=True)
    items, counts = [], {}
    for name, fn in (("Campus2027", parse_campus2027), ("job-radar", parse_job_radar), ("Xbotics", parse_xbotics)):
        try:
            got = fn()
        except Exception as e:
            _out(f"[warn] 解析 {name} 失败：{e}")
            got = []
        counts[name] = len(got)
        items.extend(got)
    items.sort(key=lambda x: (x.get("date") or "", x["source"], x.get("company") or ""), reverse=True)
    data = {
        "built_at": dt.datetime.now().strftime("%Y-%m-%d %H:%M:%S"),
        "counts": counts,
        "items": items,
    }
    with open(INDEX_PATH, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False)
    return data


def load_index(rebuild=False):
    if rebuild or not os.path.exists(INDEX_PATH):
        return build_index()
    try:
        with open(INDEX_PATH, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return build_index()


def update_sources():
    os.makedirs(RECRUIT_DIR, exist_ok=True)
    for name, (dirname, url) in SOURCES.items():
        folder = os.path.join(RECRUIT_DIR, dirname)
        if os.path.isdir(os.path.join(folder, ".git")):
            p = subprocess.run(["git", "-C", folder, "pull", "--ff-only", "--quiet"],
                               capture_output=True, text=True, encoding="utf-8", errors="replace")
            if p.returncode == 0:
                _out(f"[更新] {name} 已是最新/已拉取")
            else:
                _out(f"[warn] {name} 更新失败：{(p.stderr or p.stdout).strip()[:160]}")
        else:
            p = subprocess.run(["git", "clone", "--depth", "1", "--quiet", url, folder],
                               capture_output=True, text=True, encoding="utf-8", errors="replace")
            _out(f"[{'克隆' if p.returncode == 0 else '失败'}] {name}" + ("" if p.returncode == 0 else f"：{p.stderr[:160]}"))


# ---------------- 筛选 ----------------

def _contains(hay, word):
    """短英文词（ai/cv/c++ 等）按词边界匹配，避免 ai 命中 detail。"""
    w = word.lower()
    if re.fullmatch(r"[a-z0-9+#.]{1,3}", w):
        return re.search(r"(?<![a-z0-9])" + re.escape(w) + r"(?![a-z0-9])", hay) is not None
    return w in hay


def load_profile(ref):
    p = ref
    if not os.path.exists(p):
        fn = p if p.endswith(".json") else p + ".json"
        p = os.path.join(ROOT, "profiles", fn)
    with open(p, encoding="utf-8") as f:
        return json.load(f), os.path.splitext(os.path.basename(p))[0]


def filter_items(items, args, profile=None):
    kws = [k.strip().lower() for k in (args.keyword or "").split(",") if k.strip()]
    cities = [c.strip() for c in (args.city or "").split(",") if c.strip()]
    includes, excludes = [], []
    prefer, avoid = [], []
    if profile:
        if not getattr(args, "all_cities", False):
            cities = cities or [c for c in profile.get("cities") or [] if c]
        includes = [str(w).lower() for w in profile.get("include") or [] if str(w).strip()]
        excludes = [str(w).lower() for w in profile.get("exclude") or [] if str(w).strip()]
        prefer = [str(w).lower() for w in profile.get("prefer") or [] if str(w).strip()]
        avoid = [str(w).lower() for w in profile.get("avoid") or [] if str(w).strip()]
    src_filter = [s.strip().lower() for s in (args.source or "").split(",") if s.strip()]
    cutoff = ""
    if args.days and args.days > 0:
        cutoff = (dt.date.today() - dt.timedelta(days=args.days)).isoformat()
    today = dt.date.today()
    junior_flag = bool(getattr(args, "junior_only", False))
    junior_pat = re.compile(r"实习|校招|应届|秋招|春招|2027|27届|暑期|intern", re.I)
    # --foreign 默认按“在中国的外企 + 只过滤不招本科应届生的岗位”处理，其余全保留
    bachelor_mode = (bool(getattr(args, "bachelor_only", False))
                     or (bool(getattr(args, "foreign", False)) and not getattr(args, "all_levels", False)))

    scored = []
    for it in items:
        if src_filter and it.get("source", "").lower() not in src_filter:
            continue
        if getattr(args, "sme", False):
            comp = it.get("company") or ""
            if is_big_company(comp) or INSTITUTE_PAT.search(comp):
                continue
        if getattr(args, "foreign", False):
            if not is_foreign_company(it.get("company") or ""):
                continue
            if not getattr(args, "include_overseas", False) and not is_china_location(it):
                continue
        if cutoff:
            d = it.get("date") or ""
            if not d or d < cutoff:
                continue
        title = it.get("title") or ""
        title_l = title.lower()
        loc = it.get("location") or ""
        short_hay = " ".join([it.get("company") or "", title, loc, it.get("note") or ""]).lower()
        hay = " ".join([short_hay, it.get("text") or ""]).lower()
        if cities:
            if loc and not any(c in loc for c in cities) and not re.search(
                    r"全国|不限|远程|remote|global|全球", loc, re.I):
                continue
        if not getattr(args, "include_overseas", False) and (
                FOREIGN_LOC_PAT.search(loc + " " + title)
                or re.fullmatch(r"(?:remote|hybrid)(?:\s*\([^)]*\))?", loc.strip(), re.I)):
            continue
        if kws and not all(_contains(hay, k) for k in kws):
            continue
        is_junior = bool(junior_pat.search(title + " " + (it.get("note") or "")))
        if junior_flag and not is_junior:
            continue
        if not args.all_levels:
            if bachelor_mode:
                if (SENIOR_PAT.search(title) or ACADEMIC_PAT.search(title)
                        or BACHELOR_NO_PAT.search(title + " " + (it.get("note") or ""))):
                    continue
            elif (SENIOR_PAT.search(title) or ACADEMIC_PAT.search(title)
                  or NOISE_TITLE_PAT.search(title)):
                continue
        if not bachelor_mode and DRIVEN_NOISE_PAT.search(title) and not DRIVER_REAL_PAT.search(title):
            continue
        if getattr(args, "tech", False) and not TECH_TITLE_PAT.search(title):
            continue
        if excludes and any(_contains(title_l, w) for w in excludes):
            continue
        score = 0
        if includes:
            title_hits = [w for w in includes if _contains(title_l, w)]
            short_hits = [w for w in includes if _contains(short_hay, w)]
            text_hits = [w for w in includes if w not in short_hits and _contains(hay, w)]
            if it.get("source") == "job-radar":
                # 招聘平台 JD 正文很长，只认标题命中，避免 JD 里的“电子/测试”等词把无关岗位带进来
                if not title_hits:
                    continue
                score += 6 * len(title_hits) + min(3, len(text_hits))
            else:
                if not short_hits and not text_hits:
                    continue
                score += (6 * len(title_hits) + 2 * len([w for w in short_hits if w not in title_hits])
                          + min(4, len(text_hits)))
        if kws:
            score += sum(3 if _contains(title_l, k) else 1 for k in kws)
        if prefer:
            score += 4 * sum(1 for w in prefer if _contains(title_l, w))
        if avoid:
            score -= 3 * sum(1 for w in avoid if _contains(title_l, w))
        if is_junior:
            score += 3
        if cities and loc and any(c in loc for c in cities):
            score += 3
        d = it.get("date") or ""
        if d:
            try:
                days_ago = (today - dt.date.fromisoformat(d)).days
                score += max(0, 4 - max(0, days_ago) // 90)
            except ValueError:
                pass
        scored.append((score, it))
    scored.sort(key=lambda x: (x[1].get("date") or "", x[1].get("source") or ""), reverse=True)
    scored.sort(key=lambda x: x[0], reverse=True)  # 稳定排序：同分按日期从新到旧
    return [it for _, it in scored]


def _esc(s, n=120):
    s = str(s or "").replace("|", "\\|").replace("\n", " ").strip()
    return s if len(s) <= n else s[: n - 1] + "…"


def write_shortlist(name, items, limit, args):
    os.makedirs(REPORTS_DIR, exist_ok=True)
    path = os.path.join(REPORTS_DIR, f"recruit_shortlist_{name}.md")
    shown = items[:limit]
    if getattr(args, "foreign", False):
        scope = "在中国的外企（按公司名匹配常见外企/合资）"
    elif args.sme:
        scope = "中小公司（已排除大厂/知名大企业）"
    else:
        scope = "全部公司"
    lines = [
        f"# 外部招聘合集 · 筛选结果（{name}）",
        "",
        f"- 生成时间：{dt.datetime.now().strftime('%Y-%m-%d %H:%M')}",
        f"- 范围：{scope}；命中 {len(items)} 条，展示前 {len(shown)} 条"
        + (f"；时间范围：近 {args.days} 天" if args.days else "")
        + (f"；关键词：{args.keyword}" if args.keyword else "")
        + ("；仅技术/实习/校招标题" if getattr(args, "tech", False) else "")
        + ("；仅过滤不招本科应届生的岗位，其余保留"
           if (getattr(args, "bachelor_only", False)
               or (getattr(args, "foreign", False) and not getattr(args, "all_levels", False))) else ""),
        "- 数据来源：GitHub 第三方社区合集，非 Boss 岗位，投递前请以官网为准",
        "",
        "| # | 公司 | 岗位/标题 | 地点 | 日期 | 来源 | 链接 |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for i, it in enumerate(shown, 1):
        url = it.get("url") or ""
        link = f"[投递/详情]({url})" if url else ""
        lines.append("| {} | {} | {} | {} | {} | {} | {} |".format(
            i, _esc(it.get("company"), 24), _esc(it.get("title"), 70),
            _esc(it.get("location"), 26) or "-", it.get("date") or "-",
            it.get("source") or "", link))
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    return path


def main():
    ap = argparse.ArgumentParser(description="外部招聘合集参考（Campus2027 / job-radar / Xbotics）")
    ap.add_argument("--update", action="store_true", help="克隆/更新三个仓库，随后重建索引")
    ap.add_argument("--build", action="store_true", help="重新解析并生成索引")
    ap.add_argument("--stats", action="store_true", help="显示各数据源数量与日期范围")
    ap.add_argument("--profile", default="", help="按 profiles/<name>.json 筛选（也可传路径）")
    ap.add_argument("--keyword", default="", help="关键词，逗号分隔（全部命中）")
    ap.add_argument("--city", default="", help="城市，逗号分隔（覆盖 profile.cities）")
    ap.add_argument("--source", default="", help="来源过滤：Campus2027,job-radar,Xbotics")
    ap.add_argument("--days", type=int, default=0, help="只要近 N 天的条目（按日期字段，无日期的不计）")
    ap.add_argument("--limit", type=int, default=30, help="展示/写入条数上限")
    ap.add_argument("--all-levels", action="store_true", help="不过滤高级/资深/博士/博后等岗位")
    ap.add_argument("--junior-only", action="store_true", help="只要标题/备注含 实习/校招/应届/2027 等的条目")
    ap.add_argument("--include-overseas", action="store_true", help="不排除海外地点岗位")
    ap.add_argument("--sme", action="store_true", help="只保留中小公司岗位（按公司名排除大厂/知名大企业）")
    ap.add_argument("--foreign", action="store_true", help="只保留外企/合资岗位（按公司名匹配常见外企）")
    ap.add_argument("--tech", action="store_true", help="只要标题含技术/研发/实习/校招关键词的岗位")
    ap.add_argument("--bachelor-only", action="store_true",
                    help="只过滤不招本科应届生的岗位（高级/主管/经理/博士/硕士起步/经验年限等），其余全保留")
    ap.add_argument("--all-cities", action="store_true", help="忽略 profile 的城市限制（用于中小公司全国岗位）")
    args = ap.parse_args()

    if args.sme and args.foreign:
        ap.error("--sme 与 --foreign 不能同时使用")

    if args.update:
        update_sources()
        data = build_index()
    elif args.build:
        data = build_index()
    else:
        data = load_index()

    items = data.get("items", [])

    if args.stats or (not args.profile and not args.keyword and not args.update and not args.build):
        _out(f"索引构建时间：{data.get('built_at')} | 共 {len(items)} 条")
        for name in SOURCES:
            sub = [x for x in items if x.get("source") == name]
            dates = sorted(x["date"] for x in sub if x.get("date"))
            rng = f"{dates[0]} ~ {dates[-1]}" if dates else "无日期"
            _out(f"  {name:<10} {len(sub):>5} 条 | 日期范围 {rng}")
        if not args.profile and not args.keyword:
            if args.stats:
                return

    profile, pname = (None, "search")
    if args.profile:
        profile, pname = load_profile(args.profile)
        if not (profile.get("include") or profile.get("exclude")) and not args.keyword:
            _out(f"[warn] profiles/{pname}.json 没有 include/exclude 岗位族词表（该 profile 可能只用于渲染简历），"
                 f"请改用 --profile embedded / --profile algo，或加 --keyword 关键词")
            return
        _out(f"[profile] {pname} | 城市={profile.get('cities')} | 过滤词={len(profile.get('include') or [])} 个")

    matched = filter_items(items, args, profile)
    _out(f"[结果] 命中 {len(matched)} 条" + (f"，展示前 {min(len(matched), args.limit)} 条：" if matched else ""))
    for i, it in enumerate(matched[: args.limit], 1):
        _out(f"{i:>2}. [{it.get('source')}] {it.get('date') or '----------'} | "
             f"{it.get('company') or '-'} | {it.get('title') or '-'} | {it.get('location') or '-'}")
        if it.get("url"):
            _out(f"    {it['url']}")

    if args.profile or args.foreign or args.sme or args.tech:
        prefix = "foreign" if args.foreign else ("sme" if args.sme else "")
        parts = [p for p in (prefix, "tech" if args.tech else "", pname if args.profile else "") if p]
        fname = "_".join(parts) or "search"
        path = write_shortlist(fname, matched, args.limit, args)
        _out(f"[清单] {path}")


if __name__ == "__main__":
    main()
