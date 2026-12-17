import { useState } from 'react'
import { api } from '../api/client'
import { ConfirmDialog } from '../components/ConfirmDialog'
import { TaskProgress } from '../components/TaskProgress'
import type { Task } from '../types'

interface Props { profile: string }

export function ApplyControl({ profile }: Props) {
  const [limit, setLimit] = useState(12)
  const [dry, setDry] = useState(true)         // 默认 dry（红线）
  const [confirmOpen, setConfirmOpen] = useState(false)
  const [taskId, setTaskId] = useState<string | null>(null)
  const [result, setResult] = useState<Task | null>(null)
  const [err, setErr] = useState('')

  const submit = async (confirm: boolean) => {
    if (!profile) { setErr('请先选择岗位族'); return }
    try {
      const r = await api.apply({ profile, limit, dry, confirm })
      setTaskId(r.task_id)
      setConfirmOpen(false)
    } catch (e) { setErr(String(e)) }
  }

  const onTrigger = () => {
    if (dry) submit(false)           // dry-run 直接执行
    else setConfirmOpen(true)        // 真实投递二次确认
  }

  return (
    <div className="page">
      <h2>投递控制</h2>
      <div className="toolbar">
        <label>上限 <input type="number" min={1} value={limit} onChange={(e) => setLimit(Number(e.target.value))} /></label>
        <label className="checkbox">
          <input type="checkbox" checked={dry} onChange={(e) => setDry(e.target.checked)} />
          dry-run（预览，不操作真机）
        </label>
        <button className={`btn ${dry ? 'btn-primary' : 'btn-danger'}`} onClick={onTrigger}>
          {dry ? '预览投递' : '真实投递'}
        </button>
      </div>
      {!dry && <div className="warning">⚠️ 真实投递将操作真机账号；连续失败 ≥4 次自动中止。</div>}
      {err && <div className="error-text">{err}</div>}
      <TaskProgress taskId={taskId} onDone={setResult} />
      {result && <pre className="result-box">{JSON.stringify(result.result, null, 2)}</pre>}
      <ConfirmDialog open={confirmOpen} danger
        title="真实投递二次确认"
        message={`即将对岗位族「${profile}」真实投递最多 ${limit} 个岗位，将操作真机账号。确认继续？`}
        confirmText="确认真实投递"
        onCancel={() => setConfirmOpen(false)}
        onConfirm={() => submit(true)} />
    </div>
  )
}
