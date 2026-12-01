import { Fragment } from 'react'

/**
 * Texto corto con trozos entre comillas invertidas (`así`) pintados como
 * código en línea, como en el Markdown de las lecciones. Para nombres de
 * conceptos y etiquetas, donde no hace falta un Markdown completo.
 */
export default function InlineCode({ text }: { text: string }) {
  const parts = text.split('`')
  // Con un número impar de comillas el último trozo no se cierra: va como texto.
  const closed = parts.length % 2 === 1 ? parts.length : parts.length - 1
  return (
    <>
      {parts.map((part, i) =>
        i % 2 === 1 && i < closed ? (
          <code key={i} className="inline-code">
            {part}
          </code>
        ) : (
          <Fragment key={i}>{i % 2 === 1 ? `\`${part}` : part}</Fragment>
        ),
      )}
    </>
  )
}
