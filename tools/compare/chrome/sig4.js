(async (key) => {
  const root = document.querySelector('#main') || document.querySelector('.page-content-main') || document.body;
  const vis = (e) => !!(e && (e.offsetWidth || e.offsetHeight || e.getClientRects().length || getComputedStyle(e).display === 'contents'));
  const SKIP = new Set(['SELECT', 'SCRIPT', 'STYLE']);
  // Element boundaries that separate pieces of text (controls and blocks); inline markup joins.
  const BREAK = new Set(['BUTTON', 'INPUT', 'LABEL', 'DIV', 'TABLE', 'TR', 'TD', 'TH', 'UL', 'OL', 'LI', 'P', 'H1', 'H2', 'H3', 'H4', 'SECTION', 'HEADER', 'FOOTER', 'NAV', 'DL', 'DT', 'DD', 'FORM', 'FIELDSET', 'LEGEND', 'TEXTAREA', 'BR']);
  const pieces = (e) => {
    const out = [''];
    const walk = (n) => {
      if (n.nodeType === 3) { out[out.length - 1] += ' ' + n.nodeValue; return; }
      if (n.nodeType !== 1 || SKIP.has(n.tagName)) return;
      if (n !== e && !vis(n) && n.childNodes.length) return;
      const brk = n !== e && (BREAK.has(n.tagName) || n.classList.contains('bootstrap-select') || n.classList.contains('btn-group'));
      if (brk) out.push('');
      if (n.tagName === 'INPUT' && (n.type === 'button' || n.type === 'submit')) out[out.length - 1] += ' ' + n.value;
      n.childNodes.forEach(walk);
      if (brk) out.push('');
    };
    walk(e);
    return out.map((x) => x.replace(/\s+/g, ' ').trim()).filter(Boolean);
  };
  const t = (s) => [...root.querySelectorAll(s)].filter(vis).flatMap(pieces).filter((x) => x.length < 90);
  const opt = (o) => o.text.replace(/\s+/g, ' ').trim();
  const selects = [...root.querySelectorAll('select')]
    .filter((s) => vis(s) || vis(s.closest('.bootstrap-select')))
    .map((s) => ({ multiple: s.multiple, options: [...s.options].filter((o) => !o.disabled && o.style.display !== 'none').map(opt), selected: [...s.selectedOptions].map(opt) }));
  // Custom dropdowns build their option list only while open: open, read, close.
  for (const button of [...root.querySelectorAll('.services-colpick > button[aria-expanded="false"]')].filter(vis)) {
    button.click();
    await new Promise((r) => setTimeout(r, 80));
    const list = button.parentElement.querySelector('[role=listbox]');
    if (list) {
      const items = [...list.querySelectorAll('label')];
      selects.push({ multiple: true, custom: true, options: items.map((l) => l.innerText.replace(/\s+/g, ' ').trim()), selected: items.filter((l) => l.querySelector('input')?.checked).map((l) => l.innerText.replace(/\s+/g, ' ').trim()) });
    }
    button.click();
    await new Promise((r) => setTimeout(r, 30));
  }
  // Form state: the values the page shows in its fields and which boxes are ticked, each with
  // the label of the row it sits in (a <tr>'s first cell, or the field's label).
  const rowLabel = (el) => {
    const tr = el.closest('tr');
    const cell = tr && tr.querySelector('td');
    if (cell && !cell.contains(el)) return pieces(cell).join(' ');
    const field = el.closest('.field, .fw-row, .row, [data-field]');
    const label = field && field.querySelector('label, .field-label, dt');
    if (label && !label.contains(el)) return pieces(label).join(' ');
    const own = el.closest('label');
    return own ? pieces(own).join(' ') : '';
  };
  const TEXTUAL = ['text', 'number', 'email', 'url', 'tel', ''];
  const values = [...root.querySelectorAll('input, textarea')].filter(vis)
    .filter((el) => el.tagName === 'TEXTAREA' || TEXTUAL.includes(el.type))
    .filter((el) => !/search/i.test(el.placeholder || '') && !el.closest('.search, .search-box, .bootgrid-header, .actionBar'))
    .map((el) => el.value.trim()).filter(Boolean);
  const checked = [...root.querySelectorAll('input[type=checkbox], input[type=radio], [role=switch]')].filter(vis)
    .filter((el) => !el.closest('table thead, .bootgrid-table thead, .tabulator-header, .services-colmenu, [role=listbox]'))
    .filter((el) => (el.getAttribute('role') === 'switch' ? el.getAttribute('aria-checked') === 'true' : el.checked))
    .map((el) => {
      const wrap = el.closest('label');
      const byFor = el.id ? root.querySelector(`label[for="${CSS.escape(el.id)}"]`) : null;
      const next = el.nextSibling && el.nextSibling.nodeType === 3 ? el.nextSibling.nodeValue : '';
      const own = (wrap ? pieces(wrap).join(' ') : '') || (byFor ? pieces(byFor).join(' ') : '') || el.getAttribute('aria-label') || next.trim();
      return { row: rowLabel(el), own };
    });
  const sig = {
    key, side: location.port, url: location.href, title: document.title,
    heads: t('h1,h2,h3,legend'), tabs: t('.nav-tabs>li>a,nav.tabs a,[role=tab]'), th: t('th'),
    labels: t('label,form td:first-child,.field-label'), buttons: t('button,input[type=button],input[type=submit],a.btn'),
    text: pieces(root).join(' | ').slice(0, 40000), selects, values, checked,
    api: [...new Set(performance.getEntriesByType('resource').filter((r) => r.responseStatus !== 0).map((r) => { try { return new URL(r.name).pathname; } catch (e) { return ''; } }).filter((p) => p.startsWith('/api/')))],
  };
  if (window.cmpSink) { window.cmpSink(sig); return 'ok'; }
  const f = document.createElement('form');
  f.method = 'POST'; f.action = 'http://127.0.0.1:12900/'; f.style.display = 'none';
  const i = document.createElement('input'); i.name = 'd'; i.value = JSON.stringify(sig);
  f.appendChild(i); document.body.appendChild(f); f.submit(); setTimeout(() => f.remove(), 500);
  return 'ok';
})
