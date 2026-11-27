import { useTranslation } from 'react-i18next'

export default function Settings() {
  const { t } = useTranslation()
  return <h1>{t('settings.title')}</h1>
}
