import { createElement, useMemo } from 'react'
import ReactMarkdown, { type Components } from 'react-markdown'
import rehypeHighlight from 'rehype-highlight'
import remarkGfm from 'remark-gfm'

// La webview no debe salir nunca de la app ni cargar nada de fuera (CSP):
// los enlaces se muestran como texto con su URL y las imágenes, por su texto
// alternativo. El HTML crudo no se renderiza (sin `rehype-raw`).
const components: Components = {
  a({ href, children }) {
    const text = typeof children === 'string' ? children : null
    if (!href || text === href) return <span className="markdown__link">{children}</span>
    return (
      <span className="markdown__link">
        {children} ({href})
      </span>
    )
  },
  // Una tabla ancha se desplaza en su contenedor en lugar de ensanchar la página.
  table({ children }) {
    return (
      <div className="markdown__table">
        <table>{children}</table>
      </div>
    )
  },
  // Un marco alrededor de cada bloque: la lección lo pinta como tarjeta; en el
  // resto no se ve.
  pre({ node: _node, ...props }) {
    return (
      <div className="markdown__code">
        <pre {...props} />
      </div>
    )
  },
  img({ alt }) {
    return alt ? <span className="markdown__image">{alt}</span> : null
  },
}

const remarkPlugins = [remarkGfm]
const rehypePlugins = [rehypeHighlight]

const HEADINGS = ['h1', 'h2', 'h3', 'h4', 'h5', 'h6'] as const

/** `components` con cada título `offset` niveles más abajo (como mucho, h6). */
function withHeadingOffset(offset: number): Components {
  if (offset <= 0) return components
  const shifted: Components = { ...components }
  HEADINGS.forEach((tag, i) => {
    const target = HEADINGS[Math.min(i + offset, HEADINGS.length - 1)]
    shifted[tag] = ({ node: _node, ...props }) => createElement(target, props)
  })
  return shifted
}

/**
 * Markdown generado por la IA (GFM, código resaltado), sin HTML crudo ni
 * enlaces navegables. `headingOffset` baja los títulos de nivel para que
 * encajen bajo los de la página (con 2, un `#` sale como h3).
 */
export default function Markdown({
  source,
  headingOffset = 0,
}: {
  source: string
  headingOffset?: number
}) {
  const shifted = useMemo(() => withHeadingOffset(headingOffset), [headingOffset])
  return (
    <div className="markdown">
      <ReactMarkdown remarkPlugins={remarkPlugins} rehypePlugins={rehypePlugins} components={shifted}>
        {source}
      </ReactMarkdown>
    </div>
  )
}
