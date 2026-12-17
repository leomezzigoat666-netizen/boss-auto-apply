import { useEffect, useState } from 'react'
import { api } from '../api/client'
import { DataTable, type Column } from '../components/DataTable'
import { TaskProgress } from '../components/TaskProgress'
import type { SkillStat, SurveyOut, Task } from '../types'

interface Props { profile: string }

export function Survey({ profile }: Props) {
  const [rows, setRows] = useState<SurveyOut[]>([])
  const [selected, setSelected] = useState<SurveyOut | null>(null)
  const [taskId, setTaskId] = useState<string | null>(null)
  const [limit, setLimit] = useState(25)
  const [err, setErr] = useState('')

  const load = () => {
    api.listSurveys(profile || undefined).then(setRows).catch((e) => setErr(String(e)))
  }
  useEffect(() => { load() }, [profile])

  const run = async () => {
    try {
      const r = await api.runSurvey({ profile, limit })
      setTaskId(r.task_id)
    } catch (e) { setErr(String(e)) }
  }

  const onDone = async (t: Task) => {
    load()
    const rid = (t.result as { research_id?: number })?.research_id
    if (rid) { try { setSelected(await api.getSurvey(rid)) } catch { /* ignore */ } }
  }

  const cols: Column<SurveyOut>[] = [
    { key: 'family', title: '岗位族' },
    { key: 'sample_size', title: '样本数' },
    { key: 'sampled_at', title: '采样时间' },
    { key: 'actions', title: '操作', render: (r) => (
      <button className="btn btn-sm" onClick={() => setSelected(r)}>查看命中率</button>
    ) },
  ]
  const statCols: Column<SkillStat>[] = [
    { key: 'skill', title: '技能' },
    { key: 'count', title: '命中数' },
    { key: 'rate', title: '占比', render: (r) => `${(r.rate * 100).toFixed(0)}%` },
    { key: 'bar', title: '分布', render: (r) => (
      <div className="mini-bar"><div style={{ width: `${Math.min(100, r.rate * 100)}%` }} /></div>
    ) },
  ]

  return (
    <div className="page">
      <h2>JD 调研</h2>
      <div className="toolbar">
        <label>样本数 <input type="number" min={1} value={limit} onChange={(e) => setLimit(Number(e.target.value))} /></label>
        <button className="btn btn-primary" onClick={run}>触发调研</button>
      </div>
      {err && <div className="error-text">{err}</div>}
      <TaskProgress taskId={taskId} onDone={onDone} />
      <DataTable columns={cols} rows={rows} rowKey={(r) => r.id} empty="暂无调研结果" />
      {selected && (
        <div className="panel">
          <h3>技能命中率 · {selected.family}（样本 {selected.sample_size}）</h3>
          <DataTable columns={statCols} rows={selected.stats} rowKey={(r) => r.skill} empty="无命中数据" />
        </div>
      )}
    </div>
  )
}
