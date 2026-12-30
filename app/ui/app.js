const call = window.__TAURI__.core.invoke, $ = id => document.getElementById(id);
const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
const store = (key, fallback) => { try { return JSON.parse(localStorage[key]) ?? fallback; } catch { return fallback; } };

let services = [], service = null, model = '', place = 'server', running = false, busy = false, turn = 0;
let task = null, last = 0, current = '', before = null, next = null, asking = null, stopping = false;
let chat = null, group = null, clock = 0, allowAll = false, fresh = false;

// ---------- Conversation ----------
function add(text, cls) {
  document.querySelector('.empty')?.remove();
  const el = make('div', cls, text); $('log').append(el); $('log').scrollTop = 1e9;
  return el;
}
function record(kind, text) {
  chat ??= { id: Date.now(), title: text.slice(0, 80), items: [] };
  chat.items.push([kind, text.slice(0, 4000)]);
  localStorage.chats = JSON.stringify([chat, ...store('chats', []).filter(c => c.id !== chat.id)].slice(0, 40));
}
function answerCard(text, bad) {
  const el = add(text, 'msg ' + (bad ? 'fail' : 'answer'));
  const copy = make('button', 'copy', 'Copy');
  copy.onclick = async () => { await navigator.clipboard.writeText(text); copy.textContent = 'Copied'; setTimeout(() => copy.textContent = 'Copy', 1500); };
  if (!bad) el.append(copy);
}
function welcome() {
  chat = before = null;
  $('log').replaceChildren($('welcome').content.cloneNode(true));
  document.querySelectorAll('.example').forEach(b => b.onclick = () => startTask(b.textContent));
  $('query').focus();
}
function openChat(c) {
  $('history').hidePopover(); $('log').replaceChildren(); chat = c;
  c.items.forEach(([kind, text]) => kind === 'you' ? add(text, 'msg you') : answerCard(text, kind === 'fail'));
  before = { query: c.items.findLast(i => i[0] === 'you')?.[1] || '', answer: c.items.at(-1)[1] };
}
function drawHistory() {
  const chats = store('chats', []);
  $('chats').replaceChildren(...chats.map(c => {
    const b = make('button', 'entry'); b.append(make('span', '', c.title), make('small', '', new Date(c.id).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })));
    b.disabled = busy; b.onclick = () => openChat(c); return b;
  }));
  $('noChats').hidden = chats.length > 0; $('clear').hidden = !chats.length;
}

