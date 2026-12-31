import type { AiPreset } from '../protocol.ts'
import { lang } from '../lang.ts'

/** 常见的 AI 服务。密钥网址都是各家的官方控制台 */
export const PRESETS: AiPreset[] = [
  { id: 'deepseek', name: 'DeepSeek', api: 'openai', baseUrl: 'https://api.deepseek.com', models: ['deepseek-flash', 'deepseek-v4-pro'], needsKey: true, keyUrl: 'https://platform.deepseek.com/api_keys', note: 'flash 快、便宜、能看图；v4-pro 更会解难题，但看不了图。带搜索。' },
  { id: 'anthropic', name: 'Claude', api: 'anthropic', baseUrl: 'https://api.anthropic.com', models: ['claude-sonnet-5-6', 'claude-opus-5-6', 'claude-haiku-5-5'], needsKey: true, keyUrl: 'https://platform.claude.com/settings/keys' },
  { id: 'openai', name: 'OpenAI', api: 'openai', baseUrl: 'https://api.openai.com/v1', models: [], needsKey: true, keyUrl: 'https://platform.openai.com/api-keys' },
  { id: 'gemini', name: 'Gemini', api: 'openai', baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai', models: [], needsKey: true, keyUrl: 'https://aistudio.google.com/apikey' },
  { id: 'qwen', name: '通义千问', api: 'openai', baseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1', models: [], needsKey: true, keyUrl: 'https://bailian.console.aliyun.com/' },
  { id: 'kimi', name: 'Kimi', api: 'openai', baseUrl: 'https://api.moonshot.cn/v1', models: [], needsKey: true, keyUrl: 'https://platform.moonshot.cn/console/api-keys' },
  { id: 'glm', name: '智谱 GLM', api: 'openai', baseUrl: 'https://open.bigmodel.cn/api/paas/v4', models: [], needsKey: true, keyUrl: 'https://open.bigmodel.cn/usercenter/apikeys' },
  { id: 'mistral', name: 'Mistral', api: 'openai', baseUrl: 'https://api.mistral.ai/v1', models: ['mistral-large-latest', 'mistral-medium-latest', 'mistral-small-latest'], needsKey: true, keyUrl: 'https://console.mistral.ai/api-keys' },
  { id: 'grok', name: 'Grok', api: 'openai', baseUrl: 'https://api.x.ai/v1', models: ['grok-4.7'], needsKey: true, keyUrl: 'https://console.x.ai' },
  { id: 'minimax', name: 'MiniMax', api: 'openai', baseUrl: 'https://api.minimax.io/v1', models: ['MiniMax-M4'], needsKey: true, keyUrl: 'https://platform.minimax.io' },
  { id: 'siliconflow', name: '硅基流动', api: 'openai', baseUrl: 'https://api.siliconflow.cn/v1', models: [], needsKey: true, keyUrl: 'https://cloud.siliconflow.cn/account/ak' },
  { id: 'openrouter', name: 'OpenRouter', api: 'openai', baseUrl: 'https://openrouter.ai/api/v1', models: [], needsKey: true, keyUrl: 'https://openrouter.ai/settings/keys' },
  { id: 'ollama', name: 'Ollama（本机）', api: 'openai', baseUrl: 'http://127.0.0.1:11434/v1', models: [], needsKey: false, note: '在自己电脑上跑模型，不花钱。要选支持工具的模型。' },
  { id: 'custom', name: '其他（兼容 OpenAI 格式）', api: 'openai', baseUrl: '', models: [], needsKey: false, note: '填服务地址，一般以 /v1 结尾。' },
]
const ENGLISH: Record<string, Partial<AiPreset>> = {
  deepseek: { note: 'flash is fast, cheap and can see pictures. v4-pro is better at hard problems but cannot see pictures. Web search included.' },
  qwen: { name: 'Qwen' },
  glm: { name: 'Zhipu GLM' },
  siliconflow: { name: 'SiliconFlow' },
  ollama: { name: 'Ollama (this computer)', note: 'Runs models on your own computer, free of charge. Pick a model that supports tools.' },
  custom: { name: 'Other (OpenAI format)', note: 'Enter the service address. It usually ends with /v1.' },
}
/** 给人看的，名字和说明是现在的语言 */
export const presets = (): AiPreset[] => (lang() === 'en' ? PRESETS.map((p) => ({ ...p, ...ENGLISH[p.id] })) : PRESETS)
