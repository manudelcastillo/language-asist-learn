import { invoke } from '@tauri-apps/api/core'
import { listen, type Event } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, test, vi } from 'vitest'
import { AppError, type ApiClient } from './client'
import { makeOperation, makeProfileInput, makeSettings } from './fakeClient'
import { TauriClient } from './tauriClient'
import type { AppEvent } from './types'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))
const onCloseRequestedMock = vi.fn()
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ onCloseRequested: onCloseRequestedMock }),
}))

const invokeMock = vi.mocked(invoke)
const listenMock = vi.mocked(listen)

const ID = '11111111-1111-4111-8111-111111111111'

/** Cada método nuevo, con su comando y los argumentos que espera Rust. */
const COMMAND_CASES: [string, (client: ApiClient) => Promise<unknown>, string, unknown][] = [
  ['addRepo', (c) => c.addRepo('/r'), 'add_repo', { path: '/r' }],
  ['listRepos', (c) => c.listRepos(), 'list_repos', undefined],
  ['getRepo', (c) => c.getRepo(ID), 'get_repo', { id: ID }],
  ['removeRepo', (c) => c.removeRepo(ID), 'remove_repo', { id: ID }],
  ['grantRepoPermission', (c) => c.grantRepoPermission(ID), 'grant_repo_permission', { id: ID }],
  [
    'revokeRepoPermission',
    (c) => c.revokeRepoPermission(ID),
    'revoke_repo_permission',
    { id: ID },
  ],
  [
    'setRepoExclusions',
    (c) => c.setRepoExclusions(ID, ['dist/']),
    'set_repo_exclusions',
    { id: ID, exclusions: ['dist/'] },
  ],
  ['repoReads', (c) => c.repoReads(ID), 'repo_reads', { id: ID }],
  ['defaultExclusions', (c) => c.defaultExclusions(), 'default_exclusions', undefined],
  ['listTechnologies', (c) => c.listTechnologies(ID), 'list_technologies', { repoId: ID }],
  ['addKeyword', (c) => c.addKeyword(ID, 'tokio'), 'add_keyword', { repoId: ID, name: 'tokio' }],
  [
    'setTechnologyStatus',
    (c) => c.setTechnologyStatus(ID, 'discarded'),
    'set_technology_status',
    { id: ID, status: 'discarded' },
  ],
  ['startDetection', (c) => c.startDetection(ID), 'start_detection', { repoId: ID }],
  [
    'startLearning',
    (c) => c.startLearning({ keyword: 'Rust' }),
    'start_learning',
    { req: { keyword: 'Rust' } },
  ],
  ['listLearnings', (c) => c.listLearnings(), 'list_learnings', undefined],
  ['getLearning', (c) => c.getLearning(ID), 'get_learning', { id: ID }],
  ['deleteLearning', (c) => c.deleteLearning(ID), 'delete_learning', { id: ID }],
  [
    'setSectionDone',
    (c) => c.setSectionDone(ID, true),
    'set_section_done',
    { sectionId: ID, done: true },
  ],
  [
    'moveSection',
    (c) => c.moveSection(ID, 'down'),
    'move_section',
    { sectionId: ID, direction: 'down' },
  ],
  ['removeSection', (c) => c.removeSection(ID), 'remove_section', { sectionId: ID }],
  ['regeneratePlan', (c) => c.regeneratePlan(ID), 'regenerate_plan', { learningId: ID }],
  [
    'reexploreLearning',
    (c) => c.reexploreLearning(ID),
    'reexplore_learning',
    { learningId: ID },
  ],
  ['startSection', (c) => c.startSection(ID), 'start_section', { sectionId: ID }],
  ['listOperations', (c) => c.listOperations(), 'list_operations', undefined],
  ['cancelOperation', (c) => c.cancelOperation(ID), 'cancel_operation', { id: ID }],
  ['pickFolder', (c) => c.pickFolder(), 'pick_folder', undefined],
  // --- Ejercicios ---
  ['dockerStatus', (c) => c.dockerStatus(), 'docker_status', undefined],
  ['proposeExercises', (c) => c.proposeExercises(ID), 'propose_exercises', { sectionId: ID }],
  [
    'setSectionCodeExercises',
    (c) => c.setSectionCodeExercises(ID, true),
    'set_section_code_exercises',
    { sectionId: ID, on: true },
  ],
  ['proposeQuiz', (c) => c.proposeQuiz(ID), 'propose_quiz', { sectionId: ID }],
  ['quizRounds', (c) => c.quizRounds(ID), 'quiz_rounds', { sectionId: ID }],
  ['finishQuiz', (c) => c.finishQuiz(ID, [0, 1]), 'finish_quiz', { roundId: ID, answers: [0, 1] }],
  ['startExercise', (c) => c.startExercise(ID), 'start_exercise', { exerciseId: ID }],
  ['getExercise', (c) => c.getExercise(ID), 'get_exercise', { id: ID }],
  ['exerciseTree', (c) => c.exerciseTree(ID), 'exercise_tree', { id: ID }],
  [
    'readExerciseFile',
    (c) => c.readExerciseFile(ID, 'src/main.py'),
    'read_exercise_file',
    { id: ID, path: 'src/main.py' },
  ],
  [
    'writeExerciseFile',
    (c) => c.writeExerciseFile(ID, 'src/main.py', 'print(1)'),
    'write_exercise_file',
    { id: ID, path: 'src/main.py', text: 'print(1)' },
  ],
  [
    'createExerciseDir',
    (c) => c.createExerciseDir(ID, 'src/util'),
    'create_exercise_dir',
    { id: ID, path: 'src/util' },
  ],
  [
    'renameExerciseEntry',
    (c) => c.renameExerciseEntry(ID, 'a.py', 'b.py'),
    'rename_exercise_entry',
    { id: ID, from: 'a.py', to: 'b.py' },
  ],
  [
    'deleteExerciseEntry',
    (c) => c.deleteExerciseEntry(ID, 'a.py'),
    'delete_exercise_entry',
    { id: ID, path: 'a.py' },
  ],
  ['startRun', (c) => c.startRun(ID), 'start_run', { exerciseId: ID }],
  ['startCheck', (c) => c.startCheck(ID), 'start_check', { exerciseId: ID }],
  ['startRebuild', (c) => c.startRebuild(ID), 'start_rebuild', { exerciseId: ID }],
  [
    'startHint',
    (c) => c.startHint(ID, '¿Por dónde empiezo?'),
    'start_hint',
    { exerciseId: ID, message: '¿Por dónde empiezo?' },
  ],
  ['startReview', (c) => c.startReview(ID), 'start_review', { exerciseId: ID }],
  [
    'markExercisePassed',
    (c) => c.markExercisePassed(ID),
    'mark_exercise_passed',
    { exerciseId: ID },
  ],
  ['revealSolution', (c) => c.revealSolution(ID), 'reveal_solution', { exerciseId: ID }],
  ['resetExercise', (c) => c.resetExercise(ID), 'reset_exercise', { exerciseId: ID }],
  ['deleteExercise', (c) => c.deleteExercise(ID), 'delete_exercise', { exerciseId: ID }],
  ['envImagesUsage', (c) => c.envImagesUsage(), 'env_images_usage', undefined],
  ['removeEnvImages', (c) => c.removeEnvImages(), 'remove_env_images', undefined],
  [
    'openExerciseFolder',
    (c) => c.openExerciseFolder(ID),
    'open_exercise_folder',
    { exerciseId: ID },
  ],
  [
    'addSectionConcepts',
    (c) => c.addSectionConcepts(ID, ['Índices'], 'nota'),
    'add_section_concepts',
    { sectionId: ID, names: ['Índices'], note: 'nota' },
  ],
  [
    'addExerciseConcept',
    (c) => c.addExerciseConcept(ID),
    'add_exercise_concept',
    { exerciseId: ID },
  ],
  ['acceptConcept', (c) => c.acceptConcept(ID), 'accept_concept', { id: ID }],
  ['dismissConcept', (c) => c.dismissConcept(ID), 'dismiss_concept', { id: ID }],
  [
    'updateConcept',
    (c) => c.updateConcept(ID, 'Nombre', null),
    'update_concept',
    { id: ID, name: 'Nombre', note: null },
  ],
  [
    'setConceptCards',
    (c) => c.setConceptCards(ID, [{ question: 'p', answer: 'r' }]),
    'set_concept_cards',
    { id: ID, cards: [{ question: 'p', answer: 'r' }] },
  ],
  ['deleteConcept', (c) => c.deleteConcept(ID), 'delete_concept', { id: ID }],
  ['restartConcept', (c) => c.restartConcept(ID), 'restart_concept', { id: ID }],
  [
    'gradeConcept',
    (c) => c.gradeConcept(ID, 'good'),
    'grade_concept',
    { id: ID, grade: 'good' },
  ],
  [
    'beginPracticeReview',
    (c) => c.beginPracticeReview(ID),
    'begin_practice_review',
    { id: ID },
  ],
  ['listConcepts', (c) => c.listConcepts(), 'list_concepts', undefined],
  ['dueConcepts', (c) => c.dueConcepts(), 'due_concepts', undefined],
  ['reviewSummary', (c) => c.reviewSummary(), 'review_summary', undefined],
  [
    'startConceptCards',
    (c) => c.startConceptCards(ID),
    'start_concept_cards',
    { id: ID },
  ],
]