// ---------- Working state ----------
function setBusy(on) {
  if (on === busy && !on) return refresh();
  busy = on; clearInterval(clock);
  if (on) {
    group ??= newGroup();
    const tick = () => group.time.textContent = `${Math.round((Date.now() - group.start) / 1000)} s`;
    tick(); clock = setInterval(tick, 1000);
  } else if (group) {
    group.box.classList.remove('live'); group.box.open = false;
    group.now.textContent = group.count ? `${group.count} step${group.count > 1 ? 's' : ''}` : 'Finished';
    group = null;
  }
  refresh();
}
function refresh() {
  document.body.classList.toggle('busy', busy);
  $('send').hidden = busy; $('stop').hidden = !busy; $('screenStop').hidden = !busy;
  $('stop').disabled = $('screenStop').disabled = stopping;
  $('send').disabled = !running || !$('query').value.trim();
  $('power').disabled = $('fresh').disabled = busy; $('placeNote').hidden = !busy;
  document.querySelectorAll('.entry, [name=place]').forEach(b => b.disabled = busy);
}
function newGroup() {
  const box = add('', ''); box.remove();
  const d = make('details', 'work live'), s = make('summary'), now = make('span', 'now', 'Thinking'), time = make('span', 'time'), list = make('ol');
  s.append(make('i', 'spin'), now, time); d.append(s, list); $('log').append(d); $('log').scrollTop = 1e9;
  return { box: d, now, time, list, count: 0, start: Date.now() };
}
const words = { propose_plan: 'Made a plan', wait: 'Waits a moment', computer: 'Looks at the screen', browser: 'Uses the browser', terminal: 'Runs a command' };
const acts = { click: 'Clicks', move_pointer: 'Moves the mouse', drag: 'Drags', scroll: 'Scrolls', scroll_delta: 'Scrolls', scroll_to_text: 'Looks for text', type_text: 'Types', key_press: 'Presses', hotkey: 'Presses', hold_key: 'Holds a key', clipboard_write_and_paste: 'Pastes', set_text: 'Writes', press: 'Presses', focus: 'Selects', select: 'Selects', invoke: 'Presses', input: 'Types', state: 'Reads the page', content: 'Reads the page', navigate: 'Opens', back: 'Goes back', refresh: 'Reloads the page', new_tab: 'Opens a new tab', switch_tab: 'Changes the tab', write_file: 'Writes a file', read_file: 'Reads a file' };
function describe(s) {
  let a = {}; try { a = JSON.parse(s.args); } catch {}
  if (/terminate|result|assess|final|complete|verdict/i.test(s.tool)) return 'Checks the work';
  if (s.tool === 'propose_plan') return words.propose_plan;
  const text = lines({ tool: s.tool, args: a }).join(', ');
  return a.shell_command ? 'Runs a command: ' + text.slice(0, 160) : text.slice(0, 160) || words[s.tool] || s.tool.replaceAll('_', ' ');
}
async function readSteps(id) {
  const r = await call('task_events', { id, after: last });
  if (id !== task || r.last <= last || !group) return;
  last = r.last;
  for (const s of r.steps) { const t = describe(s); group.count++; group.now.textContent = t; group.list.append(make('li', '', t)); }
  $('log').scrollTop = 1e9;
}
async function follow(id, work) {
  setBusy(true); let open = true;
  (async () => { while (open) { await new Promise(r => setTimeout(r, 700)); if (open) try { await readSteps(id); } catch {} } })();
  try { const d = await work; try { await readSteps(id); } catch {} open = false; finish(id, d); }
  catch (e) { open = false; stopping ? stopped() : end(String(e), true); }
}
function end(text, bad) {
  asking = null; stopping = false; setBusy(false);
  answerCard(text, bad); record(bad ? 'fail' : 'noca', text); before = { query: current, answer: text };
  if (next) { const q = next; next = null; startTask(q); } else say(text);
}
function stopped() { end('Stopped.', false); }
function finish(id, d) {
  if (id !== task) return;
  if (stopping || d.status === 'stopped') return stopped();
  const wait = (d.requests || []).find(r => r.status === 'pending');
  if (d.status === 'awaiting_input' && wait) return ask(id, wait, d.plan?.steps || []);
  const text = d.final?.conclusion || '';
  d.status === 'succeeded' ? end(text || 'Done.', false) : end(reason(text) || `The task ended: ${d.status}`, true);
}
function reason(t) {
  if (/http_401|http_403/.test(t)) return 'The AI service refused the key.';
  if (/http_402/.test(t)) return 'The AI service has no credit left.';
  if (/http_429/.test(t)) return 'Too many requests. Wait a minute and try again.';
  if (/http_5\d\d/.test(t)) return 'The AI service has a problem right now. Try again later or choose another one.';
  if (/timeout|transport|connection/.test(t)) return 'The AI service did not answer. Try again later or choose another one.';
  return t;
}
// The agent decides what needs a question (agent/rules.py). "Allow for this task" answers for the person,
// except for text that looks like deleting, installing, sending or changing the system.
const reads = ['wait', 'computer', 'accessibility', 'zoom_screenshot', 'inspect_image', 'recall_context', 'step_details', 'load_capability', 'search_tools', 'transfer_status'];
function lines(t) {
  if (t.args?.shell_command) return [t.args.shell_command];
  if (reads.includes(t.tool)) return [];
  return parts(t).map(a => {
    const p = a.target?.point, act = actOf(a), more = Object.entries(a).filter(([k]) => !['action', 'command', 'target', 'text', 'url', 'index'].includes(k));
    return [acts[act] || act.replaceAll('_', ' ') || t.tool, a.target?.name || a.target?.element || (p ? `at ${p.x}, ${p.y}` : ''), a.index != null ? `element ${a.index}` : '', a.url || '', a.text ? `“${a.text}”` : '', more.length ? JSON.stringify(Object.fromEntries(more)) : ''].filter(Boolean).join(' ');
  });
}
function ask(id, r, steps) {
  const p = r.payload || {}, tools = p.approvals || [];
  if (tools.length && allowAll && !tools.some(risky)) return follow(id, call('reply', { id, request: r.id, approve: true, answer: null }));
  const box = add('', 'msg ask'), row = make('div', 'row'), goal = steps.find(s => s.id === tools[0]?.step_id)?.description;
  box.append(make('strong', '', tools.length ? place === 'windows' ? 'May NOCA do this on your laptop?' : 'May NOCA do this?' : p.question || 'NOCA has a question'));
  group && (group.now.textContent = 'Waiting for you');
  const send = extra => { asking = null; row.remove(); box.classList.add('answered'); follow(id, call('reply', { id, request: r.id, approve: null, answer: null, ...extra })); };
  if (tools.length) {
    const no = make('button', 'outline', "Don't allow"), yes = make('button', 'main', 'Allow'), all = make('button', 'outline', 'Allow for this task');
    no.onclick = () => send({ approve: false }); yes.onclick = () => send({ approve: true }); all.onclick = () => { allowAll = true; send({ approve: true }); };
    if (goal) box.append(make('p', '', goal));
    box.append(make('pre', '', tools.flatMap(lines).join('\n'))); row.append(yes, all, no);
  } else {
    const input = make('textarea'), go = make('button', 'main', 'Send answer');
    input.rows = 2; input.setAttribute('aria-label', 'Your answer'); go.onclick = () => input.value.trim() && send({ answer: input.value.trim() });
    box.append(input); row.append(go);
  }
  box.append(row); $('log').scrollTop = 1e9; asking = { approval: tools.length > 0, send };
  say(tools.length ? 'May I run this? Look at the screen, then say yes or no.' : p.question || 'I have a question.');
}
function startTask(query) {
  query = query.trim();
  if (busy || !query) return;
  if (!running) return add("NOCA's computer is off. Turn it on first.", 'msg fail');
  if (service.problem || !model) return add(`${service.name} cannot be used now. Choose another AI at the top right.`, 'msg fail');
  last = 0; task = 'app-' + Date.now(); current = query; add(query, 'msg you'); record('you', query);
  allowAll = false;
  const rule = place !== 'windows' ? '' : '\n\nThis is the real Windows computer of the person, with their own programs and signed-in accounts.'
    + ' Opening a program or a web page is always its own first step with the terminal_use profile, using only the name: Start-Process notepad (or Start-Process slack: for apps with a link name, or Start-Process with the full https address, so it appears in their own browser). Use the computer_use profile only to look at the screen and to work inside programs.'
    + (mode === 'bypass' ? '' : ' Before you send, post, buy, delete, install or record anything, ask them first with a question.');
  const full = (before ? `${query}\n\nFor context only, the previous request was: ${before.query.slice(0, 400)}\nIts result was: ${before.answer.slice(0, 600)}` : query) + rule;
  follow(task, call('run_task', { id: task, query: full, provider: service.id, model, bypass: mode === 'bypass' }));
}
async function stop() {
  if (!busy || stopping) return;
  stopping = true; group && (group.now.textContent = 'Stopping'); refresh();
  const id = task, waiting = asking;
  try { await call('stop_task', { id }); } catch (e) { if (!waiting && busy) { stopping = false; refresh(); return add('Could not stop: ' + e, 'msg fail'); } }
  // A task that waits for an answer has no running process that could report back.
  if (waiting && busy) { document.querySelectorAll('.ask .row').forEach(r => r.remove()); stopped(); }
}

