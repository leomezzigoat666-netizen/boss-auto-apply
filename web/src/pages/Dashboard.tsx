import { useEffect, useState } from 'react'
import { api } from '../api/client'
import type { Health, JobStats } from '../types'

interface Props { profile: string }

export function Dashboard({ profile }: Props) {
  const [health, setHealth] = useState<Health | null>(null)
  const [stats, setStats] = useState<JobStats | null>(null)
  const [err, setErr] = useState('')

  useEffect(() => {
    api.health().then(setHealth).catch((e) => setErr(String(e)))
    api.jobStats(profile || undefined).then(setStats).catch(() => {})
  }, [profile])

  const sendRate = stats && stats.pending + stats.done + stats.failed + stats.dropped > 0
    ? Math.round((stats.done / (stats.pending + stats.done + stats.failed + stats.dropped)) * 100)
    : 0

  return (
    <div className="page">
      <h2>概览看板</h2>
      {err && <div className="error-text">后端未连接：{err}</div>}
      <div className="cards">
        <div className="stat-card"><div className="stat-num">{stats?.pending ?? '—'}</div><div className="stat-label">待投递</div></div>
        <div className="stat-card"><div className="stat-num">{stats?.done ?? '—'}</div><div className="stat-label">已送达</div></div>
        <div className="stat-card"><div className="stat-num">{stats?.failed ?? '—'}</div><div className="stat-label">失败</div></div>
        <div className="stat-card"><div className="stat-num">{stats ? `${sendRate}%` : '—'}</div><div className="stat-label">送达占比</div></div>
      </div>
      <div className="panel">
        <p>服务状态：<strong>{health ? (health.status === 'ok' ? '正常' : '异常') : '未知'}</strong>　版本：{health?.version ?? '—'}</p>
        <p className="hint">当前岗位族：<strong>{profile || '未选择'}</strong>。数据仅存本机，登录态仅保存在本机浏览器目录。</p>
      </div>
    </div>
  )
}
