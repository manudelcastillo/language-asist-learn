import { describe, expect, test } from 'vitest'
import { AppError } from './client'
import { FakeClient, makeOperation, makeProfileInput, makeSettings } from './fakeClient'
import type { AppEvent, ProviderKind, StartLearning } from './types'

async function rejection(promise: Promise<unknown>): Promise<AppError> {
  const error = await promise.then(
    () => {
      throw new Error('se esperaba un rechazo')
    },
    (e: unknown) => e,
  )
  expect(error).toBeInstanceOf(AppError)
  return error as AppError
}

describe('FakeClient', () => {
  test('saveProfile y getProfile hacen el roundtrip', async () => {
    const client = new FakeClient()
    expect(await client.getProfile()).toBeNull()

    const input = makeProfileInput({
      knownLanguages: [{ name: '  Rust ', level: 'advanced' }],
      yearsExperience: 7,
    })
    const saved = await client.saveProfile(input)
    const loaded = await client.getProfile()

    expect(loaded).toEqual(saved)
    expect(loaded?.knownLanguages).toEqual([{ name: 'Rust', level: 'advanced' }])
    expect(loaded?.yearsExperience).toBe(7)
    expect(loaded?.id).toMatch(/^[0-9a-f-]{36}$/)
  })

  test('saveProfile conserva el id del perfil existente', async () => {
    const client = new FakeClient()
    const first = await client.saveProfile(makeProfileInput())
    const second = await client.saveProfile(makeProfileInput({ notes: 'otra' }))
    expect(second.id).toBe(first.id)
  })

  test('saveProfile valida como el core', async () => {
    const client = new FakeClient()
    const empty = await rejection(client.saveProfile(makeProfileInput({ knownLanguages: [] })))
    expect(empty.kind).toBe('invalidInput')
    const blank = await rejection(
      client.saveProfile(makeProfileInput({ knownLanguages: [{ name: '  ', level: 'beginner' }] })),
    )
    expect(blank.kind).toBe('invalidInput')
    expect(await client.getProfile()).toBeNull()
  })

  test('saveSettings y getSettings hacen el roundtrip sin compartir referencias', async () => {
    const client = new FakeClient()
    const settings = await client.getSettings()
    settings.uiLanguage = 'en'
    expect((await client.getSettings()).uiLanguage).toBe('es')

    await client.saveSettings(settings)
    settings.ai.model = 'mutado'
    const loaded = await client.getSettings()
    expect(loaded.uiLanguage).toBe('en')
    expect(loaded.ai.model).toBeNull()
  })

  test('failWith hace que el método rechace con ese error', async () => {
    const client = new FakeClient()
    client.failWith('getSettings', new AppError('db', 'disco roto'))
    const error = await rejection(client.getSettings())
    expect(error.kind).toBe('db')
    expect(error.message).toBe('disco roto')

    client.clearFailure('getSettings')
    await expect(client.getSettings()).resolves.toBeDefined()
  })

  test('API keys: guardar, consultar y borrar; Ollama no usa key', async () => {
    const client = new FakeClient()
    expect(await client.hasApiKey('anthropic')).toBe(false)
    await client.setApiKey('anthropic', ' sk-test ')
    expect(await client.hasApiKey('anthropic')).toBe(true)
    await client.deleteApiKey('anthropic')
    expect(await client.hasApiKey('anthropic')).toBe(false)

    expect((await rejection(client.setApiKey('openai', '   '))).kind).toBe('invalidInput')
    expect((await rejection(client.setApiKey('ollama', 'x'))).kind).toBe('invalidInput')
    expect(await client.hasApiKey('ollama')).toBe(false)
  })

  test('listModels exige key salvo en Ollama y usa los modelos configurados', async () => {
    const client = new FakeClient({ models: { ollama: [{ id: 'llama3', displayName: null }] } })
    const ai = (provider: ProviderKind) => ({ ...makeSettings().ai, provider })
    expect((await rejection(client.listModels(ai('anthropic')))).kind).toBe('missingApiKey')
    expect((await rejection(client.listModels(ai('anthropic'), '  '))).kind).toBe('missingApiKey')
    expect(await client.listModels(ai('ollama'))).toEqual([{ id: 'llama3', displayName: null }])

    // Una key pasada se usa sin guardarla.
    expect((await client.listModels(ai('anthropic'), 'sk')).map((m) => m.id)).toEqual([
      'claude-opus-5-5',
    ])
    expect(await client.hasApiKey('anthropic')).toBe(false)

    await client.setApiKey('anthropic', 'sk')
    expect((await client.listModels(ai('anthropic'))).map((m) => m.id)).toEqual(['claude-opus-5-5'])
  })

  test('testConnection comprueba el modelo efectivo de los ajustes recibidos', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk' } })
    const ai = makeSettings().ai
    expect(await client.testConnection(ai)).toEqual({ modelFound: true, modelsCount: 1 })
    expect(await client.testConnection({ ...ai, model: 'otro' })).toEqual({
      modelFound: false,
      modelsCount: 1,
    })
    // No usa ni modifica los ajustes guardados.
    expect(await client.getSettings()).toEqual(makeSettings())
  })
})