// ---------- AI service ----------
function note(text, cls = '') { $('note').textContent = text; $('note').className = cls; }
const named = (s, m) => (s.names[m] || m.split('/').pop() + '|').split('|');
function drawServices() {
  $('serviceName').textContent = model ? named(service, model)[0] : service.name;
  $('smallService').textContent = $('serviceName').textContent;
  $('serviceList').replaceChildren(...services.filter(s => !s.problem).map(s => {
    const box = make('div', 'models'); box.append(make('h3', '', s.name), make('small', '', s.offline || s.note));
    for (const m of s.models) {
      const b = make('button', 'pick'), [name, about] = named(s, m), chosen = s === service && m === model;
      b.setAttribute('role', 'radio'); b.setAttribute('aria-checked', chosen);
      b.append(make('span', '', name), make('small', '', about), make('i', 'tick')); b.onclick = () => choose(s, m); box.append(b);
    }
    return box;
  }));
  const out = services.filter(s => s.problem);
  $('unavailable').textContent = out.length ? `Not available here: ${out.map(s => s.name.replace(' (THM)', '')).join(', ')}. ${out[0].problem}` : '';
}
function choose(s, m) {
  const mine = ++turn; service = s; model = m; localStorage.provider = s.id; localStorage.model = m; drawServices();
  note(busy ? 'Used from your next task on. The running task keeps its model.' : 'Checking the connection');
  // A tiny real question, so a model that is down shows up now and not in the middle of a task.
  call('check_provider', { provider: s.id, model: m }).then(() => mine === turn && note(busy ? 'Ready. Used from your next task on.' : 'Ready', 'ok'), e => mine === turn && note(String(e), 'bad'));
}
async function loadServices() {
  services = await call('providers');
  await Promise.all(services.filter(s => !s.problem && !s.models.length).map(async s => { try { s.models = await call('list_models', { provider: s.id }); } catch (e) { s.offline = String(e); } }));
  const usable = services.filter(s => !s.problem && s.models.length);
  service = usable.find(s => s.id === localStorage.provider) || usable[0] || services[0];
  model = service.models.includes(localStorage.model) ? localStorage.model : service.models[0] || '';
  note(''); drawServices();
}

