import { invoke, type InvokeArgs } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { AppError, type ApiClient } from './client'
import type {
  AiSettings,
  AppEvent,
  AppSettings,
  CardInput,
  Concept,
  ConnectionReport,
  Direction,
  DockerReport,
  Exercise,
  ExerciseDetail,
  FileContent,
  FileNode,
  FileRead,
  Grade,
  ImagesUsage,
  LearnerProfile,
  LearnerProfileInput,
  Learning,
  LearningDetail,
  ModelInfo,
  Operation,
  ProviderKind,
  QuizResult,
  QuizRound,
  Repo,
  ReviewSummary,
  StartedLearning,
  StartLearning,
  TechStatus,
  Technology,
} from './types'

/** Nombre del evento con el que el core avisa de operaciones y fragmentos. */
const APP_EVENT = 'app-event'

// Único sitio de la UI que llama a `invoke` y `listen`.
async function call<T>(command: string, args?: InvokeArgs): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (raw) {
    throw AppError.from(raw)
  }
}

/** `ApiClient` real: cada método invoca el comando de `src-tauri/src/commands.rs`. */
export class TauriClient implements ApiClient {
  getSettings(): Promise<AppSettings> {
    return call('get_settings')
  }

  saveSettings(settings: AppSettings): Promise<void> {
    return call('save_settings', { settings })
  }

  getProfile(): Promise<LearnerProfile | null> {
    return call('get_profile')
  }

  saveProfile(input: LearnerProfileInput): Promise<LearnerProfile> {
    return call('save_profile', { input })
  }

  setApiKey(provider: ProviderKind, key: string): Promise<void> {
    return call('set_api_key', { provider, key })
  }

  hasApiKey(provider: ProviderKind): Promise<boolean> {
    return call('has_api_key', { provider })
  }

  deleteApiKey(provider: ProviderKind): Promise<void> {
    return call('delete_api_key', { provider })
  }

  listModels(ai: AiSettings, apiKey?: string): Promise<ModelInfo[]> {
    return call('list_models', { ai, apiKey: apiKey ?? null })
  }

  testConnection(ai: AiSettings, apiKey?: string): Promise<ConnectionReport> {
    return call('test_connection', { ai, apiKey: apiKey ?? null })
  }

  addRepo(path: string): Promise<Repo> {
    return call('add_repo', { path })
  }

  listRepos(): Promise<Repo[]> {
    return call('list_repos')
  }

  getRepo(id: string): Promise<Repo> {
    return call('get_repo', { id })
  }

  removeRepo(id: string): Promise<void> {
    return call('remove_repo', { id })
  }

  grantRepoPermission(id: string): Promise<Repo> {
    return call('grant_repo_permission', { id })
  }

  revokeRepoPermission(id: string): Promise<Repo> {
    return call('revoke_repo_permission', { id })
  }

  setRepoExclusions(id: string, exclusions: string[]): Promise<Repo> {
    return call('set_repo_exclusions', { id, exclusions })
  }

  repoReads(id: string): Promise<FileRead[]> {
    return call('repo_reads', { id })
  }

  defaultExclusions(): Promise<string[]> {
    return call('default_exclusions')
  }

  pickFolder(): Promise<string | null> {
    return call('pick_folder')
  }

  listTechnologies(repoId: string): Promise<Technology[]> {
    return call('list_technologies', { repoId })
  }

  addKeyword(repoId: string, name: string): Promise<Technology> {
    return call('add_keyword', { repoId, name })
  }

  setTechnologyStatus(id: string, status: TechStatus): Promise<Technology> {
    return call('set_technology_status', { id, status })
  }

  startDetection(repoId: string): Promise<string> {
    return call('start_detection', { repoId })
  }

  startLearning(req: StartLearning): Promise<StartedLearning> {
    return call('start_learning', { req })
  }

  listLearnings(): Promise<Learning[]> {
    return call('list_learnings')
  }

  getLearning(id: string): Promise<LearningDetail> {
    return call('get_learning', { id })
  }

  deleteLearning(id: string): Promise<void> {
    return call('delete_learning', { id })
  }

  setSectionDone(sectionId: string, done: boolean): Promise<LearningDetail> {
    return call('set_section_done', { sectionId, done })
  }

  moveSection(sectionId: string, direction: Direction): Promise<LearningDetail> {
    return call('move_section', { sectionId, direction })
  }

  removeSection(sectionId: string): Promise<LearningDetail> {
    return call('remove_section', { sectionId })
  }

  regeneratePlan(learningId: string): Promise<LearningDetail> {
    return call('regenerate_plan', { learningId })
  }

  reexploreLearning(learningId: string): Promise<string> {
    return call('reexplore_learning', { learningId })
  }

  startSection(sectionId: string): Promise<string> {
    return call('start_section', { sectionId })
  }

  dockerStatus(): Promise<DockerReport> {
    return call('docker_status')
  }

  proposeExercises(sectionId: string): Promise<Exercise[]> {
    return call('propose_exercises', { sectionId })
  }

  setSectionCodeExercises(sectionId: string, on: boolean): Promise<LearningDetail> {
    return call('set_section_code_exercises', { sectionId, on })
  }

  proposeQuiz(sectionId: string): Promise<QuizRound> {
    return call('propose_quiz', { sectionId })
  }

  quizRounds(sectionId: string): Promise<QuizRound[]> {
    return call('quiz_rounds', { sectionId })
  }

  finishQuiz(roundId: string, answers: number[]): Promise<QuizResult> {
    return call('finish_quiz', { roundId, answers })
  }

