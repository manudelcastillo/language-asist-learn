import { useId } from 'react'
import { useTranslation } from 'react-i18next'
import type { FileRead } from '../api/types'
import { formatDateTime } from './formatDate'

/** Registro plegable de los archivos que ha leído la IA: ruta, herramienta y fecha. */
export default function FileReads({ reads }: { reads: FileRead[] }) {
  const { t, i18n } = useTranslation()
  const titleId = useId()
  return (
    <section className="panel" aria-labelledby={titleId}>
      <details>
        <summary id={titleId}>{t('repo.reads.title', { count: reads.length })}</summary>
        {reads.length === 0 ? (
          <p className="hint">{t('repo.reads.empty')}</p>
        ) : (
          <div className="table-scroll">
            <table className="reads-table">
              <thead>
                <tr>
                  <th scope="col">{t('repo.reads.path')}</th>
                  <th scope="col">{t('repo.reads.operation')}</th>
                  <th scope="col">{t('repo.reads.date')}</th>
                </tr>
              </thead>
              <tbody>
                {reads.map((read, i) => (
                  // La misma ruta puede leerse varias veces.
                  <tr key={`${read.readAt}-${read.path}-${i}`}>
                    <td>
                      <code>{read.path}</code>
                    </td>
                    <td>
                      <code>{read.operation}</code>
                    </td>
                    <td>{formatDateTime(read.readAt, i18n.language)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </details>
    </section>
  )
}