/** Un cliente que registra los eventos que emite. */
function recording(options?: ConstructorParameters<typeof FakeClient>[0]) {
  const client = new FakeClient(options)
  const events: AppEvent[] = []
  const unsubscribe = client.subscribe((event) => events.push(event))
  return { client, events, unsubscribe }
}

describe('FakeClient: repos', () => {
  test('addRepo crea el repo sin permiso y es idempotente por ruta', async () => {
    const client = new FakeClient()
    const repo = await client.addRepo('/home/ana/proyectos/tienda')
    expect(repo).toMatchObject({
      path: '/home/ana/proyectos/tienda',
      name: 'tienda',
      permissionGrantedAt: null,
      exclusions: [],
    })
    expect((await client.addRepo('/home/ana/proyectos/tienda')).id).toBe(repo.id)
    expect(await client.listRepos()).toEqual([repo])
    expect((await rejection(client.addRepo('  '))).kind).toBe('invalidInput')
  })

  test('permiso: conceder pone fecha y revocar la quita', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const granted = await client.grantRepoPermission(repo.id)
    expect(granted.permissionGrantedAt).toMatch(/^\d{4}-\d{2}-\d{2}T/)
    expect((await client.revokeRepoPermission(repo.id)).permissionGrantedAt).toBeNull()
    expect((await client.getRepo(repo.id)).permissionGrantedAt).toBeNull()
  })

  test('getRepo de un id desconocido es notFound', async () => {
    const client = new FakeClient()
    expect((await rejection(client.getRepo(crypto.randomUUID()))).kind).toBe('notFound')
  })

  test('removeRepo borra el repo y sus tecnologías; sus planes se quedan sin repo', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'tienda' })
    client.seedTechnologies(repo.id, [{ name: 'React' }])
    const learning = client.seedLearning({ technology: 'React', repoId: repo.id })
    expect(learning.repoName).toBe('tienda')

    await client.removeRepo(repo.id)

    expect(await client.listRepos()).toEqual([])
    expect(await client.listTechnologies(repo.id)).toEqual([])
    const [kept] = await client.listLearnings()
    expect(kept).toMatchObject({ id: learning.id, repoId: null, repoName: null })
  })

  test('exclusiones, lecturas y exclusiones por defecto', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    expect((await client.setRepoExclusions(repo.id, ['dist/'])).exclusions).toEqual(['dist/'])
    client.seedReads(repo.id, [{ path: 'src/a.ts', operation: 'read_file', readAt: 'x' }])
    expect(await client.repoReads(repo.id)).toEqual([
      { path: 'src/a.ts', operation: 'read_file', readAt: 'x' },
    ])
    expect(await client.defaultExclusions()).toContain('.env')
  })

  test('pickFolder devuelve la carpeta configurada o null', async () => {
    expect(await new FakeClient().pickFolder()).toBeNull()
    expect(await new FakeClient({ pickedFolder: '/tmp/repo' }).pickFolder()).toBe('/tmp/repo')
  })
})

