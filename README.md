# Boss 直聘自动投递助手（开源精简版）

一个基于 **Python + Node.js（原生 CDP）+ 本机 Chrome** 的求职投递工具：按岗位族 profile 搜索岗位、过滤不匹配职位、针对 JD 生成打招呼话术、自动发起沟通并发送消息，同时支持按岗位族渲染定制简历 PDF、填写 Boss 在线简历、同步附件简历、采集 JD 做技能词调研。

> 仓库内只包含**虚构的示例配置**，不包含任何真实姓名、学校、联系方式、简历内容、照片、投递记录或浏览器登录态。使用前请按下方步骤在本地创建自己的私有配置。

## 目录结构

```
.
├── cdp.cjs                  # 极简 CDP 驱动（Node 22 原生 WebSocket，无 npm 依赖）
├── src/
│   ├── cdp.py               # Python 侧 CDP 封装（B 类：js/goto/click/upload/...）
│   ├── boss.py              # 搜索、岗位族过滤、进详情、发起沟通、发送话术
│   ├── pipeline.py          # JD 解析 + 定制打招呼话术
│   ├── render_resume.py     # profile → 简历 HTML → PDF
│   ├── measure_resume.py    # 量简历版式（行数、单行检查、页高）
│   ├── resume_sync.py       # 同步在线简历（个人优势/技能/项目）与附件简历
│   ├── resume_edit.py       # 按项目名编辑在线简历项目经历
│   ├── run_all.py           # 收集岗位池 → 分批投递 → 查看状态
│   ├── run_batch.py         # 按岗位族批量投递（小批量）
│   ├── pool_filter.py       # 按新规则重新清洗已有岗位池
│   ├── survey_jd.py         # 抓 JD 统计技能词命中率
│   ├── recruit_ref.py       # 拉取 GitHub 校招/实习合集并按 profile 生成外部机会清单
│   └── gh_scout.py          # GitHub 项目搜索/打分（素材调研）
├── profiles/
│   └── example.json         # 虚构示例配置（唯一入库的 profile）
├── assets/
│   └── .gitkeep             # 本地放照片的目录（内容不入库）
└── .gitignore
```

## 环境要求

- Python 3.9+（只用标准库，无需 `pip install`）
- Node.js 22+（`cdp.cjs` 使用内置 `WebSocket` / `fetch`；也可通过环境变量 `BOSS_NODE` 指定 node 路径）
- Chrome 或 Edge（`cdp.cjs` 默认按 Windows 常见安装路径查找；macOS / Linux 请修改 `cdp.cjs` 中 `launch` 命令的 `chrome` 候选路径）

## 快速开始

### 1. 启动带调试端口的浏览器并手动登录

```bash
node cdp.cjs launch --port 9222 --profile _chrome_prof --url https://www.zhipin.com
```

在打开的浏览器里**手动扫码/账号登录** Boss 直聘。脚本不会读取、保存或上传你的账号密码；登录态只存在本机的 `_chrome_prof/` 目录（已被 `.gitignore` 忽略）。

### 2. 创建你自己的 profile

```bash
cp profiles/example.json profiles/my.json
```

编辑 `profiles/my.json`，把示例内容替换成你的真实信息：

| 字段 | 说明 |
| --- | --- |
| `key` / `label` / `direction` | 岗位族标识、展示名、求职方向 |
| `cities` | 搜索城市（需在 `src/boss.py` 的 `CITY_CODES` 中） |
| `name` / `headline` / `contact` | 姓名、标题行、联系方式（`contact` 支持 `{direction}` 占位符） |
| `edu` | 教育经历数组：`school/major/degree/period/extra/certs` |
| `photo` | 照片相对路径，例如 `assets/photo.jpg`（可选；文件不存在会跳过照片） |
| `summary` / `skills` | 在线简历的个人优势与专业技能 |
| `projects` | 项目经历数组：`name/role/start/end/desc/achievement/link/locate` |
| `queries` / `include` / `exclude` | 搜索关键词、岗位族包含词与排除词 |
| `greeting_focus` / `phrases` | 话术优先级与技术词→实操短句映射 |
| `typography` | 简历字号 `font_pt` 与行距 `line_height` |

照片放到 `assets/photo.jpg`（或 profile 里 `photo` 指向的路径）。`profiles/*.json` 与 `assets/*` 默认不入库。

### 3. 常用命令

在仓库根目录执行：

```bash
# 渲染简历 PDF 到 reports/resume.pdf（需先完成第 1 步启动浏览器）
python src/render_resume.py profiles/my.json reports/resume.pdf

# 收集岗位到职位池 reports/pool_my.json
python src/run_all.py --family=my --collect

# 从职位池中投递（每轮上限 10 个，自动跳过已投）
python src/run_all.py --family=my --drain --limit=10

# 查看职位池进度
python src/run_all.py --family=my --status

# 小批量搜索并直接投递
python src/run_batch.py --family=my --limit=5 --dry

# 单个岗位预览/投递（传入岗位详情页 URL）
python src/boss.py one "https://www.zhipin.com/job_detail/xxxx.html"

# 调研某类岗位的 JD 技能词命中率
python src/survey_jd.py --family=ai_app --limit=20
```

> `--family=my` 对应读取 `profiles/my.json`，可创建多个 profile 对应不同求职方向。

## 外部招聘合集参考（辅助投递）

`src/recruit_ref.py` 会拉取 GitHub 上社区维护的国内校招/实习合集（Markdown 表格 / JSON / Markdown 岗位文件），统一解析成 `data/recruit/index.json`，按 profile 的岗位族词表筛选，输出可投清单 `reports/recruit_shortlist_<family>.md`。这些是第三方信息（非 Boss 岗位，脚本不会自动投递），投递前以官网为准；克隆内容放在 `data/recruit/`，已被 `.gitignore` 忽略，不会提交到仓库。

