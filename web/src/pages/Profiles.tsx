import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import { DataTable, type Column } from '../components/DataTable'
import { ProfileEditor } from '../components/ProfileEditor'
import type { ProfileSummary } from '../types'

interface Props {
  onActivate: (key: string) => void
  onChanged?: () => void
}

interface EditorState {
  mode: 'create' | 'edit'
  initial: Record<string, unknown>
  seq: number
}

export function Profiles({ onActivate, onChanged }: Props) {
  const [rows, setRows] = useState<ProfileSummary[]>([])
  const [editor, setEditor] = useState<EditorState | null>(null)
  const [err, setErr] = useState('')

  const load = useCallback(() => {
    api.listProfiles()
      .then((list) => { setRows(list); setErr('') })
      .catch((e) => setErr(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const openCreate = () => {
    setErr('')
    setEditor({
      mode: 'create',
      initial: { key: '', label: '', queries: [], cities: ['深圳'] },
      seq: Date.now(),
    })
  }

  const openEdit = async (key: string) => {
    setErr('')
    try {
      const p = await api.getProfile(key)
      setEditor({ mode: 'edit', initial: p.data || {}, seq: Date.now() })
    } catch (e) {
      setErr(String(e))
    }
  }

  const onSaved = () => {
    setEditor(null)
    load()
    onChanged?.()
  }

  const cols: Column<ProfileSummary>[] = [
    { key: 'key', title: '标识' },
    { key: 'label', title: '名称' },
    { key: 'is_current', title: '当前', render: (r) => r.is_current ? '✅' : '' },
    { key: 'actions', title: '操作', render: (r) => (
      <span>
        <button className="btn btn-sm" onClick={() => { onActivate(r.key); load() }}>切换</button>
        {' '}
        <button className="btn btn-sm" onClick={() => openEdit(r.key)}>编辑</button>
        {' '}
        <button className="btn btn-sm btn-danger" onClick={async () => {
          try {
            await api.deleteProfile(r.key)
            load()
            onChanged?.()
          } catch (e) { setErr(String(e)) }
        }}>删除</button>
      </span>
    ) },
  ]

  return (
    <div className="page">
      <div className="page-head">
        <h2>岗位族管理</h2>
        <button className="btn btn-primary" onClick={openCreate}>新建岗位族</button>
      </div>
      {err && <div className="error-text">{err}</div>}
      <DataTable columns={cols} rows={rows} rowKey={(r) => r.key} empty="暂无岗位族，点击右上角新建" />
      {editor && (
        <ProfileEditor
          key={`${editor.mode}-${editor.seq}`}
          mode={editor.mode}
          initial={editor.initial}
          onCancel={() => setEditor(null)}
          onSaved={onSaved}
        />
      )}
    </div>
  )
}
