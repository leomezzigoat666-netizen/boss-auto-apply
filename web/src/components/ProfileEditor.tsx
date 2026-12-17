import { useState } from 'react'
import { api } from '../api/client'

const CITIES = ['深圳', '广州', '东莞', '珠海', '惠州']

interface EduRow {
  school: string; major: string; degree: string; period: string; extra: string; certs: string
}
interface ProjectRow {
  name: string; role: string; locate: string; link: string
  start: string; end: string; desc: string; achievement: string
}
interface PhraseRow { word: string; phrase: string }
interface StyleRow { project_desc: string; project_bullets: string; tone: string }

interface FormState {
  key: string
  label: string
  direction: string
  queries: string
  cities: string[]
  include: string
  exclude: string
  focus: string
  phrases: PhraseRow[]
  name: string
  photo: string
  headline: string
  contact: string
  edu: EduRow[]
  summary: string
  skills: string
  projects: ProjectRow[]
  style: StyleRow
  fontPt: string
  lineHeight: string
}

interface Props {
  mode: 'create' | 'edit'
  initial: Record<string, unknown>
  onCancel: () => void
  onSaved: () => void
}

const EMPTY_EDU: EduRow = { school: '', major: '', degree: '', period: '', extra: '', certs: '' }
const EMPTY_PROJECT: ProjectRow = {
  name: '', role: '', locate: '', link: '', start: '', end: '', desc: '', achievement: '',
}

function text(v: unknown): string {
  if (typeof v === 'string') return v
  if (typeof v === 'number') return String(v)
  return ''
}

function strList(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []
}

function joinText(list: string[]): string { return list.join('\n') }

function splitText(raw: string): string[] {
  return raw.split(/[\n,，;；]/).map((s) => s.trim()).filter(Boolean)
}

function asObject(v: unknown): Record<string, unknown> {
  return (v && typeof v === 'object' && !Array.isArray(v)) ? v as Record<string, unknown> : {}
}

function buildState(d: Record<string, unknown>): FormState {
  const phrasesObj = asObject(d.phrases)
  const styleObj = asObject(d.style)
  const typo = asObject(d.typography)
  const edu: EduRow[] = Array.isArray(d.edu)
    ? d.edu.map((x) => {
      const o = asObject(x)
      return {
        school: text(o.school), major: text(o.major), degree: text(o.degree),
        period: text(o.period), extra: text(o.extra), certs: text(o.certs),
      }
    })
    : []
  const projects: ProjectRow[] = Array.isArray(d.projects)
    ? d.projects.map((x) => {
      const o = asObject(x)
      return {
        name: text(o.name), role: text(o.role), locate: text(o.locate), link: text(o.link),
        start: text(o.start), end: text(o.end), desc: text(o.desc), achievement: text(o.achievement),
      }
    })
    : []
  const cityList = strList(d.cities)
  return {
    key: text(d.key),
    label: text(d.label),
    direction: text(d.direction),
    queries: joinText(strList(d.queries)),
    cities: cityList.length ? cityList : ['深圳'],
    include: joinText(strList(d.include)),
    exclude: joinText(strList(d.exclude)),
    focus: joinText(strList(d.greeting_focus)),
    phrases: Object.entries(phrasesObj).map(([word, phrase]) => ({ word, phrase: text(phrase) })),
    name: text(d.name),
    photo: text(d.photo),
    headline: text(d.headline),
    contact: text(d.contact),
    edu,
    summary: text(d.summary),
    skills: text(d.skills),
    projects,
    style: {
      project_desc: text(styleObj.project_desc),
      project_bullets: text(styleObj.project_bullets),
      tone: text(styleObj.tone),
    },
    fontPt: text(typo.font_pt) || '10pt',
    lineHeight: text(typo.line_height) || '1.65',
  }
}

