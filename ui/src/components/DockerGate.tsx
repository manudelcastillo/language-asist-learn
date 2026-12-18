import { useEffect, useId, useRef, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { toast } from 'sonner'
import ErrorMessage from './ErrorMessage'
import { RefreshCw } from 'lucide-react'
import { ICON } from './icon'
import {
  DOCKER_SETTINGS_SECTION,
  DockerStatusProvider,
  useOptionalDockerReady,
  type DockerReadiness,
} from './dockerStatus'

/** Guía oficial, para las distribuciones de las que no sabemos los comandos. */
const INSTALL_GUIDE = 'https://docs.docker.com/engine/install/'

interface Props {
  /**
   * En línea: siempre pinta `children` (normalmente con la función, para
   * deshabilitar un botón con `ready`) y, si Docker no está listo, un aviso
   * breve con "Ver cómo arreglarlo". Sin `inline`, `children` solo se pinta
   * con Docker listo; si no, un panel explica el caso y cómo arreglarlo.
   */
  inline?: boolean
  /** Se llama cada vez que Docker pasa a estar listo (también en la primera comprobación). */
  onReady?: () => void
  /**
   * Solo en línea, para lo que no necesita Docker ahora pero sí después: la
   * frase que va tras el estado en el aviso. Mientras se comprueba no se
   * muestra nada.
   */
  later?: string
  children: ReactNode | ((docker: DockerReadiness) => ReactNode)
}

/**
 * Puerta de lo que necesita Docker. Usa el estado del `DockerStatusProvider`
 * de la página (una comprobación para todas sus puertas) o, si no hay, monta
 * uno propio. Dentro, `useDockerReady()` da el mismo estado.
 */
export default function DockerGate(props: Props) {
  const shared = useOptionalDockerReady()
  if (!shared) {
    return (
      <DockerStatusProvider>
        <DockerGate {...props} />
      </DockerStatusProvider>
    )
  }
  return <Gate docker={shared} {...props} />
}

function Gate({ docker, inline = false, onReady, later, children }: Props & { docker: DockerReadiness }) {
  useReadyCallback(docker.ready, onReady)
  const content = typeof children === 'function' ? children(docker) : children

  if (inline) {
    return (
      <>
        {content}
        <InlineNote docker={docker} later={later} />
      </>
    )
  }
  if (docker.ready) return <>{content}</>
  if (docker.state === 'checking') return <Checking />
  return <DockerPanel docker={docker} />
}

/** Llama a `onReady` en cada paso de no listo a listo. */
function useReadyCallback(ready: boolean, onReady: (() => void) | undefined) {
  const latest = useRef(onReady)
  const wasReady = useRef(false)
  useEffect(() => {
    latest.current = onReady
  })
  useEffect(() => {
    if (ready && !wasReady.current) latest.current?.()
    wasReady.current = ready
  }, [ready])
}

function Checking() {
  const { t } = useTranslation()
  return (
    <p role="status" className="docker-gate__checking">
      <span className="spinner" aria-hidden="true" />
      {t('docker.checking')}
    </p>
  )
}

/** Aviso breve junto a lo que Docker deja deshabilitado. */
function InlineNote({ docker, later }: { docker: DockerReadiness; later?: string }) {
  const { t } = useTranslation()
  if (docker.ready) return null
  if (docker.state === 'checking') return later === undefined ? <Checking /> : null
  return (
    <p className="docker-gate__note">
      {t(`docker.${docker.state}.short`)} {later !== undefined && `${later} `}
      <Link to={{ pathname: '/settings', hash: DOCKER_SETTINGS_SECTION }}>{t('docker.fix')}</Link>
    </p>
  )
}

/** Qué le pasa a Docker y cómo arreglarlo. */
function DockerPanel({ docker }: { docker: DockerReadiness }) {
  const { t } = useTranslation()
  const titleId = useId()
  const { report } = docker
  const commands = report?.commands ?? []

  return (
    <section className="panel docker-gate" aria-labelledby={titleId}>
      <h2 id={titleId}>{t(`docker.${docker.state}.title`)}</h2>
      {report ? (
        <>
          <p>{t('docker.why')}</p>
          {commands.length > 0 && <p>{t(`docker.${report.state}.body`)}</p>}
          {commands.map((command) => (
            <CommandBlock key={command} command={command} />
          ))}
          {report.state === 'notInstalled' && commands.length === 0 && (
            <p>
              {t('docker.guide')} <code className="docker-gate__url">{INSTALL_GUIDE}</code>
            </p>
          )}
          {report.state === 'permissionDenied' && <p>{t('docker.logout')}</p>}
        </>
      ) : (
        <ErrorMessage error={docker.error} />
      )}
      <div className="actions">
        <button type="button" disabled={docker.checking} onClick={docker.recheck}>
          {docker.checking ? <span className="spinner" aria-hidden="true" /> : <RefreshCw {...ICON} />}
          {t('docker.recheck')}
        </button>
      </div>
    </section>
  )
}

/** Un comando en monoespaciado con su botón "Copiar". */
function CommandBlock({ command }: { command: string }) {
  const { t } = useTranslation()
  const commandId = useId()

  async function copy() {
    // Sin API del portapapeles (o sin permiso) no se avisa: el comando se
    // puede seleccionar y copiar a mano.
    if (!navigator.clipboard) return
    try {
      await navigator.clipboard.writeText(command)
      toast.success(t('docker.copied'))
    } catch {
      // Igual que sin API.
    }
  }

  return (
    <div className="command-block">
      <code id={commandId} className="command-block__text">
        {command}
      </code>
      <button type="button" aria-describedby={commandId} onClick={() => void copy()}>
        {t('docker.copy')}
      </button>
    </div>
  )
}
