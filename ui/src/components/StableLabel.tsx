/**
 * Texto de un botón que cambia con el estado ("Marcar como hecha" / "Marcar como pendiente",
 * "Pedir más" / "Preparando…"). Todos los textos ocupan la misma celda y el botón mide como
 * el más largo, así que no cambia de ancho ni empuja a sus vecinos. Solo `shown` se ve y se lee.
 */
export default function StableLabel({ shown, labels }: { shown: string; labels: string[] }) {
  return (
    <span className="stable-label">
      {labels.map((label) =>
        label === shown ? <span key={label}>{label}</span> : <span key={label} aria-hidden="true" className="stable-label__ghost">{label}</span>,
      )}
    </span>
  )
}
