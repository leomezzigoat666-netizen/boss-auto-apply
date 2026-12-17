import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import { DataTable, type Column } from '../components/DataTable'
import { StatusBadge, statusLabel } from '../components/StatusBadge'
import { TaskProgress } from '../components/TaskProgress'
import type { Job, JobStatus, Task } from '../types'
import { JOB_STATUSES } from '../types'

interface Props { profile: string }

export function Jobs({ profile }: Props) {
  const [rows, setRows] = useState<Job[]>([])
  const [status, setStatus] = useState('')
  const [taskId, setTaskId] = useState<string | null>(null)
  const [pages, setPages] = useState(1)
  const [err, setErr] = useState('')

  const load = useCallback(() => {
    api.listJobs({ profile: profile || undefined, status: status || undefined, limit: 100 })
      .then(setRows).catch((e) => setErr(String(e)))
  }, [profile, status])
  useEffect(() => { load() }, [load])

  const collect = async () => {
    if (!profile) { setErr('请先选择岗位族'); return }
    try {
      const r = await api.collect({ profile, pages })
      setTaskId(r.task_id)
    } catch (e) { setErr(String(e)) }
  }

  const onDone = (_t: Task) => { load() }

  const cols: Column<Job>[] = [
    { key: 'title', title: '岗位' },
    { key: 'company', title: '公司' },
    { key: 'city', title: '城市' },
    { key: 'status', title: '状态', render: (r) => <StatusBadge status={r.status as JobStatus} /> },
    { key: 'result', title: '结果', render: (r) => <span title={r.result}>{r.result?.slice(0, 24)}</span> },
  ]

  return (
    <div className="page">
      <h2>岗位池</h2>
      <div className="toolbar">
        <select value={status} onChange={(e) => setStatus(e.target.value)}>
          <option value="">全部状态</option>
          {JOB_STATUSES.map((s) => <option key={s} value={s}>{statusLabel(s)}</option>)}
        </select>
        <input type="number" min={1} value={pages} onChange={(e) => setPages(Number(e.target.value))} title="搜索页数" />
        <button className="btn btn-primary" onClick={collect}>收集岗位</button>
        <button className="btn" onClick={load}>刷新</button>
      </div>
      {err && <div className="error-text">{err}</div>}
      <TaskProgress taskId={taskId} onDone={onDone} />
      <DataTable columns={cols} rows={rows} rowKey={(r) => r.id} empty="岗位池为空，先收集岗位" />
    </div>
  )
}
