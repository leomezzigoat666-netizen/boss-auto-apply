// 与后端 schemas.py 一一对应的 TS 类型；枚举值全列。

export type JobStatus = 'pending' | 'done' | 'failed' | 'dropped'
// task.type 唯一权威枚举：与后端 config.TASK_TYPES / schemas.TaskType 严格一致（CR-003）
export type TaskType = 'collect' | 'drain' | 'survey' | 'resume_sync' | 'projects_sync'
export type TaskStatus = 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled'
export type SchedulerType = 'collect' | 'drain'

export const JOB_STATUSES: JobStatus[] = ['pending', 'done', 'failed', 'dropped']
export const TASK_TYPES: TaskType[] = ['collect', 'drain', 'survey', 'resume_sync', 'projects_sync']
export const TASK_STATUSES: TaskStatus[] = ['queued', 'running', 'succeeded', 'failed', 'cancelled']
export const SCHEDULER_TYPES: SchedulerType[] = ['collect', 'drain']

export interface Health { status: string; version: string }
export interface ApiError { detail: string; code: string }

export interface ProfileSummary {
  key: string
  label: string
  is_current: number
  created_at?: string
  updated_at?: string
}
export interface ProfileOut {
  key: string
  label: string
  data: Record<string, unknown>
  is_current: number
}
export interface Job {
  id: number
  profile_key: string
  company: string
  title: string
  area: string
  url: string
  city: string
  status: JobStatus
  result: string
  drop_reason: string
}
export interface JobStats { pending: number; done: number; failed: number; dropped: number }
export interface Task {
  id: string
  type: TaskType
  profile_key: string
  status: TaskStatus
  progress: number
  total: number
  result: unknown
  error: string
  log_path: string
}
export interface TaskCreated { task_id: string }
export interface LogEntry { line: string }
export interface SkillStat { skill: string; count: number; rate: number }
export interface SurveyOut {
  id: number
  profile_key: string
  family: string
  sampled_at: string
  sample_size: number
  stats: SkillStat[]
}
export interface SchedulerJob {
  id: string
  profile: string
  type: SchedulerType
  interval: number
  limit: number
  enabled: boolean
  last_run: number
}

// ---------- browser (Boss 登录授权) ----------
export type BrowserLoginState = 'logged_in' | 'not_logged_in' | 'unknown' | 'no_boss_page' | 'no_browser'
export interface BrowserStatus {
  cdp_ready: boolean
  browser: string
  zhipin_open: boolean
  login_state: BrowserLoginState
  confirmed_at: string
}
export interface BrowserLaunchResult {
  ok: boolean
  already_running: boolean
  browser: string
}
