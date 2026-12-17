import type { JobStatus, TaskStatus } from '../types'

interface Props { status: JobStatus | TaskStatus | string }

const MAP: Record<string, { text: string; cls: string }> = {
  pending: { text: '待处理', cls: 'badge-pending' },
  queued: { text: '排队中', cls: 'badge-pending' },
  running: { text: '进行中', cls: 'badge-running' },
  done: { text: '已送达', cls: 'badge-done' },
  succeeded: { text: '成功', cls: 'badge-done' },
  failed: { text: '失败', cls: 'badge-failed' },
  dropped: { text: '已剔除', cls: 'badge-dropped' },
  cancelled: { text: '已取消', cls: 'badge-dropped' },
}

export function statusLabel(status: string): string {
  return MAP[status]?.text || status
}

export function StatusBadge({ status }: Props) {
  const m = MAP[status] || { text: status, cls: 'badge-pending' }
  return <span className={`badge ${m.cls}`}>{m.text}</span>
}
