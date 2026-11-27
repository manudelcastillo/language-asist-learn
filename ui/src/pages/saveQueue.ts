/**
 * Guardados por archivo: el autoguardado (un temporizador por ruta) y una
 * cola que no deja dos escrituras de la misma ruta a la vez. Pedir un
 * guardado con otro en curso lo pone detrás; pedir más mientras espera no
 * añade otro (el que espera escribe lo último cuando le toca).
 */
export class SaveQueue {
  private readonly timers = new Map<string, ReturnType<typeof setTimeout>>()
  /** Último guardado pedido de cada ruta (en curso o en cola tras otro). */
  private readonly chains = new Map<string, Promise<boolean>>()
  private readonly queued = new Set<string>()
  /** Escrituras empezadas por ruta (ver `generation`). */
  private readonly started = new Map<string, number>()
  private readonly write: (path: string, force: boolean) => Promise<boolean>
  private readonly delayMs: number

  /**
   * `write` escribe lo que haya en ese momento (con `force`, aunque no toque
   * guardarlo solo) y dice si ha quedado guardado; no debe rechazar.
   */
  constructor(write: (path: string, force: boolean) => Promise<boolean>, delayMs: number) {
    this.write = write
    this.delayMs = delayMs
  }

  /** Guarda pasado `delayMs` desde la última llamada para `path`. */
  schedule(path: string): void {
    this.cancel(path)
    this.timers.set(
      path,
      setTimeout(() => {
        this.timers.delete(path)
        void this.save(path)
      }, this.delayMs),
    )
  }

  /** Quita el autoguardado pendiente de `path` (no el que ya está escribiendo). */
  cancel(path: string): void {
    clearTimeout(this.timers.get(path))
    this.timers.delete(path)
  }

  /** Guarda ya, tras el guardado en curso de `path` si lo hay. */
  save(path: string, force = false): Promise<boolean> {
    this.cancel(path)
    const pending = this.chains.get(path)
    if (pending && this.queued.has(path)) return pending
    this.queued.add(path)
    const next = (pending ?? Promise.resolve(true)).then(() => {
      this.queued.delete(path)
      this.started.set(path, this.generation(path) + 1)
      return this.write(path, force)
    })
    this.chains.set(path, next)
    void next.then(() => {
      if (this.chains.get(path) === next) this.chains.delete(path)
    })
    return next
  }

  /** Termina cuando acaban los guardados pedidos de `path`. */
  settled(path: string): Promise<unknown> {
    return this.chains.get(path) ?? Promise.resolve()
  }

  /** Hay un guardado de `path` pendiente, en curso o en cola. */
  busy(path: string): boolean {
    return this.timers.has(path) || this.chains.has(path)
  }

  /** Hay una escritura de `path` en curso o en cola (sin contar el temporizador). */
  writing(path: string): boolean {
    return this.chains.has(path)
  }

  /**
   * Crece cada vez que empieza una escritura de `path`. Quien lee el disco la
   * anota antes de leer: si ha cambiado al llegar la respuesta, lo leído
   * puede ser anterior a lo que se acaba de guardar y no vale.
   */
  generation(path: string): number {
    return this.started.get(path) ?? 0
  }
}
