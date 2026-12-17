// 统一 API 请求封装；严格按 tech-design §3.3.6 契约。
// 只经 /api 取数，不直连 CDP、不存凭证、不硬编码真实个人信息。
import type {
  Health, ProfileSummary, ProfileOut, Job, JobStats, Task, TaskCreated,
  LogEntry, SurveyOut, SchedulerJob, SchedulerType, BrowserStatus,
  BrowserLaunchResult, ApiError,
} from '../types'

export const BASE = 'http://127.0.0.1:8765/api'

export class ApiClientError extends Error {
  code: string
  status: number
  constructor(status: number, body: ApiError) {
    super(body.detail || '请求失败')
    this.code = body.code || 'ERR_UNKNOWN'
    this.status = status
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const resp = await fetch(`${BASE}${path}`, {
    ...init,
    headers: { 'Content-Type': 'application/json', ...(init?.headers || {}) },
  })
  const text = await resp.text()
  let body: unknown = null
  try { body = text ? JSON.parse(text) : null } catch { body = text }
  if (!resp.ok) {
    const e = (body && typeof body === 'object' && 'code' in body)
      ? body as ApiError
      : { detail: String(body), code: 'ERR_HTTP' }
    throw new ApiClientError(resp.status, e)
  }
  return body as T
}

export const api = {
  health: () => request<Health>('/health'),

  listProfiles: () => request<ProfileSummary[]>('/profiles'),
  getProfile: (key: string) => request<ProfileOut>(`/profiles/${encodeURIComponent(key)}`),
  createProfile: (data: Record<string, unknown>) =>
    request<ProfileOut>('/profiles', { method: 'POST', body: JSON.stringify(data) }),
  updateProfile: (key: string, data: Record<string, unknown>) =>
    request<ProfileOut>(`/profiles/${encodeURIComponent(key)}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteProfile: (key: string) =>
    request<{ deleted: boolean }>(`/profiles/${encodeURIComponent(key)}`, { method: 'DELETE' }),
  activateProfile: (key: string) =>
    request<ProfileOut>(`/profiles/${encodeURIComponent(key)}/activate`, { method: 'POST' }),

  listJobs: (params: { profile?: string; status?: string; limit?: number; offset?: number } = {}) => {
    const q = new URLSearchParams()
    Object.entries(params).forEach(([k, v]) => { if (v !== undefined) q.set(k, String(v)) })
    return request<Job[]>(`/jobs?${q.toString()}`)
  },
  jobStats: (profile?: string) =>
    request<JobStats>(`/jobs/stats${profile ? `?profile=${encodeURIComponent(profile)}` : ''}`),
  collect: (body: { profile: string; cities?: string[]; queries?: string[]; pages?: number }) =>
    request<TaskCreated>('/jobs/collect', { method: 'POST', body: JSON.stringify(body) }),

  // 危险操作：UI 层默认 dry=true；真实投递需 confirm=true（经 ConfirmDialog）
  apply: (body: { profile: string; limit: number; dry: boolean; confirm?: boolean; job_ids?: number[] }) =>
    request<TaskCreated>('/apply', { method: 'POST', body: JSON.stringify(body) }),

  listTasks: (limit = 50, offset = 0) => request<Task[]>(`/tasks?limit=${limit}&offset=${offset}`),
  getTask: (id: string) => request<Task>(`/tasks/${encodeURIComponent(id)}`),
  cancelTask: (id: string) => request<Task>(`/tasks/${encodeURIComponent(id)}/cancel`, { method: 'POST' }),

  logs: (taskId: string, level = '', limit = 200) => {
    const q = new URLSearchParams({ task_id: taskId, limit: String(limit) })
    if (level) q.set('level', level)
    return request<LogEntry[]>(`/logs?${q.toString()}`)
  },

  renderResume: (profile: string) =>
    request<{ pdf_url: string; bytes: number }>('/resume/render', {
      method: 'POST', body: JSON.stringify({ profile }),
    }),
  previewResume: (profile: string) =>
    request<{ preview_url: string | null }>(`/resume/preview?profile=${encodeURIComponent(profile)}`),
  syncResume: (profile: string, confirm: boolean) =>
    request<TaskCreated>('/resume/sync', { method: 'POST', body: JSON.stringify({ profile, confirm }) }),
  syncProjects: (profile: string, confirm: boolean, only?: string[]) =>
    request<TaskCreated>('/resume/projects/sync', {
      method: 'POST', body: JSON.stringify({ profile, confirm, only }),
    }),

  runSurvey: (body: { family?: string; profile?: string; keywords?: string[]; limit?: number }) =>
    request<TaskCreated>('/survey', { method: 'POST', body: JSON.stringify(body) }),
  listSurveys: (profile?: string) =>
    request<SurveyOut[]>(`/survey${profile ? `?profile=${encodeURIComponent(profile)}` : ''}`),
  getSurvey: (id: number) => request<SurveyOut>(`/survey/${id}`),

  listScheduler: () => request<SchedulerJob[]>('/scheduler'),
  createScheduler: (body: { profile: string; type: SchedulerType; interval: number; limit: number; enabled: boolean }) =>
    request<SchedulerJob>('/scheduler', { method: 'POST', body: JSON.stringify(body) }),
  updateScheduler: (id: string, body: Record<string, unknown>) =>
    request<SchedulerJob>(`/scheduler/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(body) }),
  deleteScheduler: (id: string) =>
    request<{ deleted: boolean }>(`/scheduler/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // Boss 登录授权：仅状态查询与启动调试浏览器，不读取/不回传 Cookie
  browserStatus: () => request<BrowserStatus>('/browser/status'),
  browserLaunch: () => request<BrowserLaunchResult>('/browser/launch', { method: 'POST' }),
  confirmBrowserLogin: () =>
    request<{ ok: boolean; confirmed_at: string }>('/browser/confirm-login', { method: 'POST' }),
}

// 轮询工具：供 TaskProgress 与各页复用，统一处理 task_id 状态查询
export async function pollTask(
  taskId: string,
  onUpdate: (t: Task) => void,
  opts: { intervalMs?: number; maxMs?: number } = {},
): Promise<Task> {
  const interval = opts.intervalMs ?? 1000
  const max = opts.maxMs ?? 120000
  const start = Date.now()
  // eslint-disable-next-line no-constant-condition
  while (true) {
    const t = await api.getTask(taskId)
    onUpdate(t)
    if (t.status === 'succeeded' || t.status === 'failed' || t.status === 'cancelled') return t
    if (Date.now() - start > max) throw new ApiClientError(408, { detail: '任务轮询超时', code: 'ERR_TIMEOUT' })
    await new Promise((r) => setTimeout(r, interval))
  }
}
