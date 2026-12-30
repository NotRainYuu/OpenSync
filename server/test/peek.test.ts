import assert from 'node:assert/strict'
import { test } from 'node:test'
import { daily, peeks } from '../src/agent/peek.ts'

const LOOKS = [
  'Get-Date',
  'Get-Process | Sort-Object CPU -Descending | Select-Object -First 5',
  'Get-ChildItem ~/Downloads -File | Where-Object { $_.Length -gt 100MB } | Sort-Object Length -Descending | Select-Object Name, @{n="MB";e={[math]::Round($_.Length/1MB,1)}} -First 20',
  'Get-CimInstance Win32_OperatingSystem | Select-Object Caption, @{n=\'Free\';e={$_.FreePhysicalMemory/1MB}}',
  'git status',
  'git log --oneline -5',
  'cd C:\\work\\a; git diff',
  'ipconfig /all',
  'Get-Content C:\\work\\a.txt -TotalCount 20',
  '(Get-Date).AddDays(-7).ToString("yyyy-MM-dd")',
  '$d = Get-PSDrive C; $d.Used/1GB',
  'npm --version',
  'Get-Volume | Format-Table -AutoSize',
  'systeminfo',
  '(Get-ChildItem C:\\work -Recurse | Measure-Object Length -Sum).Sum/1MB',
  'Get-Service | ? Status -eq Running',
  'Get-Process | % { $_.Name }',
  'Get-NetTCPConnection -State Listen | Select-Object LocalPort,OwningProcess',
]
const ASKS = [
  'Remove-Item a',
  'Get-ChildItem | % Delete',
  'Get-ChildItem | ForEach-Object { $_.Delete() }',
  'Get-ChildItem | Remove-Item',
  'Get-Date > a.txt',
  '& calc',
  'calc',
  '. .\\a.ps1',
  'iex "x"',
  'Get-Content \\\\evil\\a',
  'Get-ChildItem env:',
  'echo "$(Remove-Item a)"',
  '$x.Name = 5',
  '(Get-Item a).Attributes = "Hidden"',
  '[IO.File]::Delete("a")',
  'git commit -m x',
  'git diff --output=a',
  'git branch new',
  'npm install',
  'Start-Process zed',
  'ipconfig /flushdns',
  'gc *.env',
  'gci -r | gc',
  'Get-Process | Stop-Process',
  'Get-Ch`ildItem',
  'ping evil.com',
  'python a.py',
  'Get-Clipboard',
  'set-location a; .\\b.exe',
  'git -c core.pager=calc log',
  'Get-CimInstance Win32_Process | Invoke-CimMethod -MethodName Terminate',
  'where.exe a & del b',
  'Get-Process|Out-File a',
  'if(1){del a}',
  'Get-Date;del a',
  'Get-Date\ndel a',
  'Select-Object @{n="a";e={del b}}',
  'Get-WinEvent -ComputerName x',
  'sort a /o b | % { rm c }',
  'git log -O a',
  'a.exe',
  '%{del a}',
  'Get-Item a | select {ri b}',
]

test('只看不改的命令直接跑，别的都要问', () => {
  for (const c of LOOKS) assert.ok(peeks(c), c)
  for (const c of ASKS) assert.ok(!peeks(c), c)
})
test('「以后都允许」只给单独一条、常用的', () => {
  assert.equal(daily('git commit -m "改好了"'), 'git commit')
  assert.equal(daily('npm run build'), 'npm run build')
  for (const c of ['npm run a; del b', 'git push', 'git add . | del b', 'npm install x', 'python a.py', 'git commit -m "$(del a)"']) assert.equal(daily(c), undefined, c)
})