describe('FakeClient: tecnologías', () => {
  test('addKeyword crea una tecnología del usuario confirmada; repetida la confirma', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const keyword = await client.addKeyword(repo.id, '  tokio ')
    expect(keyword).toMatchObject({
      name: 'tokio',
      origin: 'user',
      status: 'confirmed',
      kind: 'concept',
    })
    const [proposed] = client.seedTechnologies(repo.id, [{ name: 'Axum', status: 'discarded' }])
    expect((await client.addKeyword(repo.id, 'axum')).id).toBe(proposed.id)
    expect((await client.listTechnologies(repo.id)).map((t) => [t.name, t.status])).toEqual([
      ['tokio', 'confirmed'],
      ['Axum', 'confirmed'],
    ])
    expect((await rejection(client.addKeyword(repo.id, ' '))).kind).toBe('invalidInput')
  })

  test('setTechnologyStatus cambia el estado', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const [tech] = client.seedTechnologies(repo.id, [{ name: 'React' }])
    expect(tech.status).toBe('proposed')
    expect((await client.setTechnologyStatus(tech.id, 'discarded')).status).toBe('discarded')
  })
})

describe('FakeClient: operaciones', () => {
  test('grantRepoPermission → startDetection queda running; emit la termina', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo()
    await client.grantRepoPermission(repo.id)

    const id = await client.startDetection(repo.id)

    const [running] = await client.listOperations()
    expect(running).toMatchObject({ id, kind: 'detect', repoId: repo.id, status: 'running' })
    expect(events).toEqual([{ type: 'operation', ...running }])

    client.emit({ type: 'operation', ...running, status: 'done' })
    expect((await client.listOperations())[0].status).toBe('done')
  })

  test('startDetection sin permiso es invalidInput y no crea operación', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    expect((await rejection(client.startDetection(repo.id))).kind).toBe('invalidInput')
    expect(await client.listOperations()).toEqual([])
  })

  test('completeOperation de una detección emite done y fusiona las tecnologías', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    client.seedTechnologies(repo.id, [
      { name: 'Vue', origin: 'ai', status: 'proposed' },
      { name: 'Rust', origin: 'user', status: 'confirmed' },
    ])
    const id = await client.startDetection(repo.id)

    client.completeOperation(id, { technologies: [{ name: 'react' }, { name: 'Rust' }] })

    expect(events.at(-1)).toMatchObject({ type: 'operation', id, status: 'done' })
    const techs = await client.listTechnologies(repo.id)
    expect(techs.map((t) => [t.name, t.origin, t.status])).toEqual([
      ['Rust', 'user', 'confirmed'],
      ['react', 'ai', 'proposed'],
    ])
  })

  test('failOperation termina la operación con el error', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    client.failOperation(id, new AppError('ai.toolsUnsupported', 'sin herramientas'))
    expect(events.at(-1)).toMatchObject({
      id,
      status: 'failed',
      error: { kind: 'ai.toolsUnsupported', message: 'sin herramientas' },
    })
  })

  test('cancelOperation la termina cancelada; un id desconocido es notFound', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    await client.cancelOperation(id)
    expect(events.at(-1)).toMatchObject({ id, status: 'cancelled', error: null })
    expect((await rejection(client.cancelOperation(crypto.randomUUID()))).kind).toBe('notFound')
  })

  test('un evento de una operación terminada ya no la cambia', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    client.completeOperation(id)
    const [done] = await client.listOperations()
    client.emit({ type: 'operation', ...done, status: 'running' })
    expect((await client.listOperations())[0].status).toBe('done')
  })

  test('revocar el permiso o quitar el repo cancela sus operaciones', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    await client.revokeRepoPermission(repo.id)
    expect((await client.listOperations()).find((op) => op.id === id)?.status).toBe('cancelled')
  })

  test('la función de subscribe deja de recibir eventos', async () => {
    const { client, events, unsubscribe } = recording()
    unsubscribe()
    client.emit({ type: 'operation', ...makeOperation() })
    expect(events).toEqual([])
  })
})

