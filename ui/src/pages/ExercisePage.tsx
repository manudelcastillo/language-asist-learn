import { useTranslation } from 'react-i18next'

/** Página de un ejercicio (`/exercises/:exerciseId`). Provisional: el hito la completa en la siguiente tarea. */
export default function ExercisePage() {
  const { t } = useTranslation()
  return (
    <section>
      <h1>{t('exercise.title')}</h1>
    </section>
  )
}
