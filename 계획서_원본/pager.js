(opt) => {
  const H = (opt && opt.H) || 990; const SPLIT_MIN = 0.2; const log = []; const body = document.body;
  const isHead = e => /^H[1-4]$/.test(e.tagName) || e.classList.contains('head1') || e.classList.contains('sub');
  const els = () => [...body.children].filter(e => !e.classList.contains('cover') && e.tagName !== 'SCRIPT' && e.tagName !== 'STYLE');
  const mt = e => parseFloat(getComputedStyle(e).marginTop) || 0, mb = e => parseFloat(getComputedStyle(e).marginBottom) || 0;
  const top = e => e.getBoundingClientRect().top, bot = e => e.getBoundingClientRect().bottom + mb(e);
  function splitTable(t, room) {
    const rows = [...t.querySelectorAll(':scope > tbody > tr, :scope > tr')];
    const head = rows[0] && rows[0].querySelector('th') ? rows[0] : null; const b0 = head ? rows.slice(1) : rows;
    if (b0.length < 4) return false; const t0 = top(t); let k = 0;
    for (let r = 0; r < b0.length; r++) { if (b0[r].getBoundingClientRect().bottom - t0 + mb(t) <= room) k = r + 1; else break; }
    if (k < 2 || b0.length - k < 2) return false;
    const t2 = t.cloneNode(false), tb = document.createElement('tbody'); t2.appendChild(tb);
    if (head) tb.appendChild(head.cloneNode(true)); b0.slice(k).forEach(r => tb.appendChild(r)); t.after(t2); t.style.marginBottom = '0px'; return true;
  }
  function splitList(u, room) {
    const it = [...u.children]; if (it.length < 4) return false; const t0 = top(u); let k = 0;
    for (let r = 0; r < it.length; r++) { if (it[r].getBoundingClientRect().bottom - t0 <= room) k = r + 1; else break; }
    if (k < 1 || it.length - k < 1) return false; const u2 = u.cloneNode(false); it.slice(k).forEach(r => u2.appendChild(r)); u.after(u2); return true;
  }
  function fill(list, L) {
    const items = [];
    for (const e of list) {
      if (e.tagName === 'TABLE') { const n = e.querySelectorAll('tr').length; items.push({e, kind: 't', cap: n * 10, n}); }
      else if (/^(P|UL|OL)$/.test(e.tagName)) { const lh = parseFloat(getComputedStyle(e).lineHeight) || 16; items.push({e, kind: 'p', cap: Math.round(e.getBoundingClientRect().height / lh) * lh * 0.16, lh}); }
      else if (['box','step','flow','two','kpi','fig','fig2'].some(c => e.classList.contains(c)) || e.tagName === 'PRE') items.push({e, kind: 'b', cap: 14});
      else if (/^H[23]$/.test(e.tagName)) items.push({e, kind: 'h', cap: 8});
    }
    const C = items.reduce((a, b) => a + b.cap, 0); if (C <= 0 || L <= 0) return 0; const f = Math.min(1, L / C);
    for (const it of items) { const add = it.cap * f;
      if (it.kind === 't') { const d = add / it.n / 2; it.e.querySelectorAll('td, th').forEach(c => { const p = parseFloat(getComputedStyle(c).paddingTop); c.style.paddingTop = c.style.paddingBottom = (p + d) + 'px'; }); }
      else if (it.kind === 'p') it.e.style.lineHeight = (it.lh * (1 + 0.16 * f)) + 'px';
      else if (it.kind === 'b') it.e.style.marginBottom = (mb(it.e) + add) + 'px';
      else { it.e.style.marginTop = (mt(it.e) + add * 0.6) + 'px'; it.e.style.marginBottom = (mb(it.e) + add * 0.4) + 'px'; } }
    return f;
  }
  const restore = (sv, s, i) => { sv.forEach(([e, st, cs]) => { st === null ? e.removeAttribute('style') : e.setAttribute('style', st); cs.forEach(([c, x]) => x === null ? c.removeAttribute('style') : c.setAttribute('style', x)); }); if (i > 0) s.style.marginTop = '0px'; };
  let list = els(), i = 0, page = 2, guard = 0;
  while (i < list.length && guard++ < 400) {
    const s = list[i]; if (i > 0) s.style.marginTop = '0px'; const s0 = top(s); let j = i;
    while (j + 1 < list.length && bot(list[j + 1]) - s0 <= H) j++;
    if (j + 1 >= list.length) { log.push(page + ':끝'); break; }
    let jj = j; while (jj > i && isHead(list[jj])) jj--;
    const room = H - (bot(list[jj]) - s0); let k = jj + 1; while (k < list.length - 1 && isHead(list[k])) k++;
    const nx = list[k], big = nx.getBoundingClientRect().height > H * 0.9, r2 = H - (top(nx) - s0) - 4;
    if ((room > H * SPLIT_MIN || big) && r2 > 90 && /^(TABLE|UL|OL)$/.test(nx.tagName)) {
      if (nx.tagName === 'TABLE' ? splitTable(nx, r2) : splitList(nx, r2)) { list = els(); log.push(page + ':나눔'); continue; } }
    while (j > i && isHead(list[j])) j--; const n = j + 1;
    const L = H - (bot(list[j]) - s0) - 3, blk = list.slice(i, j + 1);
    const sv = blk.map(e => [e, e.getAttribute('style'), [...e.querySelectorAll('td,th')].map(c => [c, c.getAttribute('style')])]);
    let f = fill(blk, L);
    if (bot(list[j]) - s0 > H - 1) { restore(sv, s, i); f = fill(blk, L * 0.7); if (bot(list[j]) - s0 > H - 1) { restore(sv, s, i); f = 0; } }
    list[n].style.breakBefore = 'page'; log.push(page + ':남은 ' + Math.round(L) + 'px 채움 ' + f.toFixed(2)); i = n; page++;
  }
  return log;
}