describe('FakeClient: aprendizajes', () => {
  test('startLearning con palabra clave crea el plan al momento con 5 secciones', async () => {
    const client = new FakeClient({ settings: { uiLanguage: 'en' } })
    const started = await client.startLearning({ keyword: ' Rust ' })
    expect(started.operationId).toBeNull()
    const detail = await client.getLearning(started.learningId!)
    expect(detail).toMatchObject({
      technology: 'Rust',
      technologyId: null,
      repoId: null,
      language: 'en',
      hasRepoNotes: false,
      sectionsTotal: 5,
      sectionsDone: 0,
    })
    expect(detail.sections.map((s) => s.position)).toEqual([1, 2, 3, 4, 5])
    expect(detail.sections.every((s) => s.content === null && !s.done)).toBe(true)
    expect(await client.listOperations()).toEqual([])
  })

  test('startLearning valida que llegue exactamente una de las dos cosas', async () => {
    const client = new FakeClient()
    expect((await rejection(client.startLearning({ keyword: '  ' }))).kind).toBe('invalidInput')
    // El tipo ya lo impide; el core también lo rechaza.
    const both = { keyword: 'a', technologyId: crypto.randomUUID() } as unknown as StartLearning
    expect((await rejection(client.startLearning(both))).kind).toBe('invalidInput')
    expect(
      (await rejection(client.startLearning({ technologyId: crypto.randomUUID() }))).kind,
    ).toBe('notFound')
  })

  test('startLearning de una tecnología de un repo con permiso explora', async () => {
    const { client, events } = recording()
    const repo = client.seedRepo({ name: 'tienda', permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const [tech] = client.seedTechnologies(repo.id, [{ name: 'React' }])

    const started = await client.startLearning({ technologyId: tech.id })

    expect(started.learningId).toBeNull()
    const [op] = await client.listOperations()
    expect(op).toMatchObject({
      id: started.operationId,
      kind: 'explore',
      status: 'running',
      repoId: repo.id,
      technologyId: tech.id,
      learningId: null,
    })
    expect((await client.listTechnologies(repo.id))[0].status).toBe('confirmed')
    // Pedirla otra vez devuelve la misma exploración.
    expect(await client.startLearning({ technologyId: tech.id })).toEqual(started)

    client.completeOperation(op.id)

    const done = events.at(-1)
    expect(done).toMatchObject({ type: 'operation', id: op.id, status: 'done' })
    const learningId = done?.type === 'operation' ? done.learningId : null
    expect(learningId).toEqual(expect.any(String))
    const detail = await client.getLearning(learningId!)
    expect(detail).toMatchObject({
      technology: 'React',
      technologyId: tech.id,
      repoId: repo.id,
      repoName: 'tienda',
      hasRepoNotes: true,
      sectionsTotal: 5,
    })
    // Con el plan ya creado, devuelve el plan.
    expect(await client.startLearning({ technologyId: tech.id })).toEqual({
      learningId,
      operationId: null,
    })
  })

  test('startLearning de una tecnología de un repo sin permiso crea un plan directo', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const [tech] = client.seedTechnologies(repo.id, [{ name: 'React' }])
    const started = await client.startLearning({ technologyId: tech.id })
    expect(started.operationId).toBeNull()
    expect(await client.getLearning(started.learningId!)).toMatchObject({
      technologyId: tech.id,
      repoId: repo.id,
      hasRepoNotes: false,
    })
  })

  test('startSection crea una operación; completarla guarda el contenido', async () => {
    const { client, events } = recording()
    const learning = client.seedLearning({ technology: 'Rust' })
    const section = learning.sections[0]

    const id = await client.startSection(section.id)
    expect((await client.listOperations())[0]).toMatchObject({
      id,
      kind: 'section',
      status: 'running',
      learningId: learning.id,
      sectionId: section.id,
      progress: null,
    })
    expect((await rejection(client.startSection(section.id))).kind).toBe('invalidInput')

    client.completeOperation(id, { content: '# Hola' })

    expect(events.at(-1)).toMatchObject({ id, status: 'done' })
    expect((await client.getLearning(learning.id)).sections[0].content).toBe('# Hola')
  })

  test('secciones: marcar hecha, mover y quitar (no la última)', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'A' }, { title: 'B' }] })
    const [a, b] = learning.sections

    const done = await client.setSectionDone(a.id, true)
    expect(done.sectionsDone).toBe(1)

    const moved = await client.moveSection(b.id, 'up')
    expect(moved.sections.map((s) => [s.title, s.position])).toEqual([
      ['B', 1],
      ['A', 2],
    ])
    // Mover más allá del borde no cambia nada.
    expect((await client.moveSection(b.id, 'up')).sections[0].title).toBe('B')

    const removed = await client.removeSection(b.id)
    expect(removed.sections.map((s) => [s.title, s.position])).toEqual([['A', 1]])
    expect(removed.sectionsTotal).toBe(1)
    expect((await rejection(client.removeSection(a.id))).kind).toBe('invalidInput')
  })

  test('deleteLearning borra el plan y cancela sus operaciones', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning()
    const id = await client.startSection(learning.sections[0].id)
    await client.deleteLearning(learning.id)
    expect(await client.listLearnings()).toEqual([])
    expect((await rejection(client.getLearning(learning.id))).kind).toBe('notFound')
    expect((await client.listOperations())[0]).toMatchObject({ id, status: 'cancelled' })
  })

  test('regeneratePlan sustituye las secciones', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'Vieja' }] })
    const detail = await client.regeneratePlan(learning.id)
    expect(detail.sections).toHaveLength(5)
    expect(detail.sections.some((s) => s.title === 'Vieja')).toBe(false)
  })

  test('reexploreLearning exige permiso y lanza una exploración del plan', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo()
    const learning = client.seedLearning({ repoId: repo.id })
    expect((await rejection(client.reexploreLearning(learning.id))).kind).toBe('invalidInput')

    await client.grantRepoPermission(repo.id)
    const id = await client.reexploreLearning(learning.id)
    expect((await client.listOperations())[0]).toMatchObject({
      id,
      kind: 'explore',
      repoId: repo.id,
      learningId: learning.id,
    })
    client.completeOperation(id)
    expect(await client.getLearning(learning.id)).toMatchObject({ hasRepoNotes: true })
  })

  test('listLearnings ordena del más reciente al más antiguo', async () => {
    const client = new FakeClient()
    client.seedLearning({ technology: 'A', updatedAt: '2026-01-01T00:00:00Z' })
    client.seedLearning({ technology: 'B', updatedAt: '2026-02-01T00:00:00Z' })
    expect((await client.listLearnings()).map((l) => l.technology)).toEqual(['B', 'A'])
  })
})

