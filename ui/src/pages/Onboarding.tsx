import { useTranslation } from 'react-i18next'

export default function Onboarding() {
  const { t } = useTranslation()
  return <h1>{t('onboarding.title')}</h1>
}
