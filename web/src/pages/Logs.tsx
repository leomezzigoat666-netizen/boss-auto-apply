import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import { StatusBadge } from '../components/StatusBadge'
import { DataTable, type Column } from '../components/DataTable'
import type { LogEntry, Task } from '../types'

const TASK_TYPE_LABEL: Record<string, string> = {
  collect: '收集岗位',
  drain: '投递',
  survey: '岗位调研',
  resume_sync: '在线简历同步',
  projects_sync: '项目编辑同步',
}

export function Logs() {
  const [tasks, setTasks] = useState<Task[]>([])
  const [taskId, setTaskId] = useState('')
  const [logs, setLogs] = useState<LogEntry[]>([])
  const [err, setErr] = useState('')

  const loadTasks = useCallback(() => {
    api.listTasks(100).then(setTasks).catch((e) => setErr(String(e)))
  }, [])
  useEffect(() => { loadTasks() }, [loadTasks])

  const loadLogs = async (id: string) => {
    setTaskId(id)
    if (!id) { setLogs([]); return }
    try { setLogs(await api.logs(id)) } catch (e) { setErr(String(e)) }
  }

  const cols: Column<Task>[] = [
    { key: 'id', title: '任务编号' },
    { key: 'type', title: '类型', render: (r) => TASK_TYPE_LABEL[r.type] || r.type },
    { key: 'status', title: '状态', render: (r) => <StatusBadge status={r.status} /> },
    { key: 'progress', title: '进度', render: (r) => `${r.progress}/${r.total || '?'}` },
    { key: 'actions', title: '操作', render: (r) => (
      <button className="btn btn-sm" onClick={() => loadLogs(r.id)}>查看日志</button>
    ) },
  ]

  return (
    <div className="page">
      <h2>任务与日志</h2>
      <button className="btn" onClick={loadTasks}>刷新任务</button>
      {err && <div className="error-text">{err}</div>}
      <DataTable columns={cols} rows={tasks} rowKey={(r) => r.id} empty="暂无任务" />
      {taskId && (
        <div className="panel">
          <h3>日志 · {taskId}</h3>
          <pre className="log-box">{logs.map((l) => l.line).join('\n') || '暂无日志'}</pre>
        </div>
      )}
    </div>
  )
}