describe('FakeClient: ejercicios', () => {
  test('seedExercise → startCheck → completeOperation: el intento queda y el ejercicio pasa', async () => {
    const { client, events } = recording()
    const exercise = client.seedExercise({ title: 'Suma' })
    expect(exercise).toMatchObject({ status: 'ready', kind: 'tested', envReady: true })

    const id = await client.startCheck(exercise.id)
    expect((await client.listOperations())[0]).toMatchObject({
      id,
      kind: 'check',
      status: 'running',
      exerciseId: exercise.id,
      learningId: exercise.learningId,
      sectionId: null,
    })

    client.completeOperation(id, { attempt: { passed: true, output: '3 passed' } })

    expect(events.at(-1)).toMatchObject({ type: 'operation', id, status: 'done' })
    const detail = await client.getExercise(exercise.id)
    expect(detail.status).toBe('passed')
    expect(detail.attempts).toEqual([
      expect.objectContaining({ kind: 'check', passed: true, exitCode: 0, output: '3 passed' }),
    ])
    const learning = await client.getLearning(exercise.learningId)
    expect(learning.exercises.find((e) => e.id === exercise.id)?.status).toBe('passed')
  })

  test('un check que no pasa deja el ejercicio listo; el intento más reciente va primero', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise()
    const run = await client.startRun(exercise.id)
    client.completeOperation(run, { attempt: { output: 'hola' } })
    const check = await client.startCheck(exercise.id)
    client.completeOperation(check, { attempt: { passed: false, exitCode: 1 } })
    const detail = await client.getExercise(exercise.id)
    expect(detail.status).toBe('ready')
    expect(detail.attempts.map((a) => [a.kind, a.passed])).toEqual([
      ['check', false],
      ['run', null],
    ])
  })

  test('las operaciones de práctica exigen ejercicio preparado, su tipo y entorno, y Docker', async () => {
    const client = new FakeClient()
    const outlined = client.seedExercise({ status: 'outlined' })
    expect((await rejection(client.startRun(outlined.id))).kind).toBe('invalidInput')
    const reviewOnly = client.seedExercise({ kind: 'reviewOnly', canRun: false, envReady: false })
    expect((await rejection(client.startCheck(reviewOnly.id))).kind).toBe('invalidInput')
    expect((await rejection(client.startRebuild(reviewOnly.id))).kind).toBe('invalidInput')
    const noRun = client.seedExercise({ canRun: false })
    expect((await rejection(client.startRun(noRun.id))).kind).toBe('invalidInput')
    const noEnv = client.seedExercise({ envReady: false })
    expect((await rejection(client.startCheck(noEnv.id))).kind).toBe('invalidInput')
    // Reconstruir es justo para un entorno que no está listo.
    const rebuild = await client.startRebuild(noEnv.id)
    expect((await client.listOperations()).at(-1)).toMatchObject({ id: rebuild, kind: 'prepare' })
    client.completeOperation(rebuild)
    expect((await client.getExercise(noEnv.id)).envReady).toBe(true)

    client.setDocker({ state: 'notRunning', commands: ['sudo systemctl enable --now docker'] })
    expect(await client.dockerStatus()).toEqual({
      state: 'notRunning',
      commands: ['sudo systemctl enable --now docker'],
    })
    const ready = client.seedExercise()
    const error = await rejection(client.startCheck(ready.id))
    expect(error.kind).toBe('dockerUnavailable')
    // Pistas y revisiones no necesitan Docker.
    await client.startReview(ready.id)
  })

  test('startExercise prepara un ejercicio sin preparar y completarlo lo deja listo', async () => {
    const { client, events } = recording()
    const exercise = client.seedExercise({ status: 'outlined' })
    expect(exercise).toMatchObject({ statement: null, kind: null, workspacePath: null })
    expect((await rejection(client.exerciseTree(exercise.id))).kind).toBe('invalidInput')

    const id = await client.startExercise(exercise.id)
    expect((await rejection(client.startExercise(exercise.id))).kind).toBe('invalidInput')
    client.updateOperation(id, { stage: 'pullingImage', percent: 40 })
    expect(events.at(-1)).toMatchObject({ id, status: 'running', stage: 'pullingImage', percent: 40 })

    client.completeOperation(id, {
      prepare: { statement: '# Suma', files: { 'src/suma.py': 'def suma(): ...\n' } },
    })

    const detail = await client.getExercise(exercise.id)
    expect(detail).toMatchObject({
      status: 'ready',
      kind: 'tested',
      statement: '# Suma',
      canRun: true,
      envReady: true,
    })
    expect(detail.workspacePath).toEqual(expect.any(String))
    expect((await client.exerciseTree(exercise.id)).map((n) => n.path)).toEqual([
      'src',
      'src/suma.py',
      'README.md',
    ])
    expect((await rejection(client.startExercise(exercise.id))).kind).toBe('invalidInput')
  })

  test('startExercise exige Docker listo', async () => {
    const client = new FakeClient()
    client.setDocker({ state: 'notInstalled', commands: [] })
    const exercise = client.seedExercise({ status: 'failed', note: 'falló' })
    expect((await rejection(client.startExercise(exercise.id))).kind).toBe('dockerUnavailable')
  })

  test('una preparación que no se verifica deja el ejercicio failed con la nota', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ status: 'outlined' })
    const id = await client.startExercise(exercise.id)
    client.failOperation(id, { kind: 'exerciseUnverifiable', message: 'los tests no fallan' })
    expect(await client.getExercise(exercise.id)).toMatchObject({
      status: 'failed',
      note: 'los tests no fallan',
    })
    // Se puede volver a intentar.
    await client.startExercise(exercise.id)
  })

  test('proposeExercises exige contenido y añade tres esquemas de dificultad creciente', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({
      sections: [{ title: 'Sin contenido' }, { title: 'Con contenido', content: '# Hola' }],
    })
    const [empty, full] = learning.sections
    expect((await rejection(client.proposeExercises(empty.id))).kind).toBe('invalidInput')

    const first = await client.proposeExercises(full.id)
    expect(first.map((e) => [e.difficulty, e.status, e.position, e.sectionId])).toEqual([
      ['easy', 'outlined', 1, full.id],
      ['medium', 'outlined', 2, full.id],
      ['hard', 'outlined', 3, full.id],
    ])
    const more = await client.proposeExercises(full.id)
    expect(more.map((e) => e.position)).toEqual([4, 5, 6])
    expect((await client.getLearning(learning.id)).exercises).toHaveLength(6)
  })

  test('archivos: árbol, leer, escribir y un cambio externo cambian modifiedAt', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({
      statement: '# Enunciado',
      files: { 'src/main.py': 'print(1)\n', 'src/lib/util.py': '', 'setup.cfg': 'x' },
    })
    expect(await client.exerciseTree(exercise.id)).toEqual([
      { path: 'src', kind: 'dir', size: null },
      { path: 'src/lib', kind: 'dir', size: null },
      { path: 'src/lib/util.py', kind: 'file', size: 0 },
      { path: 'src/main.py', kind: 'file', size: 9 },
      { path: 'README.md', kind: 'file', size: 11 },
      { path: 'setup.cfg', kind: 'file', size: 1 },
    ])

    const read = await client.readExerciseFile(exercise.id, 'src/main.py')
    expect(read.text).toBe('print(1)\n')
    const written = await client.writeExerciseFile(exercise.id, 'src/main.py', 'print(2)\n')
    expect(written).toMatchObject({ path: 'src/main.py', text: 'print(2)\n' })
    expect(written.modifiedAt).not.toBe(read.modifiedAt)

    client.touchFile(exercise.id, 'src/main.py', 'print(3)\n')
    const touched = await client.readExerciseFile(exercise.id, 'src/main.py')
    expect(touched.text).toBe('print(3)\n')
    expect(touched.modifiedAt).not.toBe(written.modifiedAt)

    // Escribir crea las carpetas que falten.
    await client.writeExerciseFile(exercise.id, 'nuevo/dentro/a.txt', 'a')
    expect((await client.exerciseTree(exercise.id)).map((n) => n.path)).toContain('nuevo/dentro')
  })

  test('revealSolution copia la solución a _solucion/ y resetExercise guarda una copia', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({
      statement: '# E',
      files: { 'main.py': 'inicio' },
      solution: { 'main.py': 'resuelto' },
    })
    const revealed = await client.revealSolution(exercise.id)
    expect(revealed.solutionRevealed).toBe(true)
    expect((await client.readExerciseFile(exercise.id, '_solucion/main.py')).text).toBe('resuelto')

    await client.writeExerciseFile(exercise.id, 'main.py', 'mío')
    await client.writeExerciseFile(exercise.id, 'extra.py', 'otro')
    const backup = await client.resetExercise(exercise.id)
    expect(backup).toMatch(/^_copia-\d{8}-\d{6}$/)
    expect((await client.readExerciseFile(exercise.id, 'main.py')).text).toBe('inicio')
    expect((await client.readExerciseFile(exercise.id, `${backup}/main.py`)).text).toBe('mío')
    expect((await client.readExerciseFile(exercise.id, `${backup}/extra.py`)).text).toBe('otro')
    expect((await client.readExerciseFile(exercise.id, '_solucion/main.py')).text).toBe('resuelto')
    const paths = (await client.exerciseTree(exercise.id)).map((n) => n.path)
    expect(paths).not.toContain('extra.py')

    // No mientras corre una comprobación.
    await client.startCheck(exercise.id)
    expect((await rejection(client.resetExercise(exercise.id))).kind).toBe('invalidInput')
  })

  test('pistas y revisiones: mensajes, revisión y marcar como superado', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ kind: 'reviewOnly', canRun: false, envReady: false })
    expect((await rejection(client.startHint(exercise.id, '   '))).kind).toBe('invalidInput')
    expect((await rejection(client.markExercisePassed(exercise.id))).kind).toBe('invalidInput')

    const hint = await client.startHint(exercise.id, ' ¿Cómo empiezo? ')
    expect((await client.getExercise(exercise.id)).messages).toEqual([
      expect.objectContaining({ role: 'user', content: '¿Cómo empiezo?' }),
    ])
    client.completeOperation(hint, { content: 'Mira la función suma.' })
    const review = await client.startReview(exercise.id)
    client.completeOperation(review, { content: 'Bien hecho.' })

    const detail = await client.getExercise(exercise.id)
    expect(detail.messages.map((m) => [m.role, m.content])).toEqual([
      ['user', '¿Cómo empiezo?'],
      ['assistant', 'Mira la función suma.'],
    ])
    expect(detail.review?.content).toBe('Bien hecho.')
    expect((await client.markExercisePassed(exercise.id)).status).toBe('passed')
    expect(
      (await rejection(client.markExercisePassed(client.seedExercise().id))).kind,
    ).toBe('invalidInput')
  })

  test('deleteExercise lo quita del plan y cancela sus operaciones; deleteLearning borra los suyos', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise()
    const other = client.seedExercise({ learningId: exercise.learningId })
    const op = await client.startCheck(exercise.id)

    await client.deleteExercise(exercise.id)
    expect((await client.listOperations())[0]).toMatchObject({ id: op, status: 'cancelled' })
    expect((await rejection(client.getExercise(exercise.id))).kind).toBe('notFound')
    expect((await client.getLearning(exercise.learningId)).exercises.map((e) => e.id)).toEqual([
      other.id,
    ])

    await client.deleteLearning(exercise.learningId)
    expect((await rejection(client.getExercise(other.id))).kind).toBe('notFound')
  })

  test('deleteExercise: el concepto activo pasa a teórico y los sugeridos y descartados se borran', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise()
    const active = client.seedConcept({ exerciseId: exercise.id, reviewStartedAt: '2026-12-01T10:00:00Z' })
    const suggested = client.seedConcept({ exerciseId: exercise.id, status: 'suggested' })
    const dismissed = client.seedConcept({ exerciseId: exercise.id, status: 'dismissed' })
    const other = client.seedConcept({ exerciseId: null })

    await client.deleteExercise(exercise.id)
    const ids = (await client.listConcepts()).map((c) => c.id)
    expect(ids).toContain(active.id)
    expect(ids).toContain(other.id)
    expect(ids).not.toContain(suggested.id)
    expect(ids).not.toContain(dismissed.id)
    expect((await client.listConcepts()).find((c) => c.id === active.id)).toMatchObject({
      kind: 'theory',
      exerciseId: null,
      exerciseTitle: null,
      reviewStartedAt: null,
    })
  })

  test('entornos: uso, borrado (deja envReady a false) y sin Docker', async () => {
    const client = new FakeClient()
    const a = client.seedExercise()
    client.seedExercise({ envReady: false })
    expect((await client.envImagesUsage()).count).toBe(1)
    expect(await client.removeEnvImages()).toBe(1)
    expect((await client.getExercise(a.id)).envReady).toBe(false)
    expect(await client.envImagesUsage()).toEqual({ count: 0, bytes: 0 })

    client.setDocker({ state: 'permissionDenied', commands: [] })
    expect((await rejection(client.removeEnvImages())).kind).toBe('dockerUnavailable')
    expect(await client.envImagesUsage()).toEqual({ count: 0, bytes: 0 })
  })

  test('openExerciseFolder exige un ejercicio preparado', async () => {
    const client = new FakeClient()
    await client.openExerciseFolder(client.seedExercise().id)
    const outlined = client.seedExercise({ status: 'outlined' })
    expect((await rejection(client.openExerciseFolder(outlined.id))).kind).toBe('invalidInput')
  })
})

