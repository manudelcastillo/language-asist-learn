import { useCallback, useEffect, useId, useState, type ReactNode } from 'react'
import { useNavigate } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { ExerciseDetail, Operation } from '../api/types'
import EditorTabs from '../components/EditorTabs'
import ExerciseMenu from '../components/ExerciseMenu'
import ExercisePanel from '../components/ExercisePanel'
import FileEditor from '../components/FileEditor'
import FileTree from '../components/FileTree'
import LeaveGuard from '../components/LeaveGuard'
import Markdown from '../components/Markdown'
import OutputPanel from '../components/OutputPanel'
import ReviewPanel from '../components/ReviewPanel'
import TutorChat from '../components/TutorChat'
import { useAiNotice } from '../components/aiNotice'
import { DockerStatusProvider } from '../components/dockerStatus'
import { useOperation } from '../operations'
import { useExerciseAction } from './useExerciseAction'
import { useExerciseFiles } from './useExerciseFiles'

interface Props {
  exercise: ExerciseDetail
  /** Recarga el ejercicio; `null` si no se ha podido. */
  onReload(): Promise<ExerciseDetail | null>
  /** Adónde ir si se borra el ejercicio (su plan, o Inicio si ya no existe). */
  exitPath: string
  /** La cabecera de la página, con el menú "Más". */
  header(menu: ReactNode): ReactNode
}

/**
 * Ejercicio preparado: el explorador de archivos a la izquierda, el editor
 * con pestañas en el centro (con la salida de "Ejecutar" y "Comprobar"
 * debajo) y el enunciado, las pistas y la revisión a la derecha. El estado
 * de Docker se comprueba una vez para toda la página.
 */
export default function ExerciseWorkbench(props: Props) {
  return (
    <DockerStatusProvider>
      <Workbench {...props} />
    </DockerStatusProvider>
  )
}

const isRunning = (op: Operation | undefined) => op?.status === 'running'

function Workbench({ exercise, onReload, exitPath, header }: Props) {
  const api = useApi()
  const navigate = useNavigate()
  const files = useExerciseFiles(exercise.id)
  const { flush, unsaved, refresh, restart } = files
  const baseId = useId()
  const panelId = `${baseId}-editor`
  const tabId = (index: number) => `${baseId}-tab-${index}`
  const activeIndex = files.files.findIndex((f) => f.path === files.activePath)
  const active = activeIndex === -1 ? null : files.files[activeIndex]
  const onActive = (action: (path: string) => unknown) => () => {
    if (active) void action(active.path)
  }

  /** Guarda lo pendiente (el core lee del disco); devuelve lo que no se ha podido guardar. */
  const save = useCallback(async () => ((await flush()) ? [] : unsaved()), [flush, unsaved])
  const reload = useCallback(() => void onReload(), [onReload])

  const rebuild = useExerciseAction({ exerciseId: exercise.id, kind: 'prepare', onFinished: reload })
  const review = useExerciseAction({ exerciseId: exercise.id, kind: 'review', save, onFinished: reload })
  const reviewNotice = useAiNotice()
  const [panelTab, setPanelTab] = useState('statement')

  function requestReview() {
    setPanelTab('review')
    if (review.busy || !review.loaded) return
    reviewNotice.confirm(() => void review.start(() => api.startReview(exercise.id)))
  }

  const runOperation = useOperation({ kind: 'run', exerciseId: exercise.id })
  const checkOperation = useOperation({ kind: 'check', exerciseId: exercise.id })
  const hintOperation = useOperation({ kind: 'hint', exerciseId: exercise.id })
  const practiceRunning = [runOperation, checkOperation, rebuild.operation].some(isRunning)
  const hintRunning = isRunning(hintOperation)

  // Borrado: sin el aviso de salida (el ejercicio ya no existe) y fuera.
  const [deleted, setDeleted] = useState(false)
  useEffect(() => {
    if (deleted) void navigate(exitPath)
  }, [deleted, exitPath, navigate])

  const menu = (
    <ExerciseMenu
      exercise={exercise}
      save={save}
      operationRunning={practiceRunning || hintRunning || review.running}
      practiceRunning={practiceRunning}
      rebuild={rebuild}
      onSolutionRevealed={() => {
        void refresh()
        reload()
      }}
      onReset={() => void restart()}
      onDeleted={() => setDeleted(true)}
    />
  )

  return (
    <>
      {header(menu)}
      <div className="exercise-workbench">
        <FileTree
          nodes={files.tree}
          error={files.treeError}
          activePath={files.activePath}
          onOpen={files.open}
          onRefresh={() => void files.refresh()}
          onCreateFile={files.createFile}
          onCreateDir={files.createDir}
          onRename={files.rename}
          onDelete={files.remove}
        />
        <div className="exercise-editor">
          {!deleted && <LeaveGuard files={files} />}
          <EditorTabs
            files={files.files}
            activePath={files.activePath}
            tabId={tabId}
            panelId={panelId}
            onSelect={files.open}
            onClose={(path) => void files.close(path)}
          />
          <div
            id={panelId}
            role="tabpanel"
            aria-labelledby={active ? tabId(activeIndex) : undefined}
            className="exercise-editor__body"
          >
            <FileEditor
              file={active}
              epoch={files.epoch}
              onEdit={files.edit}
              onSave={onActive(files.save)}
              onKeepMine={onActive(files.keepMine)}
              onLoadFromDisk={onActive(files.loadFromDisk)}
              onSaveAgain={onActive(files.saveAgain)}
              onDiscard={onActive(files.discard)}
            />
          </div>
          <OutputPanel
            exercise={exercise}
            save={save}
            onReload={onReload}
            rebuild={rebuild}
            onRequestReview={requestReview}
            reviewBusy={review.busy || !review.loaded}
          />
        </div>
        <ExercisePanel
          selectedId={panelTab}
          onSelect={setPanelTab}
          tabs={[
            { id: 'statement', content: <Markdown source={exercise.statement ?? ''} headingOffset={1} /> },
            {
              id: 'hints',
              className: 'exercise-panel__body--chat',
              content: <TutorChat exercise={exercise} save={save} onReload={onReload} />,
            },
            {
              id: 'review',
              content: (
                <ReviewPanel
                  exercise={exercise}
                  review={review}
                  notice={reviewNotice}
                  onRequest={requestReview}
                  onReload={onReload}
                />
              ),
            },
          ]}
        />
      </div>
    </>
  )
}
