import { useCallback, useEffect, useState } from 'react'
import { api } from './api/client'
import type { ProfileSummary } from './types'
import { Dashboard } from './pages/Dashboard'
import { Profiles } from './pages/Profiles'
import { Jobs } from './pages/Jobs'
import { ApplyControl } from './pages/ApplyControl'
import { Logs } from './pages/Logs'
import { Resume } from './pages/Resume'
import { Survey } from './pages/Survey'
import './styles/app.css'

type PageKey = 'dashboard' | 'profiles' | 'jobs' | 'apply' | 'logs' | 'resume' | 'survey'

const NAV: { key: PageKey; label: string }[] = [
  { key: 'dashboard', label: '概览' },
  { key: 'profiles', label: 'Profile' },
  { key: 'jobs', label: '岗位池' },
  { key: 'apply', label: '投递控制' },
  { key: 'logs', label: '任务日志' },
  { key: 'resume', label: '简历' },
  { key: 'survey', label: 'JD 调研' },
]

export default function App() {
  const [page, setPage] = useState<PageKey>('dashboard')
  const [profile, setProfile] = useState('')
  const [profiles, setProfiles] = useState<ProfileSummary[]>([])

  const loadProfiles = useCallback(() => {
    api.listProfiles().then((rows) => {
      setProfiles(rows)
      setProfile((p) => p || (rows.find((r) => r.is_current)?.key || rows[0]?.key || ''))
    }).catch(() => {})
  }, [])
  useEffect(() => { loadProfiles() }, [loadProfiles])

  const onActivate = (key: string) => {
    api.activateProfile(key).then(() => { setProfile(key); loadProfiles() }).catch(() => {})
  }

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">Boss 自动投递工作站</div>
        <nav className="nav">
          {NAV.map((n) => (
            <button key={n.key}
              className={`nav-btn ${page === n.key ? 'active' : ''}`}
              onClick={() => setPage(n.key)}>{n.label}</button>
          ))}
        </nav>
        <label className="profile-select">
          岗位族
          <select value={profile} onChange={(e) => setProfile(e.target.value)}>
            <option value="">未选择</option>
            {profiles.map((p) => <option key={p.key} value={p.key}>{p.label || p.key}</option>)}
          </select>
        </label>
      </header>
      <main className="content">
        {page === 'dashboard' && <Dashboard profile={profile} />}
        {page === 'profiles' && <Profiles onActivate={onActivate} />}
        {page === 'jobs' && <Jobs profile={profile} />}
        {page === 'apply' && <ApplyControl profile={profile} />}
        {page === 'logs' && <Logs />}
        {page === 'resume' && <Resume profile={profile} />}
        {page === 'survey' && <Survey profile={profile} />}
      </main>
    </div>
  )
}
