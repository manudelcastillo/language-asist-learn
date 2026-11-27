import { useTranslation } from 'react-i18next'

/** Provisional: la página del plan llega con el task 15. */
export default function LearningPage() {
  const { t } = useTranslation()
  return (
    <section>
      <h1>{t('learning.title')}</h1>
    </section>
  )
}
