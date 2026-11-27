import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router'
import AiSetupForm from '../components/AiSetupForm'
import ProfileForm from '../components/ProfileForm'

const TOTAL_STEPS = 2

/** Primer arranque: paso 1 perfil, paso 2 IA (opcional). Al terminar, a Home. */
export default function Onboarding() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [step, setStep] = useState<1 | 2>(1)
  const goHome = () => void navigate('/')

  return (
    <section className="onboarding">
      <p className="hint">{t('onboarding.step', { current: step, total: TOTAL_STEPS })}</p>
      {step === 1 ? (
        <>
          <h1>{t('onboarding.title')}</h1>
          <p>{t('onboarding.profileIntro')}</p>
          <ProfileForm onSaved={() => setStep(2)} />
        </>
      ) : (
        <>
          <h1>{t('onboarding.aiTitle')}</h1>
          <p>{t('onboarding.aiIntro')}</p>
          <AiSetupForm onDone={goHome} />
          <div className="actions onboarding__later">
            <button type="button" onClick={goHome}>
              {t('onboarding.later')}
            </button>
          </div>
        </>
      )}
    </section>
  )
}
