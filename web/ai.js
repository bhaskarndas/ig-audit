// Creator Pulse — AI connections: connect any model provider; Ask, Analyse and Studio use the default
// (or the one picked per request). Keys go to .env on this Mac and never come back to the page.
// Uses $, TAURI and openLink from app.js. Provider data goes in as text, never as HTML.

let AI = { default: null, providers: [] };

async function aiCall(action, args) {
  if (TAURI()) return TAURI().invoke('ai', { action, args: args || {} });
  const r = await fetch('/api/ai/' + action, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(args || {}) });
  if (!r.ok) throw new Error('The local server is not running (igaudit serve).');
  const j = await r.json(); if (j.error) throw new Error(j.error); return j;
}
async function aiRefresh() { try { AI = await aiCall('status'); } catch (_) {} return AI; }

async function aiSelect(sel) {
  if (!sel) return;
  await aiRefresh();
  const on = AI.providers.filter((p) => p.connected);
  const def = on.find((p) => p.default);
  const keep = sel.value;
  sel.replaceChildren(new Option(def ? `Default · ${def.name}` : 'No AI connected — Studio → AI', ''),
    ...on.filter((p) => !p.default).map((p) => new Option(p.name + (p.model ? ' · ' + p.model : ''), p.id)));
  if ([...sel.options].some((o) => o.value === keep)) sel.value = keep;
}
window.aiSelect = aiSelect;

function aiCards() {
  $('#ai-grid').replaceChildren(...AI.providers.map((p) => {
    const el = document.createElement('div'); el.className = 'ai-card';
    const h = document.createElement('h3');
    h.append(p.name, Object.assign(document.createElement('span'), { className: 'status' + (p.connected ? ' on' : ''), textContent: p.default ? 'Default' : p.connected ? 'Connected' : 'Not connected' }));
    el.append(h, Object.assign(document.createElement('div'), { className: 'muted', textContent: p.note }));
    if (p.connected) el.append(Object.assign(document.createElement('div'), { className: 'model', textContent: p.model ? 'Model: ' + p.model : 'Pick a model' }));
    const b = Object.assign(document.createElement('button'), { className: 'btn' + (p.connected ? ' ghost' : ''), type: 'button', textContent: p.connected ? 'Manage' : 'Connect' });
    b.onclick = () => aiDialog(p);
    el.append(b);
    return el;
  }));
}
window.aiCardsShow = async () => { await aiRefresh(); aiCards(); };

function aiDialog(p) {
  const dlg = $('#ai-dlg');
  const busy = (t) => { $('#ai-status').textContent = t; };
  const after = async (status) => { if (status) AI = status; aiCards(); aiSelect($('#st-provider')); };
  $('#ai-title').textContent = (p.connected ? 'Manage ' : 'Connect ') + p.name;
  $('#ai-note').textContent = p.note + (p.needs_key ? '' : ' — no key needed; keep the app running while you use it.');
  $('#ai-key-row').hidden = !p.needs_key && p.id !== 'custom';
  $('#ai-key').value = ''; $('#ai-key').placeholder = p.connected ? 'Saved — paste a new key to replace it' : 'Paste your key';
  const help = $('#ai-key-help'); help.replaceChildren();
  if (p.key_url) {
    const a = Object.assign(document.createElement('a'), { href: '#', textContent: p.needs_key ? 'Get a key →' : 'Download →' });
    a.onclick = (e) => { e.preventDefault(); openLink(p.key_url); }; help.append(a);
  }
  $('#ai-base-row').hidden = !p.editable_base; $('#ai-base').value = p.base || '';
  busy(''); $('#ai-model-row').hidden = true; $('#ai-actions').hidden = !p.connected;
  const fillModels = (ms) => {
    $('#ai-models').replaceChildren(...ms.map((m) => new Option(m, m)));
    $('#ai-model').value = p.model || '';
    $('#ai-model-row').hidden = false; $('#ai-actions').hidden = false;
  };
  if (p.connected) aiCall('models', { id: p.id }).then((j) => fillModels(j.models)).catch(() => fillModels([]));
  $('#ai-save').onclick = async () => {
    busy('Saving…');
    try {
      const j = await aiCall('save', { id: p.id, key: $('#ai-key').value, base: $('#ai-base').value });
      $('#ai-key').value = ''; await after(j.status); p = AI.providers.find((x) => x.id === p.id) || p;
      fillModels(j.models);
      busy(j.models_error ? '⚠ Saved, but listing models failed: ' + j.models_error + ' — check the key, or type a model name'
        : j.models.length ? `✓ Saved · ${j.models.length} models found — pick one below` : '✓ Saved · type a model name below');
    } catch (e) { busy('✗ ' + (e.message || e)); }
  };
  $('#ai-use').onclick = async () => {
    const m = $('#ai-model').value.trim(); if (!m) { busy('Pick or type a model first'); return; }
    busy('Saving model…');
    try { const j = await aiCall('save', { id: p.id, model: m }); await after(j.status); busy('✓ Using ' + m + ' — press Test to check it'); }
    catch (e) { busy('✗ ' + (e.message || e)); }
  };
  $('#ai-test').onclick = async () => { busy('Testing…'); try { busy((await aiCall('test', { id: p.id })).message); } catch (e) { busy('✗ ' + (e.message || e)); } };
  $('#ai-default').onclick = async () => { try { await after(await aiCall('default', { id: p.id })); busy('✓ Now the default AI'); } catch (e) { busy('✗ ' + (e.message || e)); } };
  $('#ai-remove').onclick = async () => { try { await after(await aiCall('disconnect', { id: p.id })); dlg.close(); } catch (e) { busy('✗ ' + (e.message || e)); } };
  dlg.showModal();
}