describe('FakeClient: repaso', () => {
  function setup() {
    const client = new FakeClient()
    const learning = client.seedLearning()
    return { client, learning, section: learning.sections[0] }
  }

  test('addSectionConcepts lanza las tarjetas de los creados, no de los repetidos', async () => {
    const { client, section } = setup()
    const [concept] = await client.addSectionConcepts(section.id, ['Índices'], null)
    const ops = await client.listOperations()
    expect(ops).toHaveLength(1)
    expect(ops[0]).toMatchObject({ kind: 'cards', conceptId: concept.id, status: 'running' })
    expect(ops[0].learningId).toBe(concept.learningId)

    await client.addSectionConcepts(section.id, ['Índices'], null)
    expect(await client.listOperations()).toHaveLength(1)
  })

  test('las tarjetas: completeOperation las guarda', async () => {
    const { client, section } = setup()
    const [concept] = await client.addSectionConcepts(section.id, ['Índices'], null)
    const [running] = await client.listOperations()

    client.completeOperation(running.id)
    const [loaded] = await client.listConcepts()
    expect(loaded.cards.map((c) => c.position)).toEqual([1, 2])
    expect(loaded.cards).toHaveLength(2)
    expect((await client.listOperations())[0].status).toBe('done')

    // Ya con tarjetas: se pueden volver a pedir a mano.
    await client.startConceptCards(concept.id)
  })
})

describe('FakeClient: práctica con preguntas', () => {
  async function roundOf(client: FakeClient) {
    const { sections } = client.seedLearning({ sections: [{ content: 'Texto' }] })
    return client.proposeQuiz(sections[0].id)
  }

  test('proposeQuiz crea una ronda de 5 preguntas y quizRounds la devuelve', async () => {
    const client = new FakeClient()
    const round = await roundOf(client)
    expect(round.questions.map((q) => q.options.length)).toEqual([3, 4, 5, 3, 4])
    expect(await client.quizRounds(round.sectionId)).toEqual([round])
  })
})