  startExercise(exerciseId: string): Promise<string> {
    return call('start_exercise', { exerciseId })
  }

  getExercise(id: string): Promise<ExerciseDetail> {
    return call('get_exercise', { id })
  }

  exerciseTree(id: string): Promise<FileNode[]> {
    return call('exercise_tree', { id })
  }

  readExerciseFile(id: string, path: string): Promise<FileContent> {
    return call('read_exercise_file', { id, path })
  }

  writeExerciseFile(id: string, path: string, text: string): Promise<FileContent> {
    return call('write_exercise_file', { id, path, text })
  }

  createExerciseDir(id: string, path: string): Promise<void> {
    return call('create_exercise_dir', { id, path })
  }

  renameExerciseEntry(id: string, from: string, to: string): Promise<void> {
    return call('rename_exercise_entry', { id, from, to })
  }

  deleteExerciseEntry(id: string, path: string): Promise<void> {
    return call('delete_exercise_entry', { id, path })
  }

  startRun(exerciseId: string): Promise<string> {
    return call('start_run', { exerciseId })
  }

  startCheck(exerciseId: string): Promise<string> {
    return call('start_check', { exerciseId })
  }

  startRebuild(exerciseId: string): Promise<string> {
    return call('start_rebuild', { exerciseId })
  }

  startHint(exerciseId: string, message: string): Promise<string> {
    return call('start_hint', { exerciseId, message })
  }

  startReview(exerciseId: string): Promise<string> {
    return call('start_review', { exerciseId })
  }

  markExercisePassed(exerciseId: string): Promise<Exercise> {
    return call('mark_exercise_passed', { exerciseId })
  }

  revealSolution(exerciseId: string): Promise<Exercise> {
    return call('reveal_solution', { exerciseId })
  }

  resetExercise(exerciseId: string): Promise<string | null> {
    return call('reset_exercise', { exerciseId })
  }

  deleteExercise(exerciseId: string): Promise<void> {
    return call('delete_exercise', { exerciseId })
  }

  envImagesUsage(): Promise<ImagesUsage> {
    return call('env_images_usage')
  }

  removeEnvImages(): Promise<number> {
    return call('remove_env_images')
  }

  openExerciseFolder(exerciseId: string): Promise<void> {
    return call('open_exercise_folder', { exerciseId })
  }

  addSectionConcepts(sectionId: string, names: string[], note: string | null): Promise<Concept[]> {
    return call('add_section_concepts', { sectionId, names, note })
  }

  addExerciseConcept(exerciseId: string): Promise<Concept> {
    return call('add_exercise_concept', { exerciseId })
  }

  acceptConcept(id: string): Promise<Concept> {
    return call('accept_concept', { id })
  }

  dismissConcept(id: string): Promise<Concept> {
    return call('dismiss_concept', { id })
  }

  updateConcept(id: string, name: string, note: string | null): Promise<Concept> {
    return call('update_concept', { id, name, note })
  }

  setConceptCards(id: string, cards: CardInput[]): Promise<Concept> {
    return call('set_concept_cards', { id, cards })
  }

  deleteConcept(id: string): Promise<void> {
    return call('delete_concept', { id })
  }

  restartConcept(id: string): Promise<Concept> {
    return call('restart_concept', { id })
  }

  gradeConcept(id: string, grade: Grade): Promise<Concept> {
    return call('grade_concept', { id, grade })
  }

  beginPracticeReview(id: string): Promise<string | null> {
    return call('begin_practice_review', { id })
  }

  listConcepts(): Promise<Concept[]> {
    return call('list_concepts')
  }

  dueConcepts(): Promise<Concept[]> {
    return call('due_concepts')
  }

  reviewSummary(): Promise<ReviewSummary> {
    return call('review_summary')
  }

  startConceptCards(id: string): Promise<string> {
    return call('start_concept_cards', { id })
  }

  listOperations(): Promise<Operation[]> {
    return call('list_operations')
  }

  cancelOperation(id: string): Promise<void> {
    return call('cancel_operation', { id })
  }

  /**
   * `listen` registra la escucha de forma asíncrona: si se cancela antes de
   * que termine, se deja de escuchar en cuanto resuelve, y nada de lo que
   * llegue entre medias se entrega.
   */
  subscribe(listener: (event: AppEvent) => void): () => void {
    let active = true
    const registered = listen<AppEvent>(APP_EVENT, (event) => {
      if (active) listener(event.payload)
    })
    registered.catch((error: unknown) => {
      console.error(`no se pudo escuchar ${APP_EVENT}`, error)
    })
    return () => {
      if (!active) return
      active = false
      registered.then(
        (unlisten) => unlisten(),
        () => {}, // Sin escucha registrada no hay nada que quitar.
      )
    }
  }

  /**
   * `onCloseRequested` de Tauri espera al handler y luego destruye la
   * ventana (necesita `core:window:allow-destroy`). `beforeunload` no sirve:
   * el webview no lo lanza al cerrar la ventana nativa y no espera a nada
   * asíncrono.
   */
  onWindowClose(handler: () => Promise<void>): () => void {
    let active = true
    const registered = getCurrentWindow().onCloseRequested(async () => {
      if (active) await handler()
    })
    registered.catch((error: unknown) => {
      console.error('no se pudo escuchar el cierre de la ventana', error)
    })
    return () => {
      if (!active) return
      active = false
      registered.then(
        (unlisten) => unlisten(),
        () => {}, // Sin escucha registrada no hay nada que quitar.
      )
    }
  }
}
