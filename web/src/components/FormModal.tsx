import { useState } from 'react'

export interface Field {
  name: string
  label: string
  type?: 'text' | 'number' | 'checkbox' | 'textarea'
  value?: string | number | boolean
  options?: { value: string; label: string }[]
  required?: boolean
}

interface Props {
  open: boolean
  title: string
  fields: Field[]
  onSave: (values: Record<string, string | number | boolean>) => void
  onCancel: () => void
}

export function FormModal({ open, title, fields, onSave, onCancel }: Props) {
  const [values, setValues] = useState<Record<string, string | number | boolean>>(() =>
    Object.fromEntries(fields.map((f) => [f.name, f.value ?? ''])),
  )
  if (!open) return null
  const set = (name: string, v: string | number | boolean) => setValues((s) => ({ ...s, [name]: v }))
  return (
    <div className="modal-mask" role="dialog" aria-modal="true">
      <div className="modal form-modal">
        <h3>{title}</h3>
        {fields.map((f) => (
          <label className="form-field" key={f.name}>
            <span>{f.label}</span>
            {f.type === 'checkbox' ? (
              <input type="checkbox" checked={Boolean(values[f.name])}
                onChange={(e) => set(f.name, e.target.checked)} />
            ) : f.type === 'textarea' ? (
              <textarea value={String(values[f.name] ?? '')}
                onChange={(e) => set(f.name, e.target.value)} required={f.required} />
            ) : f.options ? (
              <select value={String(values[f.name] ?? '')}
                onChange={(e) => set(f.name, e.target.value)}>
                {f.options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
              </select>
            ) : (
              <input type={f.type === 'number' ? 'number' : 'text'}
                value={String(values[f.name] ?? '')}
                onChange={(e) => set(f.name, f.type === 'number' ? Number(e.target.value) : e.target.value)}
                required={f.required} />
            )}
          </label>
        ))}
        <div className="modal-actions">
          <button className="btn" onClick={onCancel}>取消</button>
          <button className="btn btn-primary" onClick={() => onSave(values)}>保存</button>
        </div>
      </div>
    </div>
  )
}
