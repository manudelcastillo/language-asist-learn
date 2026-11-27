import { useTranslation } from 'react-i18next'

/** Provisional: la página del repo llega con el task 14. */
export default function RepoPage() {
  const { t } = useTranslation()
  return (
    <section>
      <h1>{t('repo.title')}</h1>
    </section>
  )
}
