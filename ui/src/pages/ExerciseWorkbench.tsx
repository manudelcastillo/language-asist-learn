import { useId } from 'react'
import type { ExerciseDetail } from '../api/types'
import EditorTabs from '../components/EditorTabs'
import ExercisePanel from '../components/ExercisePanel'
import FileEditor from '../components/FileEditor'
import FileTree from '../components/FileTree'
import LeaveGuard from '../components/LeaveGuard'
import { useExerciseFiles } from './useExerciseFiles'

/**
 * Ejercicio preparado: el explorador de archivos a la izquierda, el editor
 * con pestañas en el centro (con una franja inferior reservada para la
 * salida de "Ejecutar" y "Comprobar") y el enunciado a la derecha.
 */
export default function ExerciseWorkbench({ exercise }: { exercise: ExerciseDetail }) {
  const files = useExerciseFiles(exercise.id)
  const baseId = useId()
  const panelId = `${baseId}-editor`
  const tabId = (index: number) => `${baseId}-tab-${index}`
  const activeIndex = files.files.findIndex((f) => f.path === files.activePath)
  const active = activeIndex === -1 ? null : files.files[activeIndex]
  const onActive = (action: (path: string) => unknown) => () => {
    if (active) void action(active.path)
  }

  return (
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
        <LeaveGuard files={files} />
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
        {/* Aquí irá la salida de "Ejecutar" y "Comprobar". */}
        <div className="exercise-editor__output" />
      </div>
      <ExercisePanel statement={exercise.statement ?? ''} />
    </div>
  )
}