默认数据源（可用 `--source` 单独指定）：

- `Campus2027`：`namewyf/Campus2027`，2027 届互联网校招 & 实习信息汇总
- `job-radar`：`Jasmine-Liu-min/job-radar`，27 届招聘信息台（结构化 JSON，更新频繁）
- `Xbotics`：`Xbotics-Embodied-AI-club/Xbotics-Embodied-AI-Job`，具身智能/机器人/嵌入式方向岗位

```bash
# 克隆/更新三个仓库并重建索引
python src/recruit_ref.py --update

# 查看各数据源数量与日期范围
python src/recruit_ref.py --stats

# 按岗位族筛选（默认过滤高级/资深/博士/博后岗位；--junior-only 只看实习/校招/2027 届）
python src/recruit_ref.py --profile my --days 180 --junior-only --limit 30

# 关键词搜索（逗号分隔表示同时命中）
python src/recruit_ref.py --keyword RAG,深圳 --days 365 --limit 20

# 只搜词段/指定来源/关闭级别过滤
python src/recruit_ref.py --keyword 嵌入式 --source job-radar,Xbotics --all-levels

# 只看中小公司：--sme 按公司名排除大厂/知名大企业、研究机构（--all-cities 不限城市）
python src/recruit_ref.py --profile my --sme --all-cities --days 365 --limit 40

# 只看中国境内的外企/合资：--foreign 按公司名匹配常见外企，默认只保留中国大陆岗位，
# 且只过滤不招本科应届生的岗位（高级/主管/经理/博士/硕士起步/经验年限等），其余全保留
python src/recruit_ref.py --foreign --all-cities --days 365 --limit 200
# 外企不限地点（含港澳台/海外）
python src/recruit_ref.py --foreign --all-cities --days 365 --include-overseas

# 其他筛选也可只做“本科应届”过滤：--bachelor-only 不按行业/职能噪声过滤，保留市场/销售/测试等岗位
python src/recruit_ref.py --profile my --bachelor-only --all-cities --days 365 --limit 100
```

> `--profile` 需要 profile 里配置了 `include` / `exclude` 词表（以及可选的 `cities`）；只有简历渲染字段的 profile 请改用 `--keyword`。profile 还可选填 `prefer`（标题命中加分）与 `avoid`（标题命中降权）用于排序；`--sme` 的结果写入 `reports/recruit_shortlist_sme_<family>.md`，`--foreign` 写入 `reports/recruit_shortlist_foreign[_<family>].md`（`--sme` 与 `--foreign` 互斥）。`--foreign` 默认按“中国境内 + 只过滤不招本科应届生的岗位”处理，可用 `--bachelor-only` 对其他筛选套用同一规则，`--all-levels` 关闭级别过滤；`--tech` 仍可用于只看技术/实习/校招标题。

## 运行产物说明

以下内容都是**个人数据**，已在 `.gitignore` 中排除，不会随仓库上传：

- `profiles/my.json` 等真实配置：姓名、学校、联系方式、项目经历
- `assets/photo.jpg` 等照片
- `reports/`：投递记录（`已投记录.json`）、岗位池、生成的简历 PDF/HTML、调研结果、日志与截图
- `_chrome_prof/`：浏览器用户目录，包含 Boss 登录 Cookie（等同于账号凭证）
- `data/`、`*.log`、Python 缓存

## 隐私与安全（上传 GitHub 前必读）

1. **公开仓库里的内容对所有人永久可见。** 无法做到"上传后别人拿不到"，正确的做法是**让个人信息从不进入仓库**：本目录已做脱敏，代码中无真实姓名/学校/路径，仅带虚构的 `profiles/example.json`，真实配置、照片、投递记录、浏览器登录态全部由 `.gitignore` 拦截。
2. **在本目录内初始化仓库，不要在上级工作区根目录执行 `git init`**（上级目录可能包含你的个人笔记或原始项目数据）：

   ```bash
   cd boss-open
   git init
   git add .
   git status --short        # 逐项确认没有 my.json / photo.jpg / reports/ / _chrome_prof/
   ```

   可用以下命令二次确认敏感文件确实被忽略：

   ```bash
   git check-ignore -v profiles/my.json assets/photo.jpg _chrome_prof reports
   ```

3. **隐藏提交邮箱**：`git` 会把作者名和邮箱写进提交记录并公开。建议使用 GitHub 提供的 noreply 邮箱：

   ```bash
   git config user.name "你的GitHub用户名"
   git config user.email "你的GitHubID+用户名@users.noreply.github.com"
   ```

4. **如果真实信息曾经被提交或推送到公开仓库**：仅删除文件或新增一次提交**不能**抹除历史，任何人仍可从历史记录中恢复。必须重写历史（如 `git filter-repo` / BFG）或重建空仓库重新提交，并轮换已暴露的凭证（退出 Boss 登录、修改密码等）。本目录是全新生成、没有历史提交，按上述步骤推送不会带入旧记录。
5. **不要分享或上传 `_chrome_prof/`**：其中的 Cookie 可直接登录你的 Boss 账号，切勿打包发给他人或提交到任何仓库。

## 说明与免责声明

- 本项目仅用于个人求职效率工具与学习交流。请遵守 Boss 直聘用户协议及相关法律法规，合理控制投递频率（脚本内置搜索/投递节流），因使用不当造成的账号风控或损失由使用者自行承担。
- 自动填写在线简历依赖页面选择器（`ka` 属性、类名等），页面改版后可能需要调整 `src/resume_sync.py`、`src/resume_edit.py` 或 `src/boss.py` 中的选择器。
