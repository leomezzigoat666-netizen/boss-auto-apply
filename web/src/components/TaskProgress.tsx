import { useEffect, useState } from 'react'
import { pollTask } from '../api/client'
import type { Task } from '../types'
import { StatusBadge } from './StatusBadge'

interface Props {
  taskId: string | null
  onDone?: (task: Task) => void
}

// 统一任务进度轮询组件：各页复用，避免重复实现轮询逻辑。
export function TaskProgress({ taskId, onDone }: Props) {
  const [task, setTask] = useState<Task | null>(null)
  const [error, setError] = useState('')

  useEffect(() => {
    if (!taskId) return
    let alive = true
    setError('')
    pollTask(taskId, (t) => { if (alive) setTask(t) })
      .then((t) => { if (alive) onDone?.(t) })
      .catch((e) => { if (alive) setError(String(e)) })
    return () => { alive = false }
  }, [taskId])

  if (!taskId) return null
  if (error) return <div className="task-progress error">{error}</div>
  if (!task) return <div className="task-progress">任务已提交，等待状态…</div>
  const pct = task.total > 0 ? Math.round((task.progress / task.total) * 100) : task.progress
  return (
    <div className="task-progress">
      <span>任务 {task.id} </span>
      <StatusBadge status={task.status} />
      <div className="progress-bar"><div className="progress-fill" style={{ width: `${Math.min(100, pct)}%` }} /></div>
      {task.error && <div className="error-text">{task.error}</div>}
    </div>
  )
}
