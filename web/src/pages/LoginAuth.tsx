import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import { ConfirmDialog } from '../components/ConfirmDialog'
import type { BrowserStatus } from '../types'

const STATE_LABEL: Record<string, string> = {
  logged_in: '已登录',
  not_logged_in: '未登录',
  unknown: '未知（请在已打开窗口中确认）',
  no_boss_page: '尚未打开 Boss 页面',
  no_browser: '调试浏览器未启动',
}

const STATE_BADGE: Record<string, string> = {
  logged_in: 'badge badge-done',
  not_logged_in: 'badge badge-failed',
  unknown: 'badge badge-pending',
  no_boss_page: 'badge badge-pending',
  no_browser: 'badge badge-pending',
}

// 登录授权页：在本地工作台内启动带 9222 调试端口的浏览器并完成 Boss 登录授权。
// 仅展示调试端口与页面状态；登录态 Cookie 只保存在本机独立浏览器 profile，不经过 API。
export function LoginAuth() {
  const [status, setStatus] = useState<BrowserStatus | null>(null)
  const [confirmOpen, setConfirmOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')
  const [msg, setMsg] = useState('')

  const refresh = useCallback(async () => {
    try {
      setStatus(await api.browserStatus())
      setErr('')
    } catch (e) { setErr(String(e)) }
  }, [])

  useEffect(() => {
    refresh()
    const timer = window.setInterval(refresh, 3000)
    return () => window.clearInterval(timer)
  }, [refresh])

  const launch = async () => {
    setConfirmOpen(false)
    setBusy(true)
    setErr('')
    setMsg('')
    try {
      const r = await api.browserLaunch()
      setMsg(r.already_running
        ? '已复用本机正在运行的调试浏览器'
        : `已启动 ${r.browser || '浏览器'}，请在打开的窗口内完成 Boss 登录`)
      await refresh()
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(false)
    }
  }

  const confirmLogin = async () => {
    setErr('')
    setMsg('')
    try {
      await api.confirmBrowserLogin()
      setMsg('已记录登录完成确认（仅保存时间戳，不保存任何账号凭据）')
      await refresh()
    } catch (e) { setErr(String(e)) }
  }

  const state = status?.login_state || 'no_browser'

  return (
    <div className="page">
      <h2>登录授权</h2>
      <div className="warning">
        登录态仅保存在本机数据目录的独立浏览器 profile（_chrome_prof）中，不经过 API、不入库、不上传。
      </div>
      <div className="panel">
        <div className="cards">
          <div className="stat-card">
            <div className="stat-num" style={{ fontSize: 20 }}>
              {status?.cdp_ready ? '已就绪' : '未启动'}
            </div>
            <div className="stat-label">调试端口 9222</div>
          </div>
          <div className="stat-card">
            <div className="stat-num" style={{ fontSize: 20 }}>{status?.browser || '—'}</div>
            <div className="stat-label">浏览器</div>
          </div>
          <div className="stat-card">
            <div className="stat-num" style={{ fontSize: 20 }}>
              <span className={STATE_BADGE[state] || 'badge badge-pending'}>
                {STATE_LABEL[state] || state}
              </span>
            </div>
            <div className="stat-label">Boss 登录状态</div>
          </div>
        </div>
        <div className="hint">授权确认时间：{status?.confirmed_at || '尚未确认'}</div>
      </div>
      <div className="toolbar">
        <button className="btn btn-primary" disabled={busy} onClick={() => setConfirmOpen(true)}>
          {busy ? '启动中…' : '启动浏览器并登录 Boss'}
        </button>
        <button className="btn" onClick={refresh}>刷新状态</button>
        <button className="btn" onClick={confirmLogin}>我已完成登录</button>
      </div>
      {msg && <div className="hint">{msg}</div>}
      {err && <div className="error-text">{err}</div>}
      <div className="panel">
        <h3>使用步骤</h3>
        <ol className="hint" style={{ lineHeight: 1.9, paddingLeft: 20 }}>
          <li>点击「启动浏览器并登录 Boss」，应用会启动本机 Chrome/Edge（独立数据目录）并打开 Boss 首页。</li>
          <li>在弹出的浏览器窗口中扫码或使用账号登录 Boss 直聘。</li>
          <li>登录完成后回到本页查看状态；若显示「未知」可点击「刷新状态」或「我已完成登录」。</li>
          <li>关闭浏览器不会清除登录态；下次使用将自动复用。</li>
        </ol>
      </div>
      <ConfirmDialog open={confirmOpen}
        title="授权启动调试浏览器"
        message="将启动本机 Chrome/Edge 并在本机数据目录保存 Boss 登录态（_chrome_prof）。该登录态不会上传、不入库。确认继续？"
        confirmText="授权并启动"
        onCancel={() => setConfirmOpen(false)}
        onConfirm={launch} />
    </div>
  )
}