function buildPayload(s: FormState) {
  const phrases: Record<string, string> = {}
  for (const p of s.phrases) {
    const w = p.word.trim()
    if (w) phrases[w] = p.phrase.trim()
  }
  const lh = s.lineHeight.trim() === '' ? 1.65 : Number(s.lineHeight)
  return {
    key: s.key.trim(),
    label: s.label.trim(),
    direction: s.direction.trim(),
    queries: splitText(s.queries),
    cities: s.cities,
    include: splitText(s.include),
    exclude: splitText(s.exclude),
    greeting_focus: splitText(s.focus),
    phrases,
    name: s.name.trim(),
    photo: s.photo.trim(),
    headline: s.headline.trim(),
    contact: s.contact.trim(),
    edu: s.edu
      .map((e) => ({
        school: e.school.trim(), major: e.major.trim(), degree: e.degree.trim(),
        period: e.period.trim(), extra: e.extra.trim(), certs: e.certs.trim(),
      }))
      .filter((e) => Object.values(e).some(Boolean)),
    summary: s.summary.trim(),
    skills: s.skills,
    projects: s.projects
      .map((p) => ({
        name: p.name.trim(), role: p.role.trim(), locate: p.locate.trim(), link: p.link.trim(),
        start: p.start.trim(), end: p.end.trim(), desc: p.desc.trim(), achievement: p.achievement.trim(),
      }))
      .filter((p) => Object.values(p).some(Boolean)),
    style: {
      project_desc: s.style.project_desc,
      project_bullets: s.style.project_bullets,
      tone: s.style.tone,
    },
    typography: {
      font_pt: s.fontPt.trim() || '10pt',
      line_height: Number.isFinite(lh) && s.lineHeight.trim() !== '' ? lh : 1.65,
    },
  }
}

