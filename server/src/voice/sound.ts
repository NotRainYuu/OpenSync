/** 声音的小工具：多响、像不像有人在说话、装成 WAV、拨号音 */

export const RATE_IN = 16_000
export const RATE_OUT = 24_000
/** 20 毫秒一格 */
export const FRAME = (RATE_IN / 50) * 2

/** 这一格有多响，单位 dB，最响是 0 */
export function level(b: Buffer): number {
  let sum = 0
  for (let i = 0; i + 1 < b.length; i += 2) {
    const v = b.readInt16LE(i)
    sum += v * v
  }
  return Math.max(-90, 10 * Math.log10(sum / (b.length / 2) / 32768 ** 2 + 1e-12))
}

/** 跟着周围的安静程度走：风扇、马路这种一直有的声音不算有人说话 */
export class Gate {
  private floor = -58
  /** 最近一秒半。说话总有换气的空当，里面最安静的就是周围的声音 */
  private last: number[] = []
  loud(db: number, strict: boolean): boolean {
    // 静音时发来的是全零，不能当成「周围特别安静」
    if (db > -89) {
      this.last.push(db)
      if (this.last.length > 75) this.last.shift()
      const calm = this.last.length < 25 ? this.floor : [...this.last].sort((a, b) => a - b)[Math.floor(this.last.length / 10)]!
      this.floor += (calm < this.floor ? 0.1 : 0.06) * (calm - this.floor)
    }
    return db > Math.max(this.floor + (strict ? 12 : 7.5), strict ? -44 : -52)
  }
}

export function wav(pcm: Buffer, rate = RATE_IN): Buffer {
  const h = Buffer.alloc(44)
  h.write('RIFF', 0)
  h.writeUInt32LE(36 + pcm.length, 4)
  h.write('WAVEfmt ', 8)
  h.writeUInt32LE(16, 16)
  h.writeUInt16LE(1, 20)
  h.writeUInt16LE(1, 22)
  h.writeUInt32LE(rate, 24)
  h.writeUInt32LE(rate * 2, 28)
  h.writeUInt16LE(2, 32)
  h.writeUInt16LE(16, 34)
  h.write('data', 36)
  h.writeUInt32LE(pcm.length, 40)
  return Buffer.concat([h, pcm])
}

const LOW: Record<string, number> = { 1: 697, 2: 697, 3: 697, 4: 770, 5: 770, 6: 770, 7: 852, 8: 852, 9: 852, '*': 941, 0: 941, '#': 941 }
const HIGH: Record<string, number> = { 1: 1209, 4: 1209, 7: 1209, '*': 1209, 2: 1336, 5: 1336, 8: 1336, 0: 1336, 3: 1477, 6: 1477, 9: 1477, '#': 1477 }
/** 电话按键的声音：「订位请按 1」 */
export function tones(digits: string): Buffer {
  const on = RATE_OUT * 0.2
  const off = RATE_OUT * 0.12
  const keys = [...digits].filter((d) => LOW[d])
  const b = Buffer.alloc(keys.length * (on + off) * 2)
  keys.forEach((d, k) => {
    for (let i = 0; i < on; i++) {
      const t = (2 * Math.PI * i) / RATE_OUT
      const edge = Math.min(1, i / 240, (on - i) / 240)
      b.writeInt16LE(Math.round(7000 * edge * (Math.sin(t * LOW[d]!) + Math.sin(t * HIGH[d]!))), (k * (on + off) + i) * 2)
    }
  })
  return b
}
