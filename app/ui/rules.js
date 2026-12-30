// "Allow for this task" never covers text that looks like deleting, installing, sending or changing the system.
const parts = t => t.tool === 'computer_action' ? (t.args?.actions || [{}]) : [t.args || {}];
const actOf = a => String(a.action || a.command || '').toLowerCase();
const danger = /\b(rm|del|erase|rmdir|rd|remove-\w+|format|shutdown|restart-\w+|stop-\w+|kill|taskkill|reg|set-\w+|new-service|sc|install\w*|uninstall\w*|winget|choco|pip|npm|msiexec|curl|wget|iwr|irm|iex|invoke-\w+|send-\w+|git\s+push|ssh|scp|mkfs|dd|sudo|chmod|chown|mv|move-\w+|clear-\w+)\b/i;
const risky = t => danger.test([t.args?.shell_command, ...parts(t).flatMap(a => [a.text, a.content, a.value].map(x => x && typeof x === 'object' ? JSON.stringify(x) : x))].filter(Boolean).join('\n'));
if (typeof module !== "undefined") module.exports = { risky, actOf, parts };
