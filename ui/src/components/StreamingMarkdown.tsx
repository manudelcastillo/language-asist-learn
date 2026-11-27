import { useMemo } from 'react'
import Markdown from './Markdown'
import { useThrottledValue } from './useThrottledValue'

/** Intervalo mínimo entre dos renders del Markdown que llega en streaming. */
const STREAM_RENDER_INTERVAL_MS = 80

/**
 * Markdown que crece por fragmentos. Volver a analizar y resaltar todo el
 * texto con cada fragmento es caro: se pinta como mucho cada 80 ms, y el
 * último texto siempre acaba en pantalla.
 */
export default function StreamingMarkdown({
  source,
  headingOffset,
}: {
  source: string
  headingOffset?: number
}) {
  const shown = useThrottledValue(source, STREAM_RENDER_INTERVAL_MS)
  // El mismo elemento mientras no cambie el texto: React no vuelve a pintarlo.
  return useMemo(
    () => <Markdown source={shown} headingOffset={headingOffset} />,
    [shown, headingOffset],
  )
}