// ---------- NOCA's computer ----------
function stage(text, spin) { $('stageText').querySelector('p').textContent = text; $('stageText').querySelector('.spin').hidden = !spin; $('stageText').hidden = false; $('view').hidden = true; $('turnOn').hidden = spin; }
function setControl(on) {
  $('control').setAttribute('aria-pressed', on); $('control').textContent = on ? 'Give back control' : 'Take control';
  if ($('view').src) $('view').contentWindow.postMessage({ control: on }, new URL($('view').src).origin);
}
function showDesktop(on, text) {
  running = on; $('dot').className = on ? 'dot on' : 'dot'; $('control').hidden = !on || place === 'windows'; $('smallState').textContent = on ? '' : text; $('power').hidden = !on;
  $('state').textContent = on ? ({ server: 'Live from your server', laptop: 'Live from this laptop', windows: 'Works on your Windows' }[place]) : 'Off';
  if (on && place === 'windows') { stage('NOCA uses this laptop directly.', false); $('turnOn').hidden = true; } else if (on) { $('stageText').hidden = true; $('view').hidden = false; } else { setControl(false); $('view').removeAttribute('src'); stage(text, false); }
  refresh();
}
async function start() {
  const wait = place === 'server' ? 'Connecting to your server' : place === 'windows' ? 'Getting ready to work on this laptop' : 'Starting Docker and the desktop. This can take a few minutes.';
  stage(wait, true); $('state').textContent = 'Connecting'; $('smallState').textContent = wait;
  try {
    await call('docker_start');
    if (!await call('desktop_ready', { fresh: false })) {
      await call('desktop_start');
      for (let i = 0; !await call('desktop_ready', { fresh: true }); i++) { if (i > 45) throw 'NOCA did not start.'; await new Promise(r => setTimeout(r, 1000)); }
    }
    if (place !== 'windows') $('view').src = await call('viewer_url');
    showDesktop(true);
  } catch (e) { showDesktop(false, String(e)); }
}
async function power() {
  $('power').disabled = true; $('state').textContent = 'Turning off';
  try { await call('desktop_stop'); showDesktop(false, "NOCA's computer is off."); } catch (e) { $('state').textContent = String(e); refresh(); }
}
// Repairs the secure connection after sleep or a lost network; the screen then reconnects by itself.
setInterval(() => { if (running && place === 'server') call('viewer_url').then(() => $('state').textContent = 'Live from your server', () => $('state').textContent = 'Connection lost, trying again'); }, 10000);

