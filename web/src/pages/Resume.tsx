import { useState } from 'react'
import { BASE, api } from '../api/client'
import { ConfirmDialog } from '../components/ConfirmDialog'
import { TaskProgress } from '../components/TaskProgress'

interface Props { profile: string }

interface DesktopIpc { postMessage: (message: string) => void }

/// 桌面端（wry IPC）直接打开本地 PDF；浏览器模式无 window.ipc 时返回 false 走下载回退。
function openResumeInDesktop(profile: string): boolean {
  const ipc = (window as unknown as { ipc?: DesktopIpc }).ipc
  if (!ipc || typeof ipc.postMessage !== 'function') return false
  ipc.postMessage(`open_resume_file:${profile}`)
  return true
}

export function Resume({ profile }: Props) {
  const [render, setRender] = useState<{ pdf_url: string; bytes: number } | null>(null)
  const [syncOpen, setSyncOpen] = useState<'profile' | 'projects' | null>(null)
  const [taskId, setTaskId] = useState<string | null>(null)
  const [err, setErr] = useState('')

  const doRender = async () => {
    if (!profile) { setErr('请先选择岗位族'); return }
    try { setRender(await api.renderResume(profile)) } catch (e) { setErr(String(e)) }
  }

  const doSync = async () => {
    if (!syncOpen) return
    try {
      const r = syncOpen === 'profile'
        ? await api.syncResume(profile, true)
        : await api.syncProjects(profile, true)
      setTaskId(r.task_id)
      setSyncOpen(null)
    } catch (e) { setErr(String(e)) }
  }

  return (
    <div className="page">
      <h2>简历管理</h2>
      <div className="toolbar">
        <button className="btn btn-primary" onClick={doRender}>生成简历</button>
        <button className="btn" onClick={async () => {
          try { const p = await api.previewResume(profile); if (p.preview_url) window.open(BASE + p.preview_url.replace('/api', '')) }
          catch (e) { setErr(String(e)) }
        }}>预览</button>
        <button className="btn btn-danger" onClick={() => setSyncOpen('profile')}>在线同步</button>
        <button className="btn btn-danger" onClick={() => setSyncOpen('projects')}>项目编辑同步</button>
      </div>
      {err && <div className="error-text">{err}</div>}
      {render && <div className="panel">
        <p>简历已生成（{render.bytes} 字节）：
          <a href={`${BASE}/resume/file/${encodeURIComponent(profile)}`} target="_blank" rel="noreferrer"
            onClick={(e) => { if (openResumeInDesktop(profile)) e.preventDefault() }}>打开简历文件</a>
        </p>
      </div>}
      <TaskProgress taskId={taskId} />
      <ConfirmDialog open={syncOpen !== null} danger title="危险操作二次确认"
        message={`即将在线同步岗位族「${profile}」的${syncOpen === 'projects' ? '项目编辑' : '个人优势/技能/项目'}到 Boss 在线简历，将修改真实账号数据。确认继续？`}
        confirmText="确认同步"
        onCancel={() => setSyncOpen(null)} onConfirm={doSync} />
    </div>
  )
}
