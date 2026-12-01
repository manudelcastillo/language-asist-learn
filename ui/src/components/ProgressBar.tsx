interface Props {
  done: number
  total: number
  /** Nombre accesible de la barra. */
  label: string
}

/** Barra de progreso (hechas de un total); con total 0 queda vacía. */
export default function ProgressBar({ done, total, label }: Props) {
  return (
    <div
      className="progress"
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={done}
    >
      <div className="progress__fill" style={{ width: `${total === 0 ? 0 : (done / total) * 100}%` }} />
    </div>
  )
}