// ---------- Voice ----------
let voiceOn = false, openTimer = 0;
const tell = message => call('voice_send', { message });
function heard(text, mode = '') { $('heard').textContent = text; $('voice').dataset.mode = mode; }
function listen(on, seconds) { clearTimeout(openTimer); tell({ open: on }); if (seconds) openTimer = setTimeout(waiting, seconds * 1000); }
function waiting() {
  if (!voiceOn) return;
  listen(!!asking);
  heard(asking ? (asking.approval ? 'Say “yes” or “no”' : 'Say your answer') : busy ? 'Say “Hey Noca, stop” to stop' : 'Say “Hey Noca” and your task');
}
function beep() {
  const c = new AudioContext(), o = c.createOscillator(), g = c.createGain();
  o.frequency.value = 760; g.gain.setValueAtTime(.12, c.currentTime); g.gain.exponentialRampToValueAtTime(.001, c.currentTime + .18);
  o.connect(g).connect(c.destination); o.start(); o.stop(c.currentTime + .18); o.onended = () => c.close();
}
async function say(text) {
  if (!voiceOn) return;
  if (!$('aloud').checked) return waiting();
  speechSynthesis.cancel();
  const u = new SpeechSynthesisUtterance(text.length > 300 ? text.slice(0, 300) + '. The rest is on the screen.' : text);
  u.lang = 'en-US'; u.rate = 1.15;
  u.onend = u.onerror = () => setTimeout(() => { if (!speechSynthesis.speaking) { tell({ mute: false }); waiting(); } }, 250);
  await tell({ mute: true }); speechSynthesis.speak(u);
}
function onSentence(text) {
  const plain = text.toLowerCase().replace(/[^\p{L}\p{M}\s]/gu, '').trim();
  if (!plain) return waiting();
  listen(false); heard(`“${text}”`);
  if (/^(stop listening|microphone off)$/.test(plain)) return micOff();
  if (/^(please )?(stop|cancel|abort|stopp|abbrechen)( it| that| the task| please| now)?$/.test(plain)) return busy ? stop() : waiting();
  if (asking?.approval) {
    // Only a clear yes on its own counts, so a misheard sentence can never approve anything.
    if (/^(allow|yes) (all|for this task|everything)$/.test(plain)) { allowAll = true; return asking.send({ approve: true }); }
    if (/^(yes|yes please|yes allow it|allow|allow it|ja|ja bitte|হ্যাঁ)$/.test(plain)) return asking.send({ approve: true });
    if (/^(no|no thanks|dont allow|do not allow|deny|nein|না)$/.test(plain)) return asking.send({ approve: false });
    return say('Please say yes or no.');
  }
  if (asking) return asking.send({ answer: text });
  if (!busy) return startTask(text);
  next = `${current}\nThe person then changed the request to: ${text}`; stop();
}
function micState(on, text) {
  voiceOn = on; $('mic').setAttribute('aria-pressed', on); $('mic').title = on ? 'Turn the microphone off' : 'Turn the microphone on';
  heard(text || (on ? '' : 'The microphone is off'));
}
async function micOn() {
  micState(true, 'Getting voice ready');
  try { await call('voice_start', { lang: $('lang').value }); } catch (e) { micState(false, String(e)); }
}
async function micOff() { speechSynthesis.cancel(); micState(false); await call('voice_stop'); }
window.__TAURI__.event.listen('voice', ({ payload: v }) => {
  if (!voiceOn) return;
  if (v.type === 'off') micState(false, $('voice').dataset.mode === 'error' ? $('heard').textContent : '');
  else if (v.type === 'listening') waiting();
  else if (v.type === 'wake') { call('come_forward'); beep(); listen(true, v.more ? 0 : 8); heard(v.more ? 'One moment' : 'Yes? I’m listening', 'hearing'); }
  else if (v.type === 'hearing') { clearTimeout(openTimer); heard('Listening', 'hearing'); }
  else if (v.type === 'understanding') heard('One moment', 'thinking');
  else if (v.type === 'error') heard(v.text, 'error');
  else if (v.type === 'text') onSentence(v.text);
});

