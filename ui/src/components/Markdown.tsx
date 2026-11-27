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
  img({ alt }) {
    return alt ? <span className="markdown__image">{alt}</span> : null
  },
}

const remarkPlugins = [remarkGfm]
const rehypePlugins = [rehypeHighlight]

/** Markdown generado por la IA (GFM, código resaltado), sin HTML crudo ni enlaces navegables. */
export default function Markdown({ source }: { source: string }) {
  return (
    <div className="markdown">
      <ReactMarkdown
        remarkPlugins={remarkPlugins}
        rehypePlugins={rehypePlugins}
        components={components}
      >
        {source}
      </ReactMarkdown>
    </div>
  )
}