export function ProfileEditor({ mode, initial, onCancel, onSaved }: Props) {
  const [st, setSt] = useState<FormState>(() => buildState(initial))
  const [err, setErr] = useState('')
  const [saving, setSaving] = useState(false)

  const patch = (p: Partial<FormState>) => setSt((s) => ({ ...s, ...p }))
  const setEdu = (i: number, p: Partial<EduRow>) =>
    setSt((s) => ({ ...s, edu: s.edu.map((r, j) => (j === i ? { ...r, ...p } : r)) }))
  const setProject = (i: number, p: Partial<ProjectRow>) =>
    setSt((s) => ({ ...s, projects: s.projects.map((r, j) => (j === i ? { ...r, ...p } : r)) }))
  const setPhrase = (i: number, p: Partial<PhraseRow>) =>
    setSt((s) => ({ ...s, phrases: s.phrases.map((r, j) => (j === i ? { ...r, ...p } : r)) }))
  const toggleCity = (city: string) =>
    setSt((s) => ({
      ...s,
      cities: s.cities.includes(city) ? s.cities.filter((c) => c !== city) : [...s.cities, city],
    }))

  const save = async () => {
    setErr('')
    const key = st.key.trim()
    if (!key) { setErr('请填写标识'); return }
    if (splitText(st.queries).length === 0) { setErr('请至少填写一个搜索关键词'); return }
    if (st.cities.length === 0) { setErr('请至少选择一个城市'); return }
    setSaving(true)
    try {
      const payload = buildPayload(st)
      if (mode === 'edit') await api.updateProfile(key, payload)
      else await api.createProfile(payload)
      onSaved()
    } catch (e) {
      setErr(String(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="modal-mask" role="dialog" aria-modal="true">
      <div className="modal modal-wide">
        <h3>{mode === 'create' ? '新建岗位族' : '编辑岗位族'}</h3>
        {err && <div className="error-text">{err}</div>}
        <div className="profile-form">
          <fieldset className="form-section">
            <legend>基本设置</legend>
            <div className="form-row2">
              <label className="form-field">
                <span>标识（字母、数字、下划线，创建后不可修改）</span>
                <input value={st.key} disabled={mode === 'edit'}
                  onChange={(e) => patch({ key: e.target.value })} placeholder="例如 my" />
              </label>
              <label className="form-field">
                <span>名称</span>
                <input value={st.label} onChange={(e) => patch({ label: e.target.value })}
                  placeholder="例如 AI 应用实习" />
              </label>
            </div>
            <label className="form-field">
              <span>求职方向</span>
              <input value={st.direction} onChange={(e) => patch({ direction: e.target.value })}
                placeholder="例如 AI 应用开发（实习）" />
            </label>
            <div className="form-row2">
              <label className="form-field">
                <span>搜索关键词（每行一个，必填）</span>
                <textarea rows={4} value={st.queries}
                  onChange={(e) => patch({ queries: e.target.value })}
                  placeholder={'AI应用开发实习\nPython实习'} />
              </label>
              <div className="form-field">
                <span>搜索城市（可多选）</span>
                <div className="city-checks">
                  {CITIES.map((city) => (
                    <label key={city} className="checkbox">
                      <input type="checkbox" checked={st.cities.includes(city)}
                        onChange={() => toggleCity(city)} />
                      {city}
                    </label>
                  ))}
                </div>
              </div>
            </div>
          </fieldset>

          <fieldset className="form-section">
            <legend>筛选与话术</legend>
            <div className="form-row2">
              <label className="form-field">
                <span>标题包含词（每行或逗号分隔）</span>
                <textarea rows={3} value={st.include}
                  onChange={(e) => patch({ include: e.target.value })} />
              </label>
              <label className="form-field">
                <span>标题排除词（每行或逗号分隔）</span>
                <textarea rows={3} value={st.exclude}
                  onChange={(e) => patch({ exclude: e.target.value })} />
              </label>
            </div>
            <label className="form-field">
              <span>话术关注词（每行或逗号分隔）</span>
              <textarea rows={2} value={st.focus} onChange={(e) => patch({ focus: e.target.value })} />
            </label>
            <div className="form-field">
              <span>话术短句（关键词 → 命中该词时使用的短句）</span>
              {st.phrases.map((p, i) => (
                <div className="row-line" key={i}>
                  <input value={p.word} onChange={(e) => setPhrase(i, { word: e.target.value })}
                    placeholder="关键词，例如 python" />
                  <input value={p.phrase} onChange={(e) => setPhrase(i, { phrase: e.target.value })}
                    placeholder="短句，例如 能用 Python 编写脚本" />
                  <button type="button" className="btn btn-sm"
                    onClick={() => patch({ phrases: st.phrases.filter((_, j) => j !== i) })}>删除</button>
                </div>
              ))}
              <div>
                <button type="button" className="btn btn-sm"
                  onClick={() => patch({ phrases: [...st.phrases, { word: '', phrase: '' }] })}>
                  添加话术短句
                </button>
              </div>
            </div>
          </fieldset>

          <fieldset className="form-section">
            <legend>简历 · 基本信息</legend>
            <div className="form-row2">
              <label className="form-field">
                <span>姓名</span>
                <input value={st.name} onChange={(e) => patch({ name: e.target.value })} />
              </label>
              <label className="form-field">
                <span>照片路径（可选）</span>
                <input value={st.photo} onChange={(e) => patch({ photo: e.target.value })}
                  placeholder="例如 assets/photo.jpg" />
              </label>
            </div>
            <label className="form-field">
              <span>标题行（简历标题下的一句话）</span>
              <input value={st.headline} onChange={(e) => patch({ headline: e.target.value })} />
            </label>
            <label className="form-field">
              <span>{'联系方式（可使用 {direction} 占位符）'}</span>
              <input value={st.contact} onChange={(e) => patch({ contact: e.target.value })}
                placeholder="例如 深圳 · 每周 5 天到岗 · 求职方向：{direction}" />
            </label>
          </fieldset>

          <fieldset className="form-section">
            <legend>教育经历</legend>
            {st.edu.map((row, i) => (
              <div className="item-box" key={i}>
                <div className="form-row2">
                  <label className="form-field"><span>学校</span>
                    <input value={row.school} onChange={(e) => setEdu(i, { school: e.target.value })} />
                  </label>
                  <label className="form-field"><span>专业</span>
                    <input value={row.major} onChange={(e) => setEdu(i, { major: e.target.value })} />
                  </label>
                </div>
                <div className="form-row2">
                  <label className="form-field"><span>学历</span>
                    <input value={row.degree} onChange={(e) => setEdu(i, { degree: e.target.value })}
                      placeholder="例如 本科" />
                  </label>
                  <label className="form-field"><span>时间</span>
                    <input value={row.period} onChange={(e) => setEdu(i, { period: e.target.value })}
                      placeholder="例如 2023.09 - 2027.06" />
                  </label>
                </div>
                <label className="form-field"><span>主修课程 / 补充</span>
                  <input value={row.extra} onChange={(e) => setEdu(i, { extra: e.target.value })} />
                </label>
                <label className="form-field"><span>证书</span>
                  <input value={row.certs} onChange={(e) => setEdu(i, { certs: e.target.value })} />
                </label>
                <button type="button" className="btn btn-sm"
                  onClick={() => patch({ edu: st.edu.filter((_, j) => j !== i) })}>删除该段</button>
              </div>
            ))}
            {st.edu.length === 0 && <div className="hint">暂无教育经历，可点击下方按钮添加。</div>}
            <div>
              <button type="button" className="btn btn-sm"
                onClick={() => patch({ edu: [...st.edu, { ...EMPTY_EDU }] })}>添加教育经历</button>
            </div>
          </fieldset>

          <fieldset className="form-section">
            <legend>个人优势与技能</legend>
            <label className="form-field">
              <span>个人优势</span>
              <textarea rows={4} value={st.summary}
                onChange={(e) => patch({ summary: e.target.value })} />
            </label>
            <label className="form-field">
              <span>技能（每行一条）</span>
              <textarea rows={4} value={st.skills}
                onChange={(e) => patch({ skills: e.target.value })} />
            </label>
          </fieldset>

          <fieldset className="form-section">
            <legend>项目经历</legend>
            {st.projects.map((p, i) => (
              <div className="item-box" key={i}>
                <div className="form-row2">
                  <label className="form-field"><span>项目名称</span>
                    <input value={p.name} onChange={(e) => setProject(i, { name: e.target.value })} />
                  </label>
                  <label className="form-field"><span>担任角色</span>
                    <input value={p.role} onChange={(e) => setProject(i, { role: e.target.value })} />
                  </label>
                </div>
                <div className="form-row2">
                  <label className="form-field"><span>地点</span>
                    <input value={p.locate} onChange={(e) => setProject(i, { locate: e.target.value })} />
                  </label>
                  <label className="form-field"><span>链接</span>
                    <input value={p.link} onChange={(e) => setProject(i, { link: e.target.value })} />
                  </label>
                </div>
                <div className="form-row2">
                  <label className="form-field"><span>开始时间</span>
                    <input value={p.start} onChange={(e) => setProject(i, { start: e.target.value })}
                      placeholder="例如 2026-03" />
                  </label>
                  <label className="form-field"><span>结束时间</span>
                    <input value={p.end} onChange={(e) => setProject(i, { end: e.target.value })}
                      placeholder="例如 2026-05" />
                  </label>
                </div>
                <label className="form-field"><span>项目描述</span>
                  <textarea rows={3} value={p.desc}
                    onChange={(e) => setProject(i, { desc: e.target.value })} />
                </label>
                <label className="form-field"><span>项目成果（每行一条）</span>
                  <textarea rows={4} value={p.achievement}
                    onChange={(e) => setProject(i, { achievement: e.target.value })} />
                </label>
                <button type="button" className="btn btn-sm"
                  onClick={() => patch({ projects: st.projects.filter((_, j) => j !== i) })}>
                  删除该项目
                </button>
              </div>
            ))}
            {st.projects.length === 0 && <div className="hint">暂无项目经历，可点击下方按钮添加。</div>}
            <div>
              <button type="button" className="btn btn-sm"
                onClick={() => patch({ projects: [...st.projects, { ...EMPTY_PROJECT }] })}>
                添加项目经历
              </button>
            </div>
          </fieldset>

          <details className="form-section">
            <summary>排版与写作风格（可选）</summary>
            <label className="form-field">
              <span>项目描述写法要求</span>
              <textarea rows={2} value={st.style.project_desc}
                onChange={(e) => patch({ style: { ...st.style, project_desc: e.target.value } })} />
            </label>
            <label className="form-field">
              <span>项目成果写法要求</span>
              <textarea rows={2} value={st.style.project_bullets}
                onChange={(e) => patch({ style: { ...st.style, project_bullets: e.target.value } })} />
            </label>
            <label className="form-field">
              <span>整体语气要求</span>
              <textarea rows={2} value={st.style.tone}
                onChange={(e) => patch({ style: { ...st.style, tone: e.target.value } })} />
            </label>
            <div className="form-row2">
              <label className="form-field">
                <span>简历字号</span>
                <input value={st.fontPt} onChange={(e) => patch({ fontPt: e.target.value })}
                  placeholder="例如 10pt" />
              </label>
              <label className="form-field">
                <span>行高</span>
                <input value={st.lineHeight} onChange={(e) => patch({ lineHeight: e.target.value })}
                  placeholder="例如 1.65" />
              </label>
            </div>
          </details>
        </div>
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onCancel}>取消</button>
          <button type="button" className="btn btn-primary" disabled={saving} onClick={save}>
            {saving ? '保存中…' : '保存'}
          </button>
        </div>
      </div>
    </div>
  )
}
