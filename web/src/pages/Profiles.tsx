import { useCallback, useEffect, useState } from 'react'
import { api } from '../api/client'
import { DataTable, type Column } from '../components/DataTable'
import { FormModal, type Field } from '../components/FormModal'
import type { ProfileSummary } from '../types'

interface Props { onActivate: (key: string) => void }

export function Profiles({ onActivate }: Props) {
  const [rows, setRows] = useState<ProfileSummary[]>([])
  const [open, setOpen] = useState(false)
  const [editing, setEditing] = useState<string | null>(null)
  const [err, setErr] = useState('')

  const load = useCallback(() => {
    api.listProfiles().then(setRows).catch((e) => setErr(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const fields: Field[] = [
    { name: 'key', label: 'Key', required: true, value: '' },
    { name: 'label', label: '名称', value: '' },
  ]

  const save = async (v: Record<string, string | number | boolean>) => {
    try {
      const data = { key: String(v.key), label: String(v.label),
        queries: [], cities: ['深圳'], data: { key: String(v.key), label: String(v.label), queries: [], cities: ['深圳'] } }
      if (editing) await api.updateProfile(editing, data)
      else await api.createProfile(data)
      setOpen(false); setEditing(null); load()
    } catch (e) { setErr(String(e)) }
  }

  const cols: Column<ProfileSummary>[] = [
    { key: 'key', title: 'Key' },
    { key: 'label', title: '名称' },
    { key: 'is_current', title: '当前', render: (r) => r.is_current ? '✅' : '' },
    { key: 'actions', title: '操作', render: (r) => (
      <span>
        <button className="btn btn-sm" onClick={() => { onActivate(r.key); load() }}>切换</button>
        {' '}
        <button className="btn btn-sm" onClick={() => { setEditing(r.key); setOpen(true) }}>编辑</button>
        {' '}
        <button className="btn btn-sm btn-danger" onClick={async () => { await api.deleteProfile(r.key); load() }}>删除</button>
      </span>
    ) },
  ]

  return (
    <div className="page">
      <div className="page-head">
        <h2>Profile 管理</h2>
        <button className="btn btn-primary" onClick={() => { setEditing(null); setOpen(true) }}>新建</button>
      </div>
      {err && <div className="error-text">{err}</div>}
      <DataTable columns={cols} rows={rows} rowKey={(r) => r.key} empty="暂无 profile" />
      <FormModal open={open} title={editing ? '编辑 Profile' : '新建 Profile'}
        fields={fields} onSave={save} onCancel={() => { setOpen(false); setEditing(null) }} />
    </div>
  )
}
