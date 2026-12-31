# Changelog

The first two lines of each version are shown in OpenSync when that version is ready to install.

## 1.2.0

> Sign in with ChatGPT or Antigravity and chat without an API key.
> 可以直接登录 ChatGPT 或 Antigravity 聊天，不用填密钥。

- Settings → AI: sign in with the ChatGPT or Antigravity account you already have. It needs the official Codex or Antigravity program on your PC. You sign in there, and OpenSync never sees your password.
- The program's own commands and file access are turned off. It only gets OpenSync's tools, and sending, paying and deleting still wait for your OK.
- If you also have an API key, it takes over when the account reaches its limit.
- Mistral, Grok and MiniMax are now in the list of API key providers.

## 1.1.1

> It starts in English, or in Chinese if your PC is set up in Chinese.
> 默认用英文，电脑是中文环境时自动用中文。

- OpenSync now starts in English unless the PC is set up in Chinese (display language, or time zone together with keyboard or region format). Change it in Settings → Appearance → Language.

## 1.1.0

> It keeps itself up to date, and you can read and edit its SOUL.md and MEMORY.md.
> 会自己更新了。它的人设 SOUL.md 和记忆 MEMORY.md，你能直接看、直接改。

- An installer that keeps OpenSync up to date. Updates are signed, install when you quit, and can be turned off in Settings → About.
- `OpenSync-Portable.exe`: one file, nothing to install, never updates itself, and keeps its data next to it.
- `SOUL.md` (what it is like and how it treats you) and `MEMORY.md` (what it always keeps in mind) are real files. Edit them in Library → Memory or in any text editor. It may adjust its own SOUL.md and tells you when it does.
- After a chat it also tidies up MEMORY.md, including things you are still waiting for.
- `AGENTREADME.md` tells an AI agent how to install OpenSync for you.
- The license is now AGPL-3.0. Version 1.0.0 stays under the MIT License.

## 1.0.0

> The first public version.
> 第一个公开版本。
