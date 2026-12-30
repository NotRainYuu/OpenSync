/** 把声音调快调慢、调高调低。不花钱，在自己的服务器上算，一边来一边出 */

/** 一次搬这么多格（24 kHz 下 10 毫秒），前后各搭一段接起来 */
const HOP = 240
/** 为了接得顺，最多前后挪这么多 */
const SEEK = 200

/** speed：说多快。pitch：高几个半音。两个都不变时原样放过去 */
export class Shape {
  private plain: boolean
  /** 拉长多少：调高以后会变短，要先拉长 */
  private step: number
  private ratio: number
  private in = new Float32Array(0)
  /** 下一段从 in 的哪里取 */
  private at = 0
  /** 上一段的后半截，等着和下一段叠起来 */
  private tail?: Float32Array
  /** 换音高时读到哪里了，和上一格的最后一个点 */
  private pos = 0
  private left = new Float32Array(0)
  /** 半个采样，留到下一次 */
  private odd = Buffer.alloc(0)
  constructor(speed: number, pitch: number) {
    this.ratio = 2 ** (pitch / 12)
    this.step = (HOP * speed) / this.ratio
    this.plain = Math.abs(speed - 1) < 0.01 && Math.abs(pitch) < 0.05
  }
  feed(pcm: Buffer): Buffer {
    if (this.plain) return pcm
    const all = this.odd.length ? Buffer.concat([this.odd, pcm]) : pcm
    const n = all.length >> 1
    this.odd = Buffer.from(all.subarray(n * 2))
    const more = new Float32Array(this.in.length + n)
    more.set(this.in)
    for (let i = 0; i < n; i++) more[this.in.length + i] = all.readInt16LE(i * 2)
    this.in = more
    return this.run()
  }
  /** 后面没有了，把留着的都放出来 */
  end(): Buffer {
    if (this.plain) return Buffer.alloc(0)
    const more = new Float32Array(this.in.length + HOP * 2 + SEEK * 2)
    more.set(this.in)
    this.in = more
    return this.run()
  }

  private run(): Buffer {
    const out: Float32Array[] = []
    while (Math.round(this.at) + SEEK + HOP * 2 <= this.in.length) {
      const want = Math.round(this.at)
      const from = this.tail ? this.best(want) : want
      const piece = new Float32Array(HOP)
      for (let i = 0; i < HOP; i++) {
        const k = i / HOP
        piece[i] = this.tail ? this.tail[i]! * (1 - k) + this.in[from + i]! * k : this.in[from + i]!
      }
      this.tail = this.in.slice(from + HOP, from + HOP * 2)
      out.push(piece)
      this.at += this.step
    }
    // 用过的丢掉，前面留够往回挪的
    const gone = Math.max(0, Math.min(this.in.length, Math.round(this.at) - SEEK))
    this.in = this.in.slice(gone)
    this.at -= gone
    return this.tune(out)
  }
  /** 在附近找一个和上一段接得最顺的地方 */
  private best(want: number): number {
    let top = -Infinity
    let at = want
    const score = (from: number) => {
      let dot = 0
      let own = 1
      for (let i = 0; i < HOP; i += 4) {
        const v = this.in[from + i]!
        dot += v * this.tail![i]!
        own += v * v
      }
      return dot / Math.sqrt(own)
    }
    const lo = Math.max(0, want - SEEK)
    for (let f = lo; f <= want + SEEK; f += 4) {
      const s = score(f)
      if (s > top) (top = s), (at = f)
    }
    for (let f = Math.max(lo, at - 3); f <= Math.min(at + 3, want + SEEK); f++) {
      const s = score(f)
      if (s > top) (top = s), (at = f)
    }
    return at
  }
  /** 读得快一点就高一点 */
  private tune(parts: Float32Array[]): Buffer {
    const size = parts.reduce((n, p) => n + p.length, this.left.length)
    const all = new Float32Array(size)
    all.set(this.left)
    let i = this.left.length
    for (const p of parts) (all.set(p, i), (i += p.length))
    const out: number[] = []
    while (this.pos + 1 < all.length) {
      const k = Math.floor(this.pos)
      const f = this.pos - k
      out.push(all[k]! * (1 - f) + all[k + 1]! * f)
      this.pos += this.ratio
    }
    const gone = Math.min(all.length, Math.floor(this.pos))
    this.left = all.slice(gone)
    this.pos -= gone
    const b = Buffer.alloc(out.length * 2)
    out.forEach((v, j) => b.writeInt16LE(Math.max(-32768, Math.min(32767, Math.round(v))), j * 2))
    return b
  }
}
