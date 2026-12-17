import { Ellipsis } from 'lucide-react'
import {
  autoUpdate,
  flip,
  FloatingPortal,
  offset,
  shift,
  useClick,
  useDismiss,
  useFloating,
  useInteractions,
} from '@floating-ui/react'
import { useState, type ReactNode } from 'react'

interface Props {
  /** Nombre accesible del botón "⋯". */
  label: string
  /** Deshabilita el botón (y cierra el menú si estaba abierto). */
  disabled?: boolean
  /** Contenido del menú; recibe `close` para cerrarlo tras una acción. */
  children(close: () => void): ReactNode
}

/**
 * Menú flotante de una fila: el botón "⋯" abre un panel que se pinta por
 * encima de la página (posición fija, así no lo recorta el índice ni mueve
 * las filas) y se cierra con Escape o al pulsar fuera. Va en un portal: un
 * `filter` o `transform` en la fila desplazaría la posición fija.
 */
export default function RowMenu({ label, disabled = false, children }: Props) {
  const [openState, setOpen] = useState(false)
  const open = openState && !disabled
  const { refs, floatingStyles, context } = useFloating({
    open,
    onOpenChange: setOpen,
    placement: 'bottom-end',
    strategy: 'fixed',
    middleware: [offset(4), flip({ padding: 8 }), shift({ padding: 8 })],
    whileElementsMounted: autoUpdate,
  })
  const { getReferenceProps, getFloatingProps } = useInteractions([
    useClick(context),
    // Al desplazar la lista el botón se mueve: mejor cerrar que perseguirlo.
    useDismiss(context, { ancestorScroll: true }),
  ])

  return (
    <>
      <button
        ref={refs.setReference}
        type="button"
        className="row-menu__trigger"
        aria-label={label}
        aria-haspopup="true"
        aria-expanded={open}
        disabled={disabled}
        {...getReferenceProps()}
      >
        <Ellipsis size={16} strokeWidth={1.5} aria-hidden="true" />
      </button>
      {open && (
        <FloatingPortal>
        <div
          ref={refs.setFloating}
          className="row-menu"
          style={floatingStyles}
          {...getFloatingProps()}
        >
          {children(() => setOpen(false))}
        </div>
        </FloatingPortal>
      )}
    </>
  )
}