describe('TauriClient', () => {
  beforeEach(() => {
    listenMock.mockReset()
    invokeMock.mockReset()
    invokeMock.mockResolvedValue(undefined)
  })

  test('cada método llama a su comando con los argumentos de Rust', async () => {
    const client = new TauriClient()
    const settings = makeSettings()
    const input = makeProfileInput()

    await client.getSettings()
    await client.saveSettings(settings)
    await client.getProfile()
    await client.saveProfile(input)
    await client.setApiKey('openai', 'sk')
    await client.hasApiKey('anthropic')
    await client.deleteApiKey('anthropic')
    await client.listModels(settings.ai)
    await client.testConnection(settings.ai, 'sk-form')

    expect(invokeMock.mock.calls).toEqual([
      ['get_settings', undefined],
      ['save_settings', { settings }],
      ['get_profile', undefined],
      ['save_profile', { input }],
      ['set_api_key', { provider: 'openai', key: 'sk' }],
      ['has_api_key', { provider: 'anthropic' }],
      ['delete_api_key', { provider: 'anthropic' }],
      ['list_models', { ai: settings.ai, apiKey: null }],
      ['test_connection', { ai: settings.ai, apiKey: 'sk-form' }],
    ])
  })

  test.each(COMMAND_CASES)('%s invoca su comando', async (_name, run, command, args) => {
    await run(new TauriClient())
    expect(invokeMock.mock.calls).toEqual([[command, args]])
  })

  test('startLearning con tecnología la manda como technologyId', async () => {
    await new TauriClient().startLearning({ technologyId: ID })
    expect(invokeMock).toHaveBeenCalledWith('start_learning', { req: { technologyId: ID } })
  })

  test('subscribe escucha app-event y su retorno deja de escuchar', async () => {
    const unlisten = vi.fn()
    listenMock.mockResolvedValue(unlisten)
    const received: AppEvent[] = []
    const unsubscribe = new TauriClient().subscribe((event) => received.push(event))

    expect(listenMock).toHaveBeenCalledWith('app-event', expect.any(Function))
    const handler = listenMock.mock.calls[0][1] as (event: Event<AppEvent>) => void
    const payload: AppEvent = { type: 'operation', ...makeOperation() }
    handler({ event: 'app-event', id: 1, payload })
    expect(received).toEqual([payload])

    unsubscribe()
    await vi.waitFor(() => expect(unlisten).toHaveBeenCalledTimes(1))
    handler({ event: 'app-event', id: 2, payload })
    expect(received).toEqual([payload])
  })

  test('cancelar antes de que listen resuelva también deja de escuchar', async () => {
    const unlisten = vi.fn()
    let resolveListen: (fn: () => void) => void = () => {}
    listenMock.mockReturnValue(
      new Promise((resolve) => {
        resolveListen = resolve
      }),
    )
    const received: AppEvent[] = []
    const unsubscribe = new TauriClient().subscribe((event) => received.push(event))
    const handler = listenMock.mock.calls[0][1] as (event: Event<AppEvent>) => void

    unsubscribe()
    handler({ event: 'app-event', id: 1, payload: { type: 'operation', ...makeOperation() } })
    resolveListen(unlisten)

    await vi.waitFor(() => expect(unlisten).toHaveBeenCalledTimes(1))
    expect(received).toEqual([])
  })

  test('onWindowClose espera al handler antes de dejar cerrar y su retorno deja de escuchar', async () => {
    const unlisten = vi.fn()
    onCloseRequestedMock.mockResolvedValue(unlisten)
    let finish: () => void = () => {}
    const handler = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)))
    const stop = new TauriClient().onWindowClose(handler)
    expect(onCloseRequestedMock).toHaveBeenCalledTimes(1)
    const tauriHandler = onCloseRequestedMock.mock.calls[0][0] as (event: unknown) => Promise<void>
    let done = false
    void tauriHandler({}).then(() => (done = true))
    await Promise.resolve()
    expect(handler).toHaveBeenCalledTimes(1)
    expect(done).toBe(false)
    finish()
    await vi.waitFor(() => expect(done).toBe(true))

    stop()
    await vi.waitFor(() => expect(unlisten).toHaveBeenCalledTimes(1))
    await tauriHandler({})
    expect(handler).toHaveBeenCalledTimes(1)
  })

  test('devuelve el resultado del comando', async () => {
    invokeMock.mockResolvedValue(true)
    expect(await new TauriClient().hasApiKey('anthropic')).toBe(true)
  })

  test('convierte el {kind, message} rechazado en AppError', async () => {
    invokeMock.mockRejectedValue({ kind: 'ai.auth', message: 'clave rechazada' })
    const error = await new TauriClient().testConnection(makeSettings().ai).catch((e: unknown) => e)
    expect(error).toBeInstanceOf(AppError)
    expect(error).toMatchObject({ kind: 'ai.auth', message: 'clave rechazada' })
  })

  test('un rechazo sin forma conocida se convierte en AppError "unknown"', async () => {
    invokeMock.mockRejectedValue('comando no encontrado')
    const error = await new TauriClient().getSettings().catch((e: unknown) => e)
    expect(error).toBeInstanceOf(AppError)
    expect(error).toMatchObject({ kind: 'unknown', message: 'comando no encontrado' })
  })
})