// ---------- Controls ----------
$('form').onsubmit = e => { e.preventDefault(); const q = $('query').value; if (busy || !running || !q.trim()) return; $('query').value = ''; grow(); startTask(q); };
function grow() { const q = $('query'); q.style.height = 'auto'; q.style.height = Math.min(q.scrollHeight, 160) + 'px'; refresh(); }
$('query').oninput = grow;
$('query').onkeydown = e => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); $('form').requestSubmit(); } };
$('stop').onclick = $('screenStop').onclick = stop;
$('fresh').onclick = welcome;
$('history').addEventListener('toggle', e => e.newState === 'open' && drawHistory());
$('clear').onclick = () => { delete localStorage.chats; drawHistory(); };
$('power').onclick = power; $('turnOn').onclick = start;
$('control').onclick = () => setControl($('control').getAttribute('aria-pressed') !== 'true');
$('wide').onclick = () => { const on = document.body.classList.toggle('wide'); $('wide').textContent = on ? 'Show tasks' : 'Bigger screen'; };
$('mic').onclick = () => { localStorage.mic = voiceOn ? 'off' : 'on'; voiceOn ? micOff() : micOn(); };
$('aloud').checked = localStorage.aloud !== 'off'; $('aloud').onchange = () => localStorage.aloud = $('aloud').checked ? 'on' : 'off';
$('lang').value = localStorage.lang || 'en'; $('lang').onchange = () => { localStorage.lang = $('lang').value; tell({ lang: $('lang').value }); };
document.querySelectorAll('[name=place]').forEach(r => r.onchange = async () => {
  showDesktop(false, 'Switching');
  if (place === 'windows') await call('desktop_stop').catch(() => {});
  place = r.value; $('services').hidePopover(); await call('set_place', { place }); showDesktop(false, ''); layout(); await loadServices(); start();
  if (voiceOn) { await micOff(); micOn(); }
});
function layout() { document.body.classList.toggle('compact', place === 'windows'); document.body.classList.remove('wide'); call('compact', { on: place === 'windows' }); }
let mode = 'ask';
function setMode(m) { mode = m; $('mode').value = m; document.body.classList.toggle('bypass', m === 'bypass'); }
$('mode').onchange = () => { if ($('mode').value === 'bypass') { $('mode').value = 'ask'; $('bypassAsk').showModal(); } else setMode('ask'); };
$('bypassYes').onclick = () => { setMode('bypass'); $('bypassAsk').close(); }; $('bypassNo').onclick = () => $('bypassAsk').close();
onkeydown = e => { if (e.ctrlKey && e.key === 'n' && !busy) { e.preventDefault(); welcome(); } if (e.ctrlKey && e.key === '.') { e.preventDefault(); stop(); } };

(async () => {
  welcome(); refresh();
  try { place = await call('place'); document.querySelector(`[name=place][value=${place}]`).checked = true; if (place === 'windows') layout(); await loadServices(); }
  catch (e) { add(String(e), 'msg fail'); }
  start();
  if (localStorage.mic !== 'off') micOn(); else micState(false);
})();
