/** 和哪家 AI 无关的消息格式。各家的差别只在各自的适配文件里 */
export interface ToolCall {
  id: string
  name: string
  /** 模型写出来的原始 JSON 文字 */
  args: string
  /** 有的服务要求原样传回的附加内容，例如 Gemini 的 thought_signature */
  extra?: Record<string, unknown>
}

/** small：看个大概就行，省钱。视频通话的画面用 */
export interface Picture {
  mime: string
  file: string
  small?: boolean
}
export type Msg =
  | { role: 'user'; content: string; images?: Picture[]; hidden?: boolean }
  | {
      role: 'assistant'
      content: string
      /** DeepSeek 等在用工具时要求原样传回 */
      reasoning?: string
      calls?: ToolCall[]
      /** 哪家的哪个模型写的 */
      by?: string
      /** Anthropic 的思考内容带签名，要原样传回 */
      blocks?: { model: string; list: unknown[] }
    }
  | { role: 'tool'; callId: string; name: string; content: string }

export interface Tool {
  name: string
  description: string
  parameters: Record<string, unknown>
}

export interface Request {
  system: string
  tools: Tool[]
  /** 图片已经读进来了 */
  messages: { msg: Msg; epoch: number; images?: { mime: string; data: string; small?: boolean }[] }[]
  epoch: number
  signal?: AbortSignal
  maxTokens?: number
  /** 小任务（判断邮件重不重要等）不用想太多 */
  light?: boolean
}

export type Chunk = { type: 'text'; text: string } | { type: 'thinking' } | { type: 'tool' }

export interface Reply {
  content: string
  reasoning?: string
  calls: ToolCall[]
  blocks?: { model: string; list: unknown[] }
  /** 被长度限制截断了 */
  cut?: boolean
  usage?: { input: number; output: number; cached: number }
  /** 这次其实是谁答的。不写就是设置里选的那家 */
  by?: string
}

export interface Provider {
  stream(req: Request, onChunk: (c: Chunk) => void): Promise<Reply>
  models(): Promise<string[]>
}

export interface ProviderConfig {
  preset: string
  baseUrl: string
  apiKey: string
  model: string
  effort: 'none' | 'low' | 'high' | 'max'
}

/** 给用户看的 AI 错误 */
export class AiError extends Error {
  code: 'auth' | 'balance' | 'rate' | 'network' | 'server' | 'model' | 'config' | 'too_long' | 'refused' | 'bad'
  /** 原始信息，写进日志 */
  detail: string
  constructor(code: AiError['code'], message: string, detail = '') {
    super(message)
    this.code = code
    this.detail = detail
  }
}
