interface Props {
  open: boolean
  title?: string
  message: string
  confirmText?: string
  danger?: boolean
  onConfirm: () => void
  onCancel: () => void
}

// 统一二次确认框：所有真实副作用操作（真实投递、在线简历同步/项目编辑）必须经此组件。
export function ConfirmDialog({
  open, title = '请确认', message, confirmText = '确认', danger, onConfirm, onCancel,
}: Props) {
  if (!open) return null
  return (
    <div className="modal-mask" role="dialog" aria-modal="true">
      <div className="modal confirm-dialog">
        <h3>{title}</h3>
        <p>{message}</p>
        <div className="modal-actions">
          <button className="btn" onClick={onCancel}>取消</button>
          <button className={`btn ${danger ? 'btn-danger' : 'btn-primary'}`} onClick={onConfirm}>
            {confirmText}
          </button>
        </div>
      </div>
    </div>
  )
}
